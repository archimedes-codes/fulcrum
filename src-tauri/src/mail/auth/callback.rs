//! Loopback OAuth2 callback listener (`http://127.0.0.1:<port>/callback`) for
//! Mail authentication with RFC 9207 `iss` validation, real OAuth `error`
//! surfacing, and `/favicon.ico` tolerance.

use std::time::Duration;

use archimedes_codes_harness::mcp::callback::constant_time_eq;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio_util::sync::CancellationToken;

use crate::mail::error::MailError;

const MAX_REQUEST_BYTES: usize = 16 * 1024;
const READ_TIMEOUT: Duration = Duration::from_secs(5);

/// Authorization code returned from a validated loopback OAuth callback.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OAuthCallbackResult {
    pub code: String,
}

/// Bound loopback TCP listener serving `/callback`.
pub struct OAuthCallbackServer {
    listener: TcpListener,
    redirect_uri: String,
}

impl OAuthCallbackServer {
    pub async fn bind() -> Result<Self, MailError> {
        let listener = TcpListener::bind(("127.0.0.1", 0))
            .await
            .map_err(|e| MailError::Io(e.to_string()))?;
        let port = listener
            .local_addr()
            .map_err(|e| MailError::Io(e.to_string()))?
            .port();
        Ok(Self {
            redirect_uri: format!("http://127.0.0.1:{port}/callback"),
            listener,
        })
    }

    pub fn redirect_uri(&self) -> &str {
        &self.redirect_uri
    }

    /// Waits for a `/callback` request until `timeout` or `cancel`, ignoring
    /// browser side-requests like `/favicon.ico` (`404 Not Found`).
    pub async fn wait(
        self,
        expected_state: &str,
        expected_issuer: Option<&str>,
        timeout: Duration,
        cancel: &CancellationToken,
    ) -> Result<OAuthCallbackResult, MailError> {
        let deadline = tokio::time::Instant::now() + timeout;
        loop {
            let accepted = tokio::select! {
                biased;
                _ = cancel.cancelled() => return Err(MailError::Cancelled),
                _ = tokio::time::sleep_until(deadline) => {
                    return Err(MailError::AuthRequired("OAuth callback timed out".into()));
                }
                res = self.listener.accept() => res,
            };
            let (mut stream, _) =
                accepted.map_err(|e| MailError::Io(format!("callback accept failed: {e}")))?;

            let req_bytes = match read_http_head(&mut stream, deadline, cancel).await {
                ReadHead::Ok(b) => b,
                ReadHead::Cancelled => return Err(MailError::Cancelled),
                ReadHead::TimedOut => {
                    return Err(MailError::AuthRequired("OAuth callback timed out".into()));
                }
                ReadHead::Skip => continue,
            };

            let req = String::from_utf8_lossy(&req_bytes);
            let request_line = req.lines().next().unwrap_or_default();
            let target = request_line.split_whitespace().nth(1).unwrap_or("");
            let (req_path, query) = match target.split_once('?') {
                Some((p, q)) => (p, Some(q)),
                None => (target, None),
            };

            if req_path != "/callback" {
                let html = "<!doctype html><meta charset=\"utf-8\"><title>Not Found</title><body>404 Not Found</body>";
                write_http_response(&mut stream, "404 Not Found", html).await;
                continue;
            }

            let mut code: Option<String> = None;
            let mut state: Option<String> = None;
            let mut error: Option<String> = None;
            let mut error_description: Option<String> = None;
            let mut iss: Option<String> = None;

            if let Some(q) = query {
                for (k, v) in url::form_urlencoded::parse(q.as_bytes()) {
                    match k.as_ref() {
                        "code" => code = Some(v.into_owned()),
                        "state" => state = Some(v.into_owned()),
                        "error" => error = Some(v.into_owned()),
                        "error_description" => error_description = Some(v.into_owned()),
                        "iss" => iss = Some(v.into_owned()),
                        _ => {}
                    }
                }
            }

            if let Some(err_code) = error {
                let desc = error_description
                    .as_deref()
                    .filter(|s| !s.is_empty())
                    .unwrap_or("no description");
                let html = format!(
                    "<!doctype html><meta charset=\"utf-8\"><title>Authentication Failed</title>\
                     <body><h1>Authentication Failed</h1><p>{}: {}</p></body>",
                    escape_html(&err_code),
                    escape_html(desc)
                );
                write_http_response(&mut stream, "400 Bad Request", &html).await;
                return Err(MailError::AuthRequired(format!(
                    "OAuth error: {err_code} ({desc})"
                )));
            }

            if let Some(got_iss) = iss.as_deref() {
                if let Some(exp_iss) = expected_issuer {
                    if got_iss != exp_iss {
                        let msg = format!(
                            "OAuth issuer mismatch (RFC 9207): expected {exp_iss}, got {got_iss}"
                        );
                        respond_bad_request(&mut stream, &msg).await;
                        return Err(MailError::AuthRequired(msg));
                    }
                }
            }

            let Some(got_state) = state else {
                let msg = "OAuth callback missing `state` parameter";
                respond_bad_request(&mut stream, msg).await;
                return Err(MailError::AuthRequired(msg.into()));
            };
            if !constant_time_eq(got_state.as_bytes(), expected_state.as_bytes()) {
                let msg = "OAuth callback `state` mismatch (possible CSRF)";
                respond_bad_request(&mut stream, msg).await;
                return Err(MailError::AuthRequired(msg.into()));
            }

            let Some(auth_code) = code.filter(|c| !c.is_empty()) else {
                let msg = "OAuth callback missing `code` parameter";
                respond_bad_request(&mut stream, msg).await;
                return Err(MailError::AuthRequired(msg.into()));
            };

            let ok_html = "<!doctype html><meta charset=\"utf-8\"><title>Authenticated</title>\
                           <body><h1>Success</h1><p>You can close this tab and return to Fulcrum.</p></body>";
            write_http_response(&mut stream, "200 OK", ok_html).await;
            drop(self.listener);
            return Ok(OAuthCallbackResult { code: auth_code });
        }
    }
}

enum ReadHead {
    Ok(Vec<u8>),
    Cancelled,
    TimedOut,
    Skip,
}

async fn read_http_head(
    stream: &mut tokio::net::TcpStream,
    overall_deadline: tokio::time::Instant,
    cancel: &CancellationToken,
) -> ReadHead {
    let conn_deadline = (tokio::time::Instant::now() + READ_TIMEOUT).min(overall_deadline);
    let mut data = Vec::new();
    let mut buf = [0u8; 4096];
    while !data.windows(4).any(|w| w == b"\r\n\r\n") && data.len() < MAX_REQUEST_BYTES {
        let res = tokio::select! {
            biased;
            _ = cancel.cancelled() => return ReadHead::Cancelled,
            _ = tokio::time::sleep_until(conn_deadline) => {
                if tokio::time::Instant::now() >= overall_deadline {
                    return ReadHead::TimedOut;
                }
                return ReadHead::Skip;
            }
            r = stream.read(&mut buf) => r,
        };
        match res {
            Ok(0) => break,
            Ok(n) => {
                let take = n.min(MAX_REQUEST_BYTES - data.len());
                data.extend_from_slice(&buf[..take]);
            }
            Err(_) => return ReadHead::Skip,
        }
    }
    if data.is_empty() {
        ReadHead::Skip
    } else {
        ReadHead::Ok(data)
    }
}

async fn respond_bad_request(stream: &mut tokio::net::TcpStream, msg: &str) {
    let html = format!(
        "<!doctype html><meta charset=\"utf-8\"><title>Authentication Failed</title>\
         <body><h1>Authentication Failed</h1><p>{}</p></body>",
        escape_html(msg)
    );
    write_http_response(stream, "400 Bad Request", &html).await;
}

async fn write_http_response(stream: &mut tokio::net::TcpStream, status: &str, body: &str) {
    let response = format!(
        "HTTP/1.1 {status}\r\n\
         Content-Type: text/html; charset=utf-8\r\n\
         Content-Length: {}\r\n\
         Connection: close\r\n\r\n\
         {body}",
        body.len()
    );
    let _ = stream.write_all(response.as_bytes()).await;
    let _ = stream.shutdown().await;
}

fn escape_html(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#x27;"),
            _ => out.push(ch),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn ignores_favicon_and_accepts_valid_callback() {
        let server = OAuthCallbackServer::bind().await.unwrap();
        let uri = server.redirect_uri().to_string();
        let base = uri.strip_suffix("/callback").unwrap().to_string();
        let cancel = CancellationToken::new();

        let client_task = tokio::spawn(async move {
            let fav = reqwest::get(format!("{base}/favicon.ico")).await.unwrap();
            assert_eq!(fav.status(), reqwest::StatusCode::NOT_FOUND);
            let cb = reqwest::get(format!(
                "{uri}?code=abc123&state=s-ok&iss=https%3A%2F%2Fapi.fastmail.com"
            ))
            .await
            .unwrap();
            assert_eq!(cb.status(), reqwest::StatusCode::OK);
        });

        let result = server
            .wait(
                "s-ok",
                Some("https://api.fastmail.com"),
                Duration::from_secs(5),
                &cancel,
            )
            .await
            .unwrap();
        client_task.await.unwrap();
        assert_eq!(result.code, "abc123");
    }

    #[tokio::test]
    async fn surfaces_oauth_error_and_html_escapes_browser_response() {
        let server = OAuthCallbackServer::bind().await.unwrap();
        let uri = server.redirect_uri().to_string();
        let cancel = CancellationToken::new();

        let client_task = tokio::spawn(async move {
            let resp = reqwest::get(format!(
                "{uri}?error=invalid_target&error_description=%3Cscript%3Ealert(1)%3C%2Fscript%3E"
            ))
            .await
            .unwrap();
            assert_eq!(resp.status(), reqwest::StatusCode::BAD_REQUEST);
            resp.text().await.unwrap()
        });

        let err = server
            .wait("s-ok", None, Duration::from_secs(5), &cancel)
            .await
            .unwrap_err();
        let body = client_task.await.unwrap();
        assert!(body.contains("invalid_target"));
        assert!(body.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));
        assert!(!body.contains("<script>"));
        match err {
            MailError::AuthRequired(msg) => {
                assert!(msg.contains("OAuth error: invalid_target"));
                assert!(msg.contains("<script>alert(1)</script>"));
            }
            other => panic!("expected AuthRequired, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn rejects_rfc9207_issuer_mismatch_and_state_mismatch() {
        let server = OAuthCallbackServer::bind().await.unwrap();
        let uri = server.redirect_uri().to_string();
        let cancel = CancellationToken::new();
        tokio::spawn(async move {
            let _ = reqwest::get(format!(
                "{uri}?code=c&state=s&iss=https%3A%2F%2Fevil.example"
            ))
            .await;
        });
        let err = server
            .wait(
                "s",
                Some("https://api.fastmail.com"),
                Duration::from_secs(5),
                &cancel,
            )
            .await
            .unwrap_err();
        assert!(matches!(err, MailError::AuthRequired(m) if m.contains("issuer mismatch")));

        let server2 = OAuthCallbackServer::bind().await.unwrap();
        let uri2 = server2.redirect_uri().to_string();
        tokio::spawn(async move {
            let _ = reqwest::get(format!("{uri2}?code=c&state=wrong")).await;
        });
        let err2 = server2
            .wait("expected", None, Duration::from_secs(5), &cancel)
            .await
            .unwrap_err();
        assert!(matches!(err2, MailError::AuthRequired(m) if m.contains("state")));
    }
}
