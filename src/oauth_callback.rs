//! The local OAuth callback server (ADR 0018): binds 127.0.0.1 (a random
//! free port), waits for a single `GET /callback?code=…&state=…` (the
//! browser's redirect after the user authorizes), validates the `state`
//! against the reserved value (a CSRF guard), and returns the `code`.
//!
//! A minimal single-shot HTTP handler (a raw `tokio::net` listener — NO
//! new HTTP dependency). A bind failure is surfaced (`Err`) so the caller
//! can fall back to the manual-URL path (the `authenticate` result carries
//! the authorization URL; the model's `ask` tool can relay it).

use std::time::Duration;

/// The current wall-clock time in Unix epoch seconds (shared between OAuth
/// token expiry computation and comparison across `provider_auth` and `mcp`).
pub fn now_epoch_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

/// How many times an ephemeral bind retries a port stolen in the probe/claim
/// gap. Bounded: a number is only scarce if something is exhaustively stealing
/// ephemeral ports, and that should surface as an `Err` rather than spin.
const EPHEMERAL_BIND_ATTEMPTS: u32 = 16;

/// Claim an ephemeral port, RETRYING a collision.
///
/// `doomed` lists ATTEMPT NUMBERS that must fail the claim, so the retry is
/// testable. Attempt indices and not port numbers, and that is measured: the OS
/// hands out ephemeral ports from a wide non-repeating range (20 consecutive
/// probes yielded 20 DISTINCT numbers on this host), so a slice of port numbers
/// is unreachable — the probe never repeats one, and a test keyed on it passes
/// whether or not the retry exists.
///
/// MEASURED, and this is why the parameter exists: with the loop reduced to a
/// single attempt and a collision made fatal (the pre-fix shape), a test that
/// only calls `bind_with(0, …)` still PASSES — the OS rarely re-hands a
/// just-freed number. `doomed` forces the collision so the difference is
/// observable.
/// `+ Send` because the real attempt is awaited inside a `tokio::spawn`ed worker
/// path, and a `!Send` future there fails to compile at the spawn site rather than
/// here.
type AttemptFuture = std::pin::Pin<
    Box<
        dyn std::future::Future<Output = Result<(u16, tokio::net::TcpListener), std::io::Error>>
            + Send,
    >,
>;

/// One attempt at an ephemeral bind: the port and its listener, or the `io::Error`
/// that stopped it. Production answers with [`probe_then_claim`]; a test answers
/// with whatever it needs the retry loop to see.
///
/// It takes the attempt NUMBER so a test stub can be stateless — a `fn` pointer
/// cannot capture a counter, and `FnMut` cannot be passed as a function pointer.
pub type AttemptFn = fn(u32) -> AttemptFuture;

/// The retry loop, with the attempt INJECTED.
///
/// The injection point is the attempt itself and NOT a check after the match: an
/// earlier version tested a collision by dooming an attempt number AFTER the
/// `match`, which left the branch that actually decides "retry or fail" untested —
/// making that branch return immediately kept every test green (caught in review:
/// `https://github.com/archimedes-codes/fulcrum/pull/52`). Feeding the attempt lets
/// a test hand the loop a real `AddrInUse` and assert it retries.
async fn bind_ephemeral_with(attempt: AttemptFn) -> Result<(u16, tokio::net::TcpListener), String> {
    let mut last = String::from("no ephemeral port was available");
    for n in 0..EPHEMERAL_BIND_ATTEMPTS {
        let (port, listener) = match attempt(n).await {
            Ok(c) => c,
            Err(e) if is_addr_in_use(&e) => {
                // THE BRANCH UNDER TEST: a stolen port is retried.
                last = format!("{e} (attempt {n})");
                continue;
            }
            Err(e) => return Err(e.to_string()),
        };
        return Ok((port, listener));
    }
    Err(last)
}

/// [`bind_ephemeral_with`] against the REAL probe-and-claim — production's call.
async fn bind_ephemeral() -> Result<(u16, tokio::net::TcpListener), String> {
    bind_ephemeral_with(real_attempt).await
}

/// The real attempt, boxed. The number is ignored: a real probe asks the OS each
/// time and needs no schedule.
fn real_attempt(n: u32) -> AttemptFuture {
    let _ = n;
    Box::pin(probe_then_claim_inner())
}

/// Ask the OS for a free port, then claim it. `Ok` carries a BOUND listener and
/// its redirect port; `Err` is the claim's failure (the probe's own failures
/// surface too, and are mapped by [`is_addr_in_use`] like any other).
///
/// A seam, and the reason it exists is testability: the probe and the claim are
/// two syscalls, so a test cannot interpose itself between them without a hook,
/// and a test with no hook cannot prove the retry — it can only observe that a
/// bind happened to succeed. Splitting the pair lets a test drive the retry by
/// handing this function a port that is already taken.
async fn probe_then_claim_inner() -> Result<(u16, tokio::net::TcpListener), std::io::Error> {
    let std_listener = std::net::TcpListener::bind("127.0.0.1:0")?;
    let free = std_listener.local_addr()?.port();
    // The listener must die before the claim: holding it would make the claim
    // collide with OUR OWN probe every time. That is the window — `from_std` is
    // unsupported inside a runtime, so the freed socket cannot be handed over.
    drop(std_listener);
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", free)).await?;
    Ok((free, listener))
}

/// Is this bind failure a PORT COLLISION (worth retrying with another port) or
/// a real failure (permissions, a bad address family — must surface)?
///
/// Matched on the OS errno rather than on the message text, because the text is
/// locale- and platform-shaped (`Address already in use (os error 98)` on Linux,
/// `Address already in use (os error 48)` on macOS, `Only one usage of each
/// socket address... (os error 10048)` on Windows) and a substring test would be
/// a portability bug waiting for a non-English runner.
fn is_addr_in_use(e: &std::io::Error) -> bool {
    use std::io::ErrorKind;
    if e.kind() == ErrorKind::AddrInUse {
        return true;
    }
    // `std` maps `EADDRINUSE` to `AddrInUse` on every platform we build for, so
    // the raw-errno forms below are belt-and-braces for a std version that
    // surfaces it differently.
    matches!(e.raw_os_error(), Some(98 | 48 | 10048))
}

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio_util::sync::CancellationToken;

/// The result of a successful callback (the authorization `code`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallbackResult {
    pub code: String,
}

/// A bound local callback server (127.0.0.1, a random free port).
pub struct CallbackServer {
    listener: tokio::net::TcpListener,
    /// The redirect URI (the `redirect_uri` the authorization request
    /// carries — `http://127.0.0.1:<port>/callback`).
    redirect_uri: String,
}

impl CallbackServer {
    /// Bind 127.0.0.1 on a random free port (the MCP shape — a bare-host
    /// redirect URI with NO path). Identical behaviour to before `bind_with`
    /// existed: it delegates to [`Self::bind_with`] with the ephemeral port and
    /// the empty path, so the `redirect_uri` string stays
    /// `http://127.0.0.1:<port>` (the MCP call sites and the tests that derive
    /// the port from it are untouched).
    pub async fn bind() -> Result<Self, String> {
        Self::bind_with(0, "").await
    }

    /// Bind 127.0.0.1 on `port` (`0` = ephemeral, the OS assigns) with the
    /// redirect URI path `path` (`""` = bare host — the MCP shape). The
    /// handler still matches ANY request path (the port is the discriminator —
    /// grounding §2.5's decision (a)); only the `redirect_uri` string changes.
    ///
    /// Binding the SAME port twice is an `Err` (the caller — T5's `login` or
    /// T6's `bind_callback` loop — treats a bind failure as "this port is
    /// taken, try the next one / fall back to ephemeral"). The redirect URI is
    /// `format!("http://127.0.0.1:{port}{path}")` — `path` is appended AFTER
    /// the port and returned verbatim (bracket or leading-`/` preserved), so
    /// `bind_with(port, "/callback")` yields exactly
    /// `http://127.0.0.1:{port}/callback` (the shape T5's S3 test and T6 §0
    /// both pin).
    ///
    /// ADDITIVE ONLY: this is the entry point T6's sequential `redirect_ports`
    /// strategy calls (interface ruling R3/R4); `bind()`'s behaviour is
    /// byte-identical to the pre-`bind_with` implementation.
    pub async fn bind_with(port: u16, path: &str) -> Result<Self, String> {
        // An EXPLICIT port is bound once and reported honestly on collision —
        // "this port is taken" is the caller's signal to move on (the
        // `redirect_ports` cascade), so there is nothing to retry there.
        if port != 0 {
            let listener = tokio::net::TcpListener::bind(("127.0.0.1", port))
                .await
                .map_err(|e| e.to_string())?;
            return Ok(Self {
                redirect_uri: format!("http://127.0.0.1:{port}{path}"),
                listener,
            });
        }

        // EPHEMERAL (port 0) is the retrying half, and the retry is the whole
        // point of this rewrite.
        //
        // THE OLD SHAPE RACED. It picked a free port with a `std` bind, DROPPED
        // that listener, and then asked tokio to bind the same number — a
        // classic TOCTOU, and the docblock called the window "negligible"
        // because the port was "just freed". It is not negligible under
        // parallel load: any other process (or another test in the same run)
        // taking that number in the gap makes the second bind fail with
        // `EADDRINUSE`, and there is no second chance. Observed as
        // `provider_login_oidc_surfaces_the_manual_url_when_the_callback_fails`
        // reddening with `Address already in use (os error 98)` on ubuntu —
        // recorded in the desktop's `docs/agents/flake-registry.md` against CI
        // run `45569694538`, where the SAME SHA passed on re-run. That entry
        // filed it as a flaky TEST; the flake was a race in this PRODUCTION
        // path, and the only reason it looked like test noise is that the
        // desktop re-ran the job.
        //
        // The bound is small and bounded: a port number is scarce relative to
        // the retry count only if something is exhaustively stealing ephemeral
        // ports, which should fail loudly rather than spin. `EADDRINUSE` is the
        // ONE errno retried — any other bind failure is real and returns
        // immediately, so a non-port error cannot be masked into 16 attempts.
        let (port, listener) = bind_ephemeral().await?;
        Ok(Self {
            redirect_uri: format!("http://127.0.0.1:{port}{path}"),
            listener,
        })
    }

    /// The redirect URI (`http://127.0.0.1:<port>/callback`).
    pub fn redirect_uri(&self) -> &str {
        &self.redirect_uri
    }

    /// Wait for a single `GET /callback?code=…&state=…` (raced against
    /// `timeout` + `cancel`), validating the `state` against `expected_state`
    /// (a CSRF guard — a mismatch is an error). Returns the `code`.
    ///
    /// A single-shot handler: the FIRST request is served with a framed
    /// `HTTP/1.1 200` "success — you can close this tab" page (a rejection
    /// answers a framed `400 Bad Request` — a browser reading a bare body
    /// reports a protocol error), and the listener is then dropped (a second
    /// request is not accepted).
    pub async fn wait(
        self,
        expected_state: &str,
        timeout: Duration,
        cancel: &CancellationToken,
    ) -> Result<CallbackResult, String> {
        let accepted = tokio::select! {
            r = self.listener.accept() => r,
            _ = tokio::time::sleep(timeout) => {
                return Err("the OAuth callback timed out".to_string());
            }
            _ = cancel.cancelled() => {
                return Err("cancelled".to_string());
            }
        }
        .map_err(|e| format!("the callback listener failed: {e}"))?;
        let (mut stream, _) = accepted;
        // Read the request (we only need the request line — the
        // `?code=…&state=…` query).
        let mut buf = [0u8; 8192];
        let mut data = Vec::new();
        // Read until the headers end (`\r\n\r\n`) — the request line is the
        // first line.
        while !data.windows(4).any(|w| w == b"\r\n\r\n") {
            let n = stream.read(&mut buf).await.map_err(|e| e.to_string())?;
            if n == 0 {
                break;
            }
            data.extend_from_slice(&buf[..n]);
        }
        let request = String::from_utf8_lossy(&data);
        let request_line = request.lines().next().unwrap_or_default();
        // Parse the query (`GET /callback?code=…&state=…`).
        let Some(query) = request_line.split('?').nth(1).map(str::to_string) else {
            return Err(reject(&mut stream, "the callback request has no query").await);
        };
        // Strip the ` HTTP/1.1` (the request line is `GET /path?query HTTP/1.1`).
        let query = query
            .split_whitespace()
            .next()
            .unwrap_or_default()
            .to_string();
        let mut code: Option<String> = None;
        let mut state: Option<String> = None;
        for pair in query.split('&') {
            let mut kv = pair.splitn(2, '=');
            let k = kv.next().unwrap_or_default();
            let v = kv.next().unwrap_or_default();
            match k {
                "code" => code = Some(url_decode(v)),
                "state" => state = Some(url_decode(v)),
                _ => {}
            }
        }
        let Some(code) = code else {
            return Err(reject(&mut stream, "the callback has no `code`").await);
        };
        let Some(state) = state else {
            return Err(reject(&mut stream, "the callback has no `state`").await);
        };
        // The CSRF guard, compared in CONSTANT TIME (see [`constant_time_eq`]).
        if !constant_time_eq(state.as_bytes(), expected_state.as_bytes()) {
            return Err(reject(
                &mut stream,
                "the callback `state` does not match (a possible CSRF)",
            )
            .await);
        }
        // A "success — you can close this tab" page.
        let html = "<!doctype html><meta charset=\"utf-8\"><title>Authenticated</title>\
                   <body><h1>Success</h1><p>You can close this tab and return to Archimedes.</p></body>";
        write_response(&mut stream, "200 OK", html).await;
        // Single-shot: drop the listener (a second request is not accepted).
        drop(self.listener);
        Ok(CallbackResult { code })
    }
}

/// A constant-time byte comparison (the callback `state` CSRF guard): an
/// XOR-accumulate over the full length with NO early exit on mismatch — the
/// iteration count depends only on the input lengths, never on the data (the
/// 16-byte base64url `state` makes the equal-length case the norm; a length
/// difference is public information anyway and returns `false`). Deliberately
/// NOT `subtle` — adding a dependency for ~8 lines is the wrong trade
/// (grounding §2.4).
///
/// THE ONE implementation (interface §10, ruling R4): `provider_auth`'s T6
/// `oidc.rs` IMPORTS THIS instead of writing a second compare — `provider_auth`
/// already depends on `mcp::callback` via T5's `bind_with`, so a duplicate
/// security primitive buys nothing. T6 (and T6 only) may
/// `use crate::mcp::callback::constant_time_eq`; nothing else copies
/// this primitive.
///
/// Honest note on what pins this: `cargo test` cannot OBSERVE timing, so the
/// property is pinned three ways (plan §5a) — the behavior tests below (equal /
/// first-byte / last-byte / length-mismatch), a structural LINT in
/// `tests/provider_oauth_flow.rs` that reddens if this region reverts to a
/// `String !=` comparison, and MCP's own callback tests staying green (the
/// behavior pin). No test claims to measure timing.
///
/// (T5/S3 A.3) `pub(crate)` → `pub`, and the ONLY reason is the package
/// boundary: `provider_auth/oidc.rs` stays desktop (the S3 RULING keeps the
/// whole rest of `provider_auth` there) and imports this, so `pub(crate)` would
/// read as an E0603 for it. Ruling R4's substance — ONE definition, imported,
/// never copy-pasted — is untouched by the visibility; the two structural lints
/// that pin it (`tests/provider_oidc.rs`, `tests/provider_oauth_flow.rs`) were
/// repointed at this file's NEW path and the NEW spelling, not weakened.
pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    // The length difference is public (both lengths are visible to the
    // attacker — the state travels in the URL), so it may short-circuit; the
    // byte COMPARE over the shared length never does.
    if a.len() != b.len() {
        return false;
    }
    let mut diff: u8 = 0;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    // `diff == 0` iff every byte matched; the fold ran over ALL bytes either
    // way (no `?`, no `break`, no early return on mismatch).
    diff == 0
}

/// Write a minimal `HTTP/1.1` response (status line + `Content-Type` +
/// `Content-Length` + `Connection: close` + a blank line + the body). A
/// browser reading a bare body reports a protocol error, so the framing is
/// the whole point of the page existing.
async fn write_response(stream: &mut tokio::net::TcpStream, status: &str, body: &str) {
    let response = format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    // A failed write is not an error worth failing the auth flow for — the
    // user may have closed the tab the moment it redirected.
    let _ = stream.write_all(response.as_bytes()).await;
}

/// Answer a rejected callback with a `400` (the tab is waiting for a reply —
/// silence reads as a broken server) and hand the SAME error text back to the
/// caller so the surfaced message does not change.
async fn reject(stream: &mut tokio::net::TcpStream, reason: &str) -> String {
    let body = format!(
        "<!doctype html><meta charset=\"utf-8\"><title>Not authorized</title>\
         <body><h1>Not authorized</h1><p>{reason}</p></body>"
    );
    write_response(stream, "400 Bad Request", &body).await;
    reason.to_string()
}

/// A minimal percent-decode (the `code` / `state` may be percent-encoded).
fn url_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = &s[i + 1..i + 3];
            if let Ok(v) = u8::from_str_radix(hex, 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Send a raw HTTP request to a bound `CallbackServer` (a helper for
    /// the tests — a separate connection that issues the `/callback` GET).
    async fn send_callback(port: u16, path_and_query: &str) -> std::io::Result<()> {
        let mut stream = tokio::net::TcpStream::connect(("127.0.0.1", port)).await?;
        let req = format!("GET {path_and_query} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n");
        stream.write_all(req.as_bytes()).await?;
        Ok(())
    }

    /// Send a raw callback request AND read the whole reply (until EOF — the
    /// server answers with `Connection: close` and drops the stream). Nothing
    /// observed the response bytes before this helper existed.
    async fn callback_response(port: u16, path_and_query: &str) -> String {
        let mut stream = tokio::net::TcpStream::connect(("127.0.0.1", port))
            .await
            .expect("connects");
        let req = format!("GET {path_and_query} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n");
        stream.write_all(req.as_bytes()).await.expect("sends");
        let mut buf = Vec::new();
        stream.read_to_end(&mut buf).await.expect("reads to EOF");
        String::from_utf8_lossy(&buf).to_string()
    }

    /// Split a raw reply into (headers, body) at the first `\r\n\r\n`, and
    /// assert the `Content-Length` header equals the body's byte length (the
    /// self-consistency check — the body length is never hardcoded).
    fn assert_framed(response: &str, status: &str) -> String {
        assert!(
            response.starts_with(&format!("HTTP/1.1 {status}\r\n")),
            "the reply starts with the status line {status:?}: {response:?}"
        );
        let Some((headers, body)) = response.split_once("\r\n\r\n") else {
            panic!("the reply has a blank line after the headers: {response:?}");
        };
        assert!(
            headers.contains("Content-Type: text/html; charset=utf-8"),
            "the reply declares its content type: {headers:?}"
        );
        assert!(
            headers.contains("Connection: close"),
            "the reply closes the connection: {headers:?}"
        );
        let declared = headers
            .lines()
            .find_map(|l| l.strip_prefix("Content-Length:").map(|v| v.trim()))
            .expect("a Content-Length header");
        assert_eq!(
            declared.parse::<usize>().expect("a numeric Content-Length"),
            body.len(),
            "the Content-Length matches the body's byte length"
        );
        body.to_string()
    }

    fn port_of(redirect_uri: &str) -> u16 {
        redirect_uri
            .rsplit(':')
            .next()
            .and_then(|p| p.parse().ok())
            .expect("the redirect URI has a port")
    }

    /// The port of a redirect URI that MAY carry a path. (`port_of` above parses
    /// the bare-host MCP shape only — the plan §5b's note that a `/callback`
    /// suffix "keeps parsing" is WRONG: `rsplit(':').next()` yields
    /// `"34567/callback"`, which is not numeric and panics its `expect`. The
    /// existing helper stays byte-identical as MCP's behavior pin, so the
    /// path-carrying shape gets its own splitter.)
    /// A REAL `AddrInUse`, the way `std` maps `EADDRINUSE` on every platform this
    /// crate builds for — taken from the OS rather than invented, so the classifier
    /// under test sees the value it will see live.
    fn collision_error() -> std::io::Error {
        let held = std::net::TcpListener::bind("127.0.0.1:0").expect("the holder binds");
        let port = held.local_addr().expect("the holder has an address").port();
        let collision = std::net::TcpListener::bind(("127.0.0.1", port))
            .expect_err("the same port must not bind twice");
        drop(held);
        collision
    }

    fn port_of_uri(redirect_uri: &str) -> u16 {
        let after_port = redirect_uri
            .strip_prefix("http://127.0.0.1:")
            .expect("a loopback redirect URI");
        after_port
            .split('/')
            .next()
            .and_then(|p| p.parse().ok())
            .expect("the redirect URI has a numeric port before any path")
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn a_matching_state_returns_the_code() {
        let server = CallbackServer::bind().await.expect("binds");
        let port = port_of(server.redirect_uri());
        let handle = tokio::spawn(async move {
            server
                .wait(
                    "the-state",
                    Duration::from_secs(5),
                    &CancellationToken::new(),
                )
                .await
        });
        // Give the `wait` a moment to start listening, then send the callback.
        tokio::time::sleep(Duration::from_millis(50)).await;
        send_callback(port, "/callback?code=the-code&state=the-state")
            .await
            .expect("sends");
        let result = handle.await.expect("joins");
        assert_eq!(
            result,
            Ok(CallbackResult {
                code: "the-code".into()
            })
        );
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn a_mismatched_state_is_an_error() {
        let server = CallbackServer::bind().await.expect("binds");
        let port = port_of(server.redirect_uri());
        let handle = tokio::spawn(async move {
            server
                .wait(
                    "the-state",
                    Duration::from_secs(5),
                    &CancellationToken::new(),
                )
                .await
        });
        tokio::time::sleep(Duration::from_millis(50)).await;
        send_callback(port, "/callback?code=the-code&state=WRONG")
            .await
            .expect("sends");
        let result = handle.await.expect("joins");
        assert!(
            result.is_err(),
            "a mismatched state is an error: {result:?}"
        );
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn the_success_page_is_a_well_formed_http_response() {
        // The browser's tab lands on this reply — a bare body (no status line,
        // no headers) reads to it as a protocol error, so the framing is the
        // whole point of the page existing.
        let server = CallbackServer::bind().await.expect("binds");
        let port = port_of(server.redirect_uri());
        let handle = tokio::spawn(async move {
            server
                .wait(
                    "the-state",
                    Duration::from_secs(5),
                    &CancellationToken::new(),
                )
                .await
        });
        tokio::time::sleep(Duration::from_millis(50)).await;
        let response = callback_response(port, "/callback?code=the-code&state=the-state").await;
        // The flow still works (the framing is additive).
        let result = handle.await.expect("joins");
        assert_eq!(
            result,
            Ok(CallbackResult {
                code: "the-code".into()
            })
        );
        let body = assert_framed(&response, "200 OK");
        assert!(
            body.contains("You can close this tab"),
            "the success page is rendered: {body:?}"
        );
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn a_rejected_callback_answers_http_400() {
        // A rejected callback leaves a browser tab waiting on the connection —
        // silence reads as a broken server, so the rejection is framed too.
        let server = CallbackServer::bind().await.expect("binds");
        let port = port_of(server.redirect_uri());
        let handle = tokio::spawn(async move {
            server
                .wait(
                    "the-state",
                    Duration::from_secs(5),
                    &CancellationToken::new(),
                )
                .await
        });
        tokio::time::sleep(Duration::from_millis(50)).await;
        let response = callback_response(port, "/callback").await;
        let result = handle.await.expect("joins");
        let Err(e) = result else {
            panic!("a callback with no query is an error: {result:?}");
        };
        assert!(e.contains("no query"), "the error text is unchanged: {e}");
        assert_framed(&response, "400 Bad Request");
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn a_timeout_is_an_error() {
        let server = CallbackServer::bind().await.expect("binds");
        let result = server
            .wait(
                "the-state",
                Duration::from_millis(100),
                &CancellationToken::new(),
            )
            .await;
        assert!(result.is_err(), "a timeout is an error: {result:?}");
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn a_cancel_is_an_error() {
        let server = CallbackServer::bind().await.expect("binds");
        let cancel = CancellationToken::new();
        let inner = cancel.clone();
        let handle = tokio::spawn(async move {
            server
                .wait("the-state", Duration::from_secs(5), &inner)
                .await
        });
        tokio::time::sleep(Duration::from_millis(50)).await;
        cancel.cancel();
        let result = handle.await.expect("joins");
        assert!(result.is_err(), "a cancel is an error: {result:?}");
    }

    #[test]
    fn url_decode_handles_percent_encoding() {
        assert_eq!(url_decode("abc"), "abc");
        assert_eq!(url_decode("ab%20cd"), "ab cd");
        assert_eq!(url_decode("%41%42"), "AB");
    }

    // ── the constant-time `state` comparison (T5, issue #126) ──────────────
    //
    // These tests pin BEHAVIOR (equal → true, any difference → false). They do
    // NOT claim to measure timing — the constant-time PROPERTY is pinned by the
    // shape of the loop (no early return on a byte mismatch) plus the structural
    // lint in `tests/provider_oauth_flow.rs` that reddens on a revert to
    // `String !=` (plan §5a, stated honestly).

    #[test]
    fn constant_time_eq_accepts_equal_bytes() {
        assert!(constant_time_eq(b"the-state", b"the-state"));
        assert!(constant_time_eq(b"", b""), "two empty inputs are equal");
    }

    #[test]
    fn constant_time_eq_rejects_a_first_byte_difference() {
        // The PAIR with the next test exists to document data-independence: a
        // short-circuiting compare returns at byte 0 here and only discovers the
        // mismatch at the LAST byte in the sibling test — both must be `false`,
        // and the loop must have run over every byte in both cases.
        assert!(!constant_time_eq(b"Xthe-state", b"the-state"));
    }

    #[test]
    fn constant_time_eq_rejects_a_last_byte_difference() {
        assert!(!constant_time_eq(b"the-statX", b"the-state"));
    }

    #[test]
    fn constant_time_eq_rejects_a_length_mismatch() {
        // A length difference is public information (the state rides in the URL)
        // so it may return early — and it returns `false`.
        assert!(!constant_time_eq(b"the-state", b"the-state-longer"));
        assert!(!constant_time_eq(b"the-state-longer", b"the-state"));
        assert!(!constant_time_eq(b"", b"x"));
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn bind_with_binds_the_named_path_into_the_redirect_uri() {
        // The REQUIRED additive entry point (interface R3/R4 — T6's
        // `redirect_ports` strategy calls this exact signature). Two things are
        // pinned: the `redirect_uri` STRING carries the path appended after the
        // port verbatim, and a callback landing on that path still succeeds
        // (the handler matches any path — the port is the discriminator).
        let server = CallbackServer::bind_with(0, "/callback")
            .await
            .expect("binds on an ephemeral port");
        let uri = server.redirect_uri().to_string();
        let port = port_of_uri(&uri);
        assert_eq!(
            uri,
            format!("http://127.0.0.1:{port}/callback"),
            "the path is appended AFTER the port and returned verbatim"
        );
        let handle = tokio::spawn(async move {
            server
                .wait(
                    "the-state",
                    Duration::from_secs(5),
                    &CancellationToken::new(),
                )
                .await
        });
        tokio::time::sleep(Duration::from_millis(50)).await;
        send_callback(port, "/callback?code=the-code&state=the-state")
            .await
            .expect("sends");
        let result = handle.await.expect("joins");
        assert_eq!(
            result,
            Ok(CallbackResult {
                code: "the-code".into()
            }),
            "a callback on the bound path completes the flow"
        );
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn bind_with_an_empty_path_keeps_the_bare_mcp_host_shape() {
        // The additive-only pin: `bind()` delegates here with `(0, "")` and the
        // MCP redirect URI string is UNCHANGED (no path, no trailing slash) —
        // the `manager.rs` call sites and the `port_of` tests keep parsing it.
        let server = CallbackServer::bind_with(0, "").await.expect("binds");
        let uri = server.redirect_uri().to_string();
        let port = port_of(&uri);
        assert_eq!(uri, format!("http://127.0.0.1:{port}"));
        let via_bind = CallbackServer::bind().await.expect("binds");
        assert!(
            !via_bind.redirect_uri().ends_with('/'),
            "bind()'s shape is byte-identical to the pre-bind_with one: {:?}",
            via_bind.redirect_uri()
        );
    }

    /// A collision in the probe/claim gap costs ONE attempt, not the whole bind —
    /// the race that reddened CI with `EADDRINUSE` (registry: run `45569694538`,
    /// ubuntu, green on re-run at the same SHA).
    ///
    /// ## The injection feeds the production MATCH, and that is the point
    ///
    /// The attempt is injected as a FUNCTION, so the `Err(e) if is_addr_in_use(&e)`
    /// branch — the one that decides "retry or fail" — is the code under test.
    /// Two earlier versions were VACUOUS and both were proven so by mutation
    /// rather than assumed: one tested a collision AFTER the match, so making that
    /// branch return immediately left every test green (caught in review at PR #52);
    /// another doomed a PORT, which is unreachable because the OS hands out
    /// ephemeral ports from a wide non-repeating range (20 consecutive probes on
    /// this host returned 20 distinct numbers).
    ///
    /// The collision below is a REAL `AddrInUse` taken from the OS, so the
    /// classifier sees the value it will see live.
    #[tokio::test]
    async fn a_collision_costs_one_attempt_and_the_bind_still_succeeds() {
        // One collision, then success. With the retry branch made fatal
        // (the pre-fix shape) this FAILS.
        fn one_then_real(n: u32) -> AttemptFuture {
            Box::pin(async move {
                if n == 0 {
                    return Err(collision_error());
                }
                probe_then_claim_inner().await
            })
        }
        let (port, listener) = bind_ephemeral_with(one_then_real)
            .await
            .expect("one collision still yields a bound listener");
        assert!(port > 0, "an ephemeral port is non-zero, got {port}");
        drop(listener);

        // Several collisions still succeed, so the bound is not so small that
        // ordinary contention exhausts it.
        fn four_then_real(n: u32) -> AttemptFuture {
            Box::pin(async move {
                if n < 4 {
                    return Err(collision_error());
                }
                probe_then_claim_inner().await
            })
        }
        let (_p, l) = bind_ephemeral_with(four_then_real)
            .await
            .expect("four collisions still yield a bound listener");
        drop(l);
    }

    /// A NON-collision failure returns IMMEDIATELY — the retry must not mask a
    /// permission or address-family error into 16 pointless attempts and a
    /// misleading "no port" message. This is the other half of the classifier's
    /// contract and what makes the retry safe to add.
    #[tokio::test]
    async fn a_non_collision_failure_does_not_retry() {
        fn always_permission_denied(_n: u32) -> AttemptFuture {
            Box::pin(async {
                Err(std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    "not permitted",
                ))
            })
        }
        let err = bind_ephemeral_with(always_permission_denied)
            .await
            .expect_err("a permission error must surface, not retry");
        assert!(
            err.contains("not permitted"),
            "the real error must reach the caller, got {err:?}"
        );
        assert!(
            !err.contains("attempt"),
            "a non-collision must not be dressed as retry exhaustion, got {err:?}"
        );
    }

    /// The retry is BOUNDED: an attempt that never succeeds must end in an `Err`
    /// rather than spin, because a login that cannot bind must fail into the
    /// manual-URL path (ADR 0018) rather than hang.
    #[tokio::test]
    async fn a_bind_that_cannot_make_progress_ends_in_an_error() {
        fn always_collides(_n: u32) -> AttemptFuture {
            Box::pin(async { Err(collision_error()) })
        }
        let err = bind_ephemeral_with(always_collides)
            .await
            .expect_err("a permanent collision must fail, not spin");
        assert!(
            err.contains("attempt"),
            "the failure must name the attempts it made, got {err:?}"
        );
        assert!(
            (2..=64).contains(&EPHEMERAL_BIND_ATTEMPTS),
            "the retry bound must stay small: got {EPHEMERAL_BIND_ATTEMPTS}"
        );
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn bind_with_a_held_port_is_an_error_the_caller_can_act_on() {
        // T6's sequential `redirect_ports` loop needs a bind collision to be an
        // `Err` (try the next port), never a panic and never a silent rebind.
        let held = CallbackServer::bind_with(0, "/callback")
            .await
            .expect("binds");
        let port = port_of_uri(held.redirect_uri());
        let again = CallbackServer::bind_with(port, "/callback").await;
        assert!(
            again.is_err(),
            "binding the SAME port twice is an Err the caller handles (port {port})"
        );
    }
}
