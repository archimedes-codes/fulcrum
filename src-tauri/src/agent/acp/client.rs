//! Async stdio JSON-RPC 2.0 client for an ACP server process.

use std::collections::HashMap;
use std::path::Path;
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex as StdMutex};
use std::time::Duration;

use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::Value;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::process::Child;
use tokio::sync::{mpsc, oneshot, Mutex as AsyncMutex};

use crate::agent::childproc::command as childproc_command;

use super::protocol::{
    parse_inbound_line, AcpContentBlock, ClientInfo, InboundJsonRpc, InitializeParams,
    InitializeResult, JsonRpcError, JsonRpcNotification, JsonRpcOutboundResponse, JsonRpcRequest,
    SessionCancelParams, SessionCloseParams, SessionLoadParams, SessionLoadResult,
    SessionNewParams, SessionNewResult, SessionPromptParams, SessionPromptResult,
    SessionSetConfigOptionParams, SessionSetConfigOptionResult, ACP_PROTOCOL_VERSION,
};

/// Errors returned by [`AcpClient`] operations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AcpError {
    Spawn(String),
    TransportClosed(String),
    Serialize(String),
    Deserialize(String),
    Rpc(JsonRpcError),
}

impl std::fmt::Display for AcpError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AcpError::Spawn(msg) => write!(f, "failed to spawn ACP harness: {msg}"),
            AcpError::TransportClosed(msg) => write!(f, "ACP transport closed: {msg}"),
            AcpError::Serialize(msg) => write!(f, "ACP serialize error: {msg}"),
            AcpError::Deserialize(msg) => write!(f, "ACP deserialize error: {msg}"),
            AcpError::Rpc(err) => write!(f, "ACP RPC error ({}): {}", err.code, err.message),
        }
    }
}

impl std::error::Error for AcpError {}

/// Handle for replying to a server-initiated JSON-RPC request (such as
/// `session/request_permission`).
#[derive(Clone)]
pub struct AcpResponder {
    id: Value,
    outbound_tx: mpsc::UnboundedSender<String>,
}

impl AcpResponder {
    /// Send a JSON-RPC success response (`result`).
    pub fn respond_ok(&self, result: Value) -> Result<(), AcpError> {
        let frame = JsonRpcOutboundResponse {
            jsonrpc: "2.0",
            id: self.id.clone(),
            result: Some(result),
            error: None,
        };
        let line = serde_json::to_string(&frame).map_err(|e| AcpError::Serialize(e.to_string()))?;
        self.outbound_tx
            .send(line)
            .map_err(|_| AcpError::TransportClosed("outbound channel closed".to_string()))
    }

    /// Send a JSON-RPC error response.
    pub fn respond_err(&self, code: i64, message: impl Into<String>) -> Result<(), AcpError> {
        let frame = JsonRpcOutboundResponse {
            jsonrpc: "2.0",
            id: self.id.clone(),
            result: None,
            error: Some(JsonRpcError {
                code,
                message: message.into(),
                data: None,
            }),
        };
        let line = serde_json::to_string(&frame).map_err(|e| AcpError::Serialize(e.to_string()))?;
        self.outbound_tx
            .send(line)
            .map_err(|_| AcpError::TransportClosed("outbound channel closed".to_string()))
    }
}

/// Callbacks wired into [`AcpClient`] for server-initiated traffic and exit.
pub struct AcpClientCallbacks {
    pub on_notification: Arc<dyn Fn(String, Value) + Send + Sync>,
    pub on_request: Arc<dyn Fn(String, Value, AcpResponder) + Send + Sync>,
    pub on_exit: Arc<dyn Fn(Option<String>) + Send + Sync>,
}

impl Default for AcpClientCallbacks {
    fn default() -> Self {
        Self {
            on_notification: Arc::new(|_, _| {}),
            on_request: Arc::new(|method, _, responder| {
                let _ = responder.respond_err(-32601, format!("unsupported method: {method}"));
            }),
            on_exit: Arc::new(|_| {}),
        }
    }
}

type PendingMap = Arc<StdMutex<HashMap<u64, oneshot::Sender<Result<Value, AcpError>>>>>;

/// An active JSON-RPC 2.0 client connected to an ACP server.
pub struct AcpClient {
    next_id: AtomicU64,
    outbound_tx: mpsc::UnboundedSender<String>,
    pending: PendingMap,
    child: Arc<AsyncMutex<Option<Child>>>,
    reader_task: Arc<AsyncMutex<Option<tokio::task::JoinHandle<()>>>>,
}

impl AcpClient {
    /// Spawn an ACP harness command and wire its stdin/stdout to JSON-RPC 2.0.
    pub fn spawn(
        command: &str,
        args: &[String],
        env: &HashMap<String, String>,
        cwd: &Path,
        callbacks: AcpClientCallbacks,
    ) -> Result<Self, AcpError> {
        let mut cmd = childproc_command(command);
        cmd.args(args)
            .current_dir(cwd)
            .envs(env)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);

        let mut child = cmd
            .spawn()
            .map_err(|e| AcpError::Spawn(format!("{command}: {e}")))?;

        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| AcpError::Spawn("child stdin unavailable".to_string()))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| AcpError::Spawn("child stdout unavailable".to_string()))?;

        // Drain stderr in the background so a chatty ACP server never blocks on
        // a full stderr pipe buffer.
        if let Some(stderr) = child.stderr.take() {
            tokio::spawn(async move {
                let mut reader = BufReader::new(stderr);
                let mut buf = String::new();
                while let Ok(n) = reader.read_line(&mut buf).await {
                    if n == 0 {
                        break;
                    }
                    buf.clear();
                }
            });
        }

        Ok(Self::from_io(stdout, stdin, Some(child), callbacks))
    }

    /// Construct a client over arbitrary async streams (used directly by unit
    /// tests with `tokio::io::duplex`).
    pub fn from_io<R, W>(
        reader: R,
        mut writer: W,
        child: Option<Child>,
        callbacks: AcpClientCallbacks,
    ) -> Self
    where
        R: AsyncRead + Unpin + Send + 'static,
        W: AsyncWrite + Unpin + Send + 'static,
    {
        let (outbound_tx, mut outbound_rx) = mpsc::unbounded_channel::<String>();
        let pending: PendingMap = Arc::new(StdMutex::new(HashMap::new()));

        // Writer task: serializes every outbound JSON-RPC line followed by '\n'.
        tokio::spawn(async move {
            while let Some(line) = outbound_rx.recv().await {
                if writer.write_all(line.as_bytes()).await.is_err() {
                    break;
                }
                if writer.write_all(b"\n").await.is_err() {
                    break;
                }
                if writer.flush().await.is_err() {
                    break;
                }
            }
        });

        // Reader task: reads newline-delimited JSON-RPC messages from stdout.
        let pending_reader = Arc::clone(&pending);
        let outbound_for_resp = outbound_tx.clone();
        let reader_handle = tokio::spawn(async move {
            let mut lines = BufReader::new(reader).lines();
            let exit_reason: Option<String> = loop {
                match lines.next_line().await {
                    Ok(Some(line)) => {
                        let trimmed = line.trim();
                        if trimmed.is_empty() {
                            continue;
                        }
                        match parse_inbound_line(trimmed) {
                            Ok(InboundJsonRpc::Response { id, result, error }) => {
                                let tx = pending_reader
                                    .lock()
                                    .unwrap_or_else(|p| p.into_inner())
                                    .remove(&id);
                                if let Some(tx) = tx {
                                    let outcome = match error {
                                        Some(err) => Err(AcpError::Rpc(err)),
                                        None => Ok(result.unwrap_or(Value::Null)),
                                    };
                                    let _ = tx.send(outcome);
                                }
                            }
                            Ok(InboundJsonRpc::Request { id, method, params }) => {
                                let responder = AcpResponder {
                                    id,
                                    outbound_tx: outbound_for_resp.clone(),
                                };
                                (callbacks.on_request)(method, params, responder);
                            }
                            Ok(InboundJsonRpc::Notification { method, params }) => {
                                (callbacks.on_notification)(method, params);
                            }
                            Err(_) => {
                                // Ignore non-JSON noise lines on stdout (e.g.
                                // stray startup banners) without tearing down
                                // the session.
                            }
                        }
                    }
                    Ok(None) => break None,
                    Err(e) => break Some(e.to_string()),
                }
            };

            // Fail every in-flight request so callers never hang on EOF/crash.
            let drained: Vec<_> = {
                let mut guard = pending_reader.lock().unwrap_or_else(|p| p.into_inner());
                guard.drain().collect()
            };
            let reason = exit_reason
                .clone()
                .unwrap_or_else(|| "ACP server exited".to_string());
            for (_, tx) in drained {
                let _ = tx.send(Err(AcpError::TransportClosed(reason.clone())));
            }
            (callbacks.on_exit)(exit_reason);
        });

        Self {
            next_id: AtomicU64::new(1),
            outbound_tx,
            pending,
            child: Arc::new(AsyncMutex::new(child)),
            reader_task: Arc::new(AsyncMutex::new(Some(reader_handle))),
        }
    }

    /// Send a JSON-RPC 2.0 request and await its typed `result`.
    pub async fn request<P: Serialize, R: DeserializeOwned>(
        &self,
        method: &str,
        params: &P,
    ) -> Result<R, AcpError> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let params_val =
            serde_json::to_value(params).map_err(|e| AcpError::Serialize(e.to_string()))?;
        let frame = JsonRpcRequest {
            jsonrpc: "2.0",
            id,
            method: method.to_string(),
            params: Some(params_val),
        };
        let line = serde_json::to_string(&frame).map_err(|e| AcpError::Serialize(e.to_string()))?;

        let (tx, rx) = oneshot::channel();
        self.pending
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .insert(id, tx);

        if self.outbound_tx.send(line).is_err() {
            self.pending
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .remove(&id);
            return Err(AcpError::TransportClosed(
                "outbound channel closed".to_string(),
            ));
        }

        let raw = rx
            .await
            .map_err(|_| AcpError::TransportClosed("response channel dropped".to_string()))??;
        serde_json::from_value(raw).map_err(|e| AcpError::Deserialize(e.to_string()))
    }

    /// Send a JSON-RPC 2.0 notification (fire-and-forget).
    pub fn notify<P: Serialize>(&self, method: &str, params: &P) -> Result<(), AcpError> {
        let params_val =
            serde_json::to_value(params).map_err(|e| AcpError::Serialize(e.to_string()))?;
        let frame = JsonRpcNotification {
            jsonrpc: "2.0",
            method: method.to_string(),
            params: Some(params_val),
        };
        let line = serde_json::to_string(&frame).map_err(|e| AcpError::Serialize(e.to_string()))?;
        self.outbound_tx
            .send(line)
            .map_err(|_| AcpError::TransportClosed("outbound channel closed".to_string()))
    }

    /// Perform the ACP `initialize` handshake.
    pub async fn initialize(&self) -> Result<InitializeResult, AcpError> {
        let params = InitializeParams {
            protocol_version: ACP_PROTOCOL_VERSION,
            client_capabilities: serde_json::json!({}),
            client_info: ClientInfo {
                name: "fulcrum".to_string(),
                version: env!("CARGO_PKG_VERSION").to_string(),
            },
        };
        self.request("initialize", &params).await
    }

    /// Create a new ACP session rooted at `cwd`.
    pub async fn session_new(&self, cwd: &Path) -> Result<SessionNewResult, AcpError> {
        let params = SessionNewParams {
            cwd: cwd.to_string_lossy().to_string(),
            mcp_servers: Vec::new(),
        };
        self.request("session/new", &params).await
    }

    /// Resume an existing ACP session by its `external_session_id`.
    pub async fn session_load(
        &self,
        session_id: &str,
        cwd: &Path,
    ) -> Result<SessionLoadResult, AcpError> {
        let params = SessionLoadParams {
            session_id: session_id.to_string(),
            cwd: cwd.to_string_lossy().to_string(),
            mcp_servers: Vec::new(),
        };
        self.request("session/load", &params).await
    }

    /// Send a user prompt turn and await its completion (`stopReason`).
    pub async fn session_prompt(
        &self,
        session_id: &str,
        prompt: Vec<AcpContentBlock>,
    ) -> Result<SessionPromptResult, AcpError> {
        let params = SessionPromptParams {
            session_id: session_id.to_string(),
            prompt,
        };
        self.request("session/prompt", &params).await
    }

    /// Request cancellation of an in-flight turn (`session/cancel` notification).
    pub fn session_cancel(&self, session_id: &str) -> Result<(), AcpError> {
        self.notify(
            "session/cancel",
            &SessionCancelParams {
                session_id: session_id.to_string(),
            },
        )
    }

    /// Update a session config option (`model`, `thought_level`, `mode`, ...).
    pub async fn session_set_config_option(
        &self,
        session_id: &str,
        config_id: &str,
        value: &str,
    ) -> Result<SessionSetConfigOptionResult, AcpError> {
        let params = SessionSetConfigOptionParams {
            session_id: session_id.to_string(),
            config_id: config_id.to_string(),
            value: value.to_string(),
        };
        self.request("session/set_config_option", &params).await
    }

    /// Best-effort `session/close` followed by child process termination.
    pub async fn close_and_kill(&self, external_session_id: Option<&str>) {
        if let Some(ext_id) = external_session_id {
            let _ = self.notify(
                "session/close",
                &SessionCloseParams {
                    session_id: ext_id.to_string(),
                },
            );
        }
        let mut guard = self.child.lock().await;
        if let Some(mut child) = guard.take() {
            let _ = child.kill().await;
            let _ = child.wait().await;
        }
        drop(guard);
        let handle = self.reader_task.lock().await.take();
        if let Some(handle) = handle {
            let abort_handle = handle.abort_handle();
            if tokio::time::timeout(Duration::from_secs(2), handle)
                .await
                .is_err()
            {
                abort_handle.abort();
            }
        }
        // Fail any remaining in-flight waiters (e.g. if the reader task timed
        // out and was aborted before observing stdout EOF) so callers never
        // hang. Idempotent when the reader task already drained `pending`.
        let drained: Vec<_> = {
            let mut pending = self.pending.lock().unwrap_or_else(|p| p.into_inner());
            pending.drain().collect()
        };
        for (_, tx) in drained {
            let _ = tx.send(Err(AcpError::TransportClosed(
                "ACP client closed".to_string(),
            )));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::acp::protocol::permission_selected_result;
    use serde_json::json;
    use std::sync::atomic::AtomicBool;
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

    #[tokio::test]
    async fn initialize_session_new_prompt_and_permission_roundtrip() {
        let (client_read, mut server_write) = tokio::io::duplex(8192);
        let (mut server_read, client_write) = tokio::io::duplex(8192);

        let received_notifs: Arc<StdMutex<Vec<(String, Value)>>> =
            Arc::new(StdMutex::new(Vec::new()));
        let notifs_clone = Arc::clone(&received_notifs);

        let callbacks = AcpClientCallbacks {
            on_notification: Arc::new(move |method, params| {
                notifs_clone.lock().unwrap().push((method, params));
            }),
            on_request: Arc::new(|method, _params, responder| {
                assert_eq!(method, "session/request_permission");
                responder
                    .respond_ok(permission_selected_result("allow-once"))
                    .unwrap();
            }),
            on_exit: Arc::new(|_| {}),
        };

        // Fake ACP server task.
        let server = tokio::spawn(async move {
            let mut lines = BufReader::new(&mut server_read).lines();

            // 1. initialize
            let line = lines.next_line().await.unwrap().unwrap();
            let req: Value = serde_json::from_str(&line).unwrap();
            assert_eq!(req["method"], "initialize");
            let id = req["id"].as_u64().unwrap();
            let resp = json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": {
                    "protocolVersion": 1,
                    "agentCapabilities": {
                        "loadSession": true,
                        "promptCapabilities": { "image": true }
                    },
                    "agentInfo": { "name": "FakeACP", "version": "0.1" }
                }
            });
            server_write
                .write_all(format!("{resp}\n").as_bytes())
                .await
                .unwrap();

            // 2. session/new
            let line = lines.next_line().await.unwrap().unwrap();
            let req: Value = serde_json::from_str(&line).unwrap();
            assert_eq!(req["method"], "session/new");
            let id = req["id"].as_u64().unwrap();
            let resp = json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": {
                    "sessionId": "ext-sess-1",
                    "configOptions": [{
                        "id": "model",
                        "name": "Model",
                        "currentValue": "gemini-4-neon",
                        "options": [{ "value": "gemini-4-neon", "name": "Gemini 4 Neon" }]
                    }]
                }
            });
            server_write
                .write_all(format!("{resp}\n").as_bytes())
                .await
                .unwrap();

            // 3. session/prompt → emit update + permission request → wait for permission reply → finish prompt
            let line = lines.next_line().await.unwrap().unwrap();
            let req: Value = serde_json::from_str(&line).unwrap();
            assert_eq!(req["method"], "session/prompt");
            let prompt_id = req["id"].as_u64().unwrap();

            let chunk = json!({
                "jsonrpc": "2.0",
                "method": "session/update",
                "params": {
                    "sessionId": "ext-sess-1",
                    "update": {
                        "sessionUpdate": "agent_message_chunk",
                        "content": { "type": "text", "text": "hello from acp" }
                    }
                }
            });
            server_write
                .write_all(format!("{chunk}\n").as_bytes())
                .await
                .unwrap();

            let perm_req = json!({
                "jsonrpc": "2.0",
                "id": "perm-42",
                "method": "session/request_permission",
                "params": {
                    "sessionId": "ext-sess-1",
                    "toolCall": { "toolCallId": "tc-1", "title": "run_command" },
                    "options": [{ "optionId": "allow-once", "name": "Allow", "kind": "allow_once" }]
                }
            });
            server_write
                .write_all(format!("{perm_req}\n").as_bytes())
                .await
                .unwrap();

            // Read the client's permission response.
            let perm_line = lines.next_line().await.unwrap().unwrap();
            let perm_resp: Value = serde_json::from_str(&perm_line).unwrap();
            assert_eq!(perm_resp["id"], "perm-42");
            assert_eq!(perm_resp["result"]["outcome"]["optionId"], "allow-once");

            // Complete the prompt turn.
            let done = json!({
                "jsonrpc": "2.0",
                "id": prompt_id,
                "result": { "stopReason": "end_turn" }
            });
            server_write
                .write_all(format!("{done}\n").as_bytes())
                .await
                .unwrap();
        });

        let client = AcpClient::from_io(client_read, client_write, None, callbacks);

        let init = client.initialize().await.unwrap();
        assert_eq!(init.protocol_version, 1);
        assert!(init.agent_capabilities.load_session);
        assert!(init.agent_capabilities.prompt_capabilities.image);

        let created = client.session_new(Path::new("/tmp")).await.unwrap();
        assert_eq!(created.session_id, "ext-sess-1");
        assert_eq!(created.config_options.len(), 1);

        let prompt_res = client
            .session_prompt(
                "ext-sess-1",
                vec![AcpContentBlock::Text {
                    text: "hi".to_string(),
                }],
            )
            .await
            .unwrap();
        assert_eq!(prompt_res.stop_reason, "end_turn");

        server.await.unwrap();
        let notifs = received_notifs.lock().unwrap();
        assert_eq!(notifs.len(), 1);
        assert_eq!(notifs[0].0, "session/update");
    }

    #[tokio::test]
    async fn transport_eof_fails_inflight_requests_and_fires_on_exit() {
        let (client_read, server_write) = tokio::io::duplex(1024);
        let (_server_read, client_write) = tokio::io::duplex(1024);

        let exited = Arc::new(AtomicBool::new(false));
        let exited_clone = Arc::clone(&exited);

        let client = AcpClient::from_io(
            client_read,
            client_write,
            None,
            AcpClientCallbacks {
                on_exit: Arc::new(move |_| {
                    exited_clone.store(true, Ordering::SeqCst);
                }),
                ..Default::default()
            },
        );

        // Drop server writer immediately → EOF on client reader.
        drop(server_write);

        let err = client.initialize().await.unwrap_err();
        assert!(matches!(err, AcpError::TransportClosed(_)));
        // Give reader task a tick if needed.
        tokio::task::yield_now().await;
        assert!(exited.load(Ordering::SeqCst));
    }

    #[tokio::test]
    async fn close_and_kill_drains_reader_task_before_returning() {
        let (client_read, server_write) = tokio::io::duplex(1024);
        let (_server_read, client_write) = tokio::io::duplex(1024);

        let exited = Arc::new(AtomicBool::new(false));
        let exited_clone = Arc::clone(&exited);

        let client = AcpClient::from_io(
            client_read,
            client_write,
            None,
            AcpClientCallbacks {
                on_exit: Arc::new(move |_| {
                    exited_clone.store(true, Ordering::SeqCst);
                }),
                ..Default::default()
            },
        );

        // Close the server writer after a short delay so close_and_kill must
        // actually wait for the reader task to observe EOF and run on_exit.
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(25)).await;
            drop(server_write);
        });

        client.close_and_kill(None).await;
        assert!(
            exited.load(Ordering::SeqCst),
            "close_and_kill must await reader_task completion before returning"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn close_and_kill_fails_inflight_request_when_stdout_never_closes() {
        let (client_read, _server_write) = tokio::io::duplex(1024);
        let (_server_read, client_write) = tokio::io::duplex(1024);

        let client = Arc::new(AcpClient::from_io(
            client_read,
            client_write,
            None,
            AcpClientCallbacks::default(),
        ));

        let client_for_req = Arc::clone(&client);
        let req_task = tokio::spawn(async move {
            client_for_req
                .session_prompt(
                    "ext-sess-1",
                    vec![AcpContentBlock::Text {
                        text: "hello".to_string(),
                    }],
                )
                .await
        });

        // Let the request register in `self.pending` before closing.
        tokio::task::yield_now().await;

        // `_server_write` stays alive so stdout never reaches EOF; close_and_kill
        // hits its reader_task timeout, aborts the reader, and must still fail
        // the in-flight request with TransportClosed.
        client.close_and_kill(None).await;

        let err = req_task.await.unwrap().unwrap_err();
        assert!(
            matches!(err, AcpError::TransportClosed(ref msg) if msg.contains("closed")),
            "expected TransportClosed(\"ACP client closed\"), got {err:?}"
        );
    }
}
