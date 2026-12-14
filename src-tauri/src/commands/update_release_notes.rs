//! GitHub release notes for the "what's new" panel (Task A4).
//!
//! The updater manifest (`latest.json`) carries a `notes` body, but the release
//! page on GitHub is the authoritative copy: it is what a maintainer edits after
//! the manifest is signed. So the Rust side asks the GitHub REST API for the
//! release body and links the release page, and falls back to the manifest body
//! when GitHub has nothing to say.
//!
//! The one rule that shapes everything here: **this never fails.** A release-notes
//! lookup is decoration on top of an update the user has already been told about.
//! A timeout, a 404, a rate-limit, a malformed body, or no network all collapse to
//! "no notes from GitHub" and the manifest body (or nothing) stands in. The
//! `releaseUrl` is derived from the endpoint, not from the network, so the link
//! survives a dead API too.

use std::time::Duration;

use serde::Serialize;
use tauri::AppHandle;
use tauri_plugin_updater::Update;

/// Hard ceiling on the GitHub request. The check that found this update already
/// returned; nothing here may hold the "update available" answer hostage to a
/// slow API.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(5);

/// The GitHub REST API root. Production always passes this; tests pass a mock.
const GITHUB_API: &str = "https://api.github.com";

/// The notes and the release link the renderer shows for an available update.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseNotes {
    /// The release body, or `None` when neither GitHub nor the manifest had one.
    pub body: Option<String>,
    /// The GitHub release page for the announced version, or `None` when the
    /// updater endpoint is not a GitHub release URL.
    pub release_url: Option<String>,
}

/// `owner/repo` from a GitHub release-download endpoint, or `None` for anything
/// that is not one.
///
/// Only the exact shape the updater publishes is accepted —
/// `https://github.com/{owner}/{repo}/releases/latest/download/latest.json` — so
/// a custom mirror or a bare repo URL yields no slug, and the caller then has no
/// release page to link rather than a guessed one.
pub(crate) fn repo_slug(endpoint: &str) -> Option<String> {
    let url = url::Url::parse(endpoint).ok()?;
    if url.host_str()? != "github.com" {
        return None;
    }
    let segments: Vec<&str> = url.path_segments()?.collect();
    match segments.as_slice() {
        [owner, repo, "releases", "latest", "download", _file]
            if !owner.is_empty() && !repo.is_empty() =>
        {
            Some(format!("{owner}/{repo}"))
        }
        _ => None,
    }
}

/// The GitHub release page for `version`, which the release workflow tags as
/// `v{version}`. Built from the endpoint, not fetched, so the link survives a
/// dead API.
pub(crate) fn derived_release_url(owner: &str, repo: &str, version: &str) -> String {
    format!("https://github.com/{owner}/{repo}/releases/tag/v{version}")
}

/// The release body GitHub holds for `v{target}`, or `None`.
///
/// Never an error. Every failure — a 404 for a tag that is not published yet, a
/// rate limit, a 5xx, a timeout, no network, a body that is not the JSON we
/// expect — is `None`, because the caller has a manifest body to fall back on
/// and a notes panel is never worth failing an update check over.
async fn fetch_release_body(
    api_base: &str,
    owner: &str,
    repo: &str,
    target: &str,
    token: Option<&str>,
    current_version: &str,
) -> Option<String> {
    fetch_release_body_with_timeout(
        api_base,
        owner,
        repo,
        target,
        token,
        current_version,
        REQUEST_TIMEOUT,
    )
    .await
}

/// [`fetch_release_body`] with the request bound INJECTED.
///
/// The seam exists for ONE test — `a_slow_response_times_out_to_no_body_within_the_bound`
/// — and it is what lets that test stop measuring wall-clock against a fixed
/// margin. With the bound injected the test drives a 200 ms bound against a mock
/// that answers at 10 s and asserts the fetch gave up in well under a second, so
/// a loaded runner cannot tip it; the 5 s production constant is untouched and
/// still what every production call site passes.
#[allow(clippy::too_many_arguments)]
async fn fetch_release_body_with_timeout(
    api_base: &str,
    owner: &str,
    repo: &str,
    target: &str,
    token: Option<&str>,
    current_version: &str,
    timeout: Duration,
) -> Option<String> {
    let client = reqwest::Client::builder().timeout(timeout).build().ok()?;
    let url = format!("{api_base}/repos/{owner}/{repo}/releases/tags/v{target}");
    let mut request = client
        .get(url)
        .header("Accept", "application/vnd.github+json")
        .header("User-Agent", format!("Fulcrum/{current_version}"));
    if let Some(token) = token {
        request = request.bearer_auth(token);
    }
    let response = request.send().await.ok()?;
    if !response.status().is_success() {
        return None;
    }
    let json: serde_json::Value = response.json().await.ok()?;
    json.get("body")
        .and_then(serde_json::Value::as_str)
        .filter(|body| !body.trim().is_empty())
        .map(str::to_owned)
}

/// The body to show: GitHub's when it has one, otherwise the manifest's.
///
/// GitHub wins because it is the copy a maintainer edits after the manifest is
/// signed. A blank GitHub body counts as absent, so an empty release page does
/// not hide a perfectly good manifest body.
pub(crate) fn merge(fetched: Option<String>, manifest_body: Option<String>) -> Option<String> {
    fetched
        .filter(|body| !body.trim().is_empty())
        .or(manifest_body)
}

/// The first endpoint in the updater config that is a GitHub release URL.
///
/// Reads the raw JSON the plugin config carries, because the plugin's own
/// `Config` is not public. A malformed entry is skipped rather than fatal, so one
/// bad endpoint cannot hide a good one behind it.
pub(crate) fn first_github_endpoint(updater_cfg: &serde_json::Value) -> Option<String> {
    updater_cfg
        .get("endpoints")?
        .as_array()?
        .iter()
        .filter_map(serde_json::Value::as_str)
        .find(|endpoint| repo_slug(endpoint).is_some())
        .map(str::to_owned)
}

/// The notes and release link for an available update. Never fails.
///
/// The manifest body is the fallback and the GitHub release body the preferred
/// copy (see [`merge`]). The release link is derived from the endpoint, so it is
/// present whenever the endpoint is a GitHub release URL, even when the API call
/// fails.
///
/// The request is always anonymous (`token` is `None`): the ambient
/// `GITHUB_TOKEN` / `GH_TOKEN` environment is deliberately NOT read, so a
/// developer's shell credential never leaks into a shipped client's requests.
/// The bearer seam stays on [`fetch_release_body`] for a future
/// **Connections → GitHub** integration (ADR 0121).
pub async fn resolve(app: &AppHandle, update: &Update) -> ReleaseNotes {
    let updater_cfg = app
        .config()
        .plugins
        .0
        .get("updater")
        .cloned()
        .unwrap_or(serde_json::Value::Null);
    let endpoint = first_github_endpoint(&updater_cfg);
    let slug = endpoint.as_deref().and_then(repo_slug);

    let (fetched, release_url) = match slug.as_deref().and_then(|s| s.split_once('/')) {
        Some((owner, repo)) => {
            let fetched = fetch_release_body(
                GITHUB_API,
                owner,
                repo,
                &update.version,
                None,
                &update.current_version,
            )
            .await;
            let release_url = derived_release_url(owner, repo, &update.version);
            (fetched, Some(release_url))
        }
        None => (None, None),
    };

    ReleaseNotes {
        body: merge(fetched, update.body.clone()),
        release_url,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ENDPOINT: &str =
        "https://github.com/danielcherubini/archimedes-desktop/releases/latest/download/latest.json";

    #[test]
    fn repo_slug_reads_owner_and_repo_from_the_endpoint() {
        assert_eq!(
            repo_slug(ENDPOINT),
            Some("danielcherubini/archimedes-desktop".to_string())
        );
    }

    #[test]
    fn repo_slug_refuses_a_non_github_endpoint() {
        assert_eq!(repo_slug("https://updates.example.com/latest.json"), None);
    }

    #[test]
    fn repo_slug_refuses_a_github_url_that_is_not_a_release_download() {
        assert_eq!(repo_slug("https://github.com/owner/repo"), None);
        assert_eq!(repo_slug("https://github.com/owner"), None);
        assert_eq!(repo_slug("not a url"), None);
    }

    #[test]
    fn derived_release_url_points_at_the_v_prefixed_tag() {
        assert_eq!(
            derived_release_url("danielcherubini", "archimedes-desktop", "0.9.3"),
            "https://github.com/danielcherubini/archimedes-desktop/releases/tag/v0.9.3"
        );
    }

    // ── the fetcher ──────────────────────────────────────────────────────
    //
    // Every case the plan names. The fetcher is pointed at a wiremock server
    // through `api_base`; production passes `https://api.github.com`. Nothing
    // here touches the real GitHub API.

    const OWNER: &str = "danielcherubini";
    const REPO: &str = "archimedes-desktop";

    /// The mock's path for the tag lookup this fetcher makes.
    fn tag_path(version: &str) -> String {
        format!("/repos/{OWNER}/{REPO}/releases/tags/v{version}")
    }

    /// Fetch against a mock server for `OWNER/REPO` at `target` (no token).
    async fn fetch_from(server: &wiremock::MockServer, target: &str) -> Option<String> {
        fetch_release_body(&server.uri(), OWNER, REPO, target, None, "0.9.2").await
    }

    #[tokio::test]
    async fn a_release_with_a_body_returns_that_body() {
        let server = wiremock::MockServer::start().await;
        wiremock::Mock::given(wiremock::matchers::method("GET"))
            .and(wiremock::matchers::path(tag_path("0.9.3")))
            .respond_with(
                wiremock::ResponseTemplate::new(200)
                    .set_body_json(serde_json::json!({ "body": "Fixed the thing." })),
            )
            .mount(&server)
            .await;

        assert_eq!(
            fetch_from(&server, "0.9.3").await,
            Some("Fixed the thing.".to_string())
        );
    }

    #[tokio::test]
    async fn a_404_is_no_body_and_never_an_error() {
        // A tag that does not exist (a draft, a re-tag in flight) is the common
        // miss. It must read as "no GitHub body", not as a failure.
        let server = wiremock::MockServer::start().await;
        wiremock::Mock::given(wiremock::matchers::method("GET"))
            .and(wiremock::matchers::path(tag_path("0.9.3")))
            .respond_with(wiremock::ResponseTemplate::new(404))
            .mount(&server)
            .await;

        assert_eq!(fetch_from(&server, "0.9.3").await, None);
    }

    #[tokio::test]
    async fn a_server_error_is_no_body_and_never_an_error() {
        let server = wiremock::MockServer::start().await;
        wiremock::Mock::given(wiremock::matchers::method("GET"))
            .and(wiremock::matchers::path(tag_path("0.9.3")))
            .respond_with(wiremock::ResponseTemplate::new(500))
            .mount(&server)
            .await;

        assert_eq!(fetch_from(&server, "0.9.3").await, None);
    }

    #[tokio::test]
    async fn a_malformed_body_is_no_body_and_never_an_error() {
        let server = wiremock::MockServer::start().await;
        wiremock::Mock::given(wiremock::matchers::method("GET"))
            .and(wiremock::matchers::path(tag_path("0.9.3")))
            .respond_with(wiremock::ResponseTemplate::new(200).set_body_string("<html>nope"))
            .mount(&server)
            .await;

        assert_eq!(fetch_from(&server, "0.9.3").await, None);
    }

    #[tokio::test]
    async fn a_null_or_blank_body_is_no_body() {
        // GitHub returns `"body": null` for a release with no notes, and a
        // maintainer can save an all-whitespace body. Neither is notes.
        for body in [serde_json::Value::Null, serde_json::json!("   \n  ")] {
            let server = wiremock::MockServer::start().await;
            wiremock::Mock::given(wiremock::matchers::method("GET"))
                .and(wiremock::matchers::path(tag_path("0.9.3")))
                .respond_with(
                    wiremock::ResponseTemplate::new(200)
                        .set_body_json(serde_json::json!({ "body": body })),
                )
                .mount(&server)
                .await;

            assert_eq!(fetch_from(&server, "0.9.3").await, None, "body {body:?}");
        }
    }

    #[tokio::test]
    async fn a_slow_response_times_out_to_no_body_within_the_bound() {
        // The bound is the whole point: a hung API must not hold the update
        // answer. The mock answers after 10 s; the fetcher gives up at the
        // INJECTED 200 ms bound (see below for why the bound is injected and not
        // the 5 s production constant).
        let server = wiremock::MockServer::start().await;
        wiremock::Mock::given(wiremock::matchers::method("GET"))
            .and(wiremock::matchers::path(tag_path("0.9.3")))
            .respond_with(
                wiremock::ResponseTemplate::new(200)
                    .set_delay(Duration::from_secs(10))
                    .set_body_json(serde_json::json!({ "body": "too late" })),
            )
            .mount(&server)
            .await;

        // THE BOUND IS INJECTED, and the reason is a measured flake rather than a
        // preference. This test used to run the 5 s production bound against a
        // 10 s mock and assert `elapsed < 9 s` — a FIXED 4 s margin on a wall
        // clock, so a runner that stalls the request by more than that read as
        // "the bound is broken". Registered in the desktop's
        // `docs/agents/flake-registry.md` against CI run `47612966985` (macOS,
        // `push`), whose sibling `pull_request` run at the identical commit
        // `47612971548` passed the same leg outright, and which went green on the
        // first re-run. Note WHICH assertion fired there: the `None` arm below —
        // the behaviour under test — held; only the elapsed bound tripped.
        //
        // The production constant is unchanged and is still what every production
        // call site passes; only this test injects, so a 200 ms bound against a
        // 10 s mock gives a 9.8 s margin instead of a 4 s one, at ~1/25th the
        // runtime. Widening the 9 s ceiling instead would have deleted the only
        // thing this test asserts.
        const INJECTED_BOUND: Duration = Duration::from_millis(200);
        let started = std::time::Instant::now();
        let got = fetch_release_body_with_timeout(
            &server.uri(),
            OWNER,
            REPO,
            "0.9.3",
            None,
            "0.9.2",
            INJECTED_BOUND,
        )
        .await;
        let elapsed = started.elapsed();

        assert_eq!(got, None, "a response past the bound must not be used");
        // Well inside the injected bound: a hung fetch that DID honour the bound
        // gives up at ~200 ms, so anything under 2 s is a pass with a 10x margin.
        // The old shape needed 9 s of headroom because the bound was 5 s.
        assert!(
            elapsed < Duration::from_secs(2),
            "the fetch must give up near the injected bound, took {elapsed:?}"
        );
        // And the production bound is still the production one — pinning the
        // constant so an edit that widens it for speed reddens here rather than
        // silently changing shipped behaviour.
        assert_eq!(REQUEST_TIMEOUT, Duration::from_secs(5));
    }

    #[tokio::test]
    async fn a_network_failure_is_no_body_and_never_an_error() {
        // Nothing listening: the connection is refused. Same answer as a 404.
        let got =
            fetch_release_body("http://127.0.0.1:1", OWNER, REPO, "0.9.3", None, "0.9.2").await;
        assert_eq!(got, None);
    }

    #[tokio::test]
    async fn the_request_carries_the_github_accept_and_user_agent_headers() {
        // GitHub's REST API wants the vendor media type, and it rejects requests
        // with no User-Agent. The UA names the version doing the asking, so a
        // support question about rate limits can be traced to a build.
        let server = wiremock::MockServer::start().await;
        wiremock::Mock::given(wiremock::matchers::method("GET"))
            .and(wiremock::matchers::path(tag_path("0.9.3")))
            .and(wiremock::matchers::header(
                "accept",
                "application/vnd.github+json",
            ))
            .and(wiremock::matchers::header("user-agent", "Fulcrum/0.9.2"))
            .respond_with(
                wiremock::ResponseTemplate::new(200)
                    .set_body_json(serde_json::json!({ "body": "matched" })),
            )
            .expect(1)
            .mount(&server)
            .await;

        assert_eq!(
            fetch_from(&server, "0.9.3").await,
            Some("matched".to_string()),
            "the headers were not sent, so the mock did not match"
        );
    }

    #[tokio::test]
    async fn a_token_is_sent_as_a_bearer_credential_when_given() {
        let server = wiremock::MockServer::start().await;
        wiremock::Mock::given(wiremock::matchers::method("GET"))
            .and(wiremock::matchers::path(tag_path("0.9.3")))
            .and(wiremock::matchers::header(
                "authorization",
                "Bearer ghp_test",
            ))
            .respond_with(
                wiremock::ResponseTemplate::new(200)
                    .set_body_json(serde_json::json!({ "body": "authed" })),
            )
            .expect(1)
            .mount(&server)
            .await;

        assert_eq!(
            fetch_release_body(
                &server.uri(),
                OWNER,
                REPO,
                "0.9.3",
                Some("ghp_test"),
                "0.9.2"
            )
            .await,
            Some("authed".to_string())
        );
    }

    #[tokio::test]
    async fn no_token_sends_no_authorization_header() {
        // A signed-out user must not send a header at all — an empty
        // `Authorization` is a 401, not an anonymous request.
        let server = wiremock::MockServer::start().await;
        wiremock::Mock::given(wiremock::matchers::method("GET"))
            .and(wiremock::matchers::path(tag_path("0.9.3")))
            .respond_with(
                wiremock::ResponseTemplate::new(200)
                    .set_body_json(serde_json::json!({ "body": "anon" })),
            )
            .mount(&server)
            .await;

        let _ = fetch_from(&server, "0.9.3").await;
        let received = server.received_requests().await.expect("recording enabled");
        assert_eq!(received.len(), 1);
        assert!(
            received[0].headers.get("authorization").is_none(),
            "an unauthenticated request must carry no Authorization header"
        );
    }

    // ── merge: GitHub wins, the manifest body is the fallback ────────────

    #[test]
    fn merge_prefers_the_github_body() {
        assert_eq!(
            merge(Some("from github".into()), Some("from manifest".into())),
            Some("from github".to_string())
        );
    }

    #[test]
    fn merge_falls_back_to_the_manifest_body() {
        assert_eq!(
            merge(None, Some("from manifest".into())),
            Some("from manifest".to_string())
        );
    }

    #[test]
    fn merge_is_none_when_neither_has_a_body() {
        assert_eq!(merge(None, None), None);
    }

    #[test]
    fn merge_treats_a_blank_github_body_as_absent() {
        assert_eq!(
            merge(Some("   ".into()), Some("from manifest".into())),
            Some("from manifest".to_string())
        );
    }

    // ── the endpoint the plugin config carries ───────────────────────────

    #[test]
    fn first_github_endpoint_picks_the_first_github_url() {
        let cfg = serde_json::json!({
            "endpoints": [
                "https://updates.example.com/latest.json",
                ENDPOINT,
            ]
        });
        assert_eq!(first_github_endpoint(&cfg).as_deref(), Some(ENDPOINT));
    }

    #[test]
    fn first_github_endpoint_is_none_without_endpoints() {
        assert_eq!(first_github_endpoint(&serde_json::json!({})), None);
        assert_eq!(
            first_github_endpoint(&serde_json::json!({ "endpoints": [] })),
            None
        );
    }

    #[test]
    fn first_github_endpoint_skips_a_malformed_entry() {
        let cfg = serde_json::json!({ "endpoints": ["not a url", ENDPOINT] });
        assert_eq!(first_github_endpoint(&cfg).as_deref(), Some(ENDPOINT));
    }

    // ── the wire contract the renderer reads ─────────────────────────────

    #[test]
    fn the_wire_form_is_camel_case_and_carries_release_url() {
        // The renderer reads `releaseUrl`. A snake_case `release_url` here would
        // serialize without error and simply never reach the UI — no compile
        // failure, no runtime error, just a missing link. So the spelling of the
        // field on the wire is pinned, not inferred from the Rust name.
        use crate::commands::update::CheckOutcome;

        let outcome = CheckOutcome::Available {
            version: "0.9.3".to_string(),
            notes: Some("body".to_string()),
            release_url: Some("https://github.com/o/r/releases/tag/v0.9.3".to_string()),
            date: None,
        };
        let wire = serde_json::to_value(&outcome).expect("the outcome serializes");
        assert_eq!(wire["state"], "available");
        assert_eq!(
            wire["releaseUrl"], "https://github.com/o/r/releases/tag/v0.9.3",
            "the wire field must be camelCase `releaseUrl`: {wire}"
        );
        assert!(
            wire.get("release_url").is_none(),
            "no snake_case `release_url` may leak onto the wire: {wire}"
        );
    }

    #[test]
    fn an_absent_release_url_serializes_as_null_not_missing() {
        // The renderer's type is `releaseUrl?: string | null`. A `null` is the
        // honest "no release page" answer (a non-GitHub endpoint); the key must
        // still be present so the field is never silently dropped.
        use crate::commands::update::CheckOutcome;

        let outcome = CheckOutcome::Available {
            version: "0.9.3".to_string(),
            notes: None,
            release_url: None,
            date: None,
        };
        let wire = serde_json::to_value(&outcome).expect("the outcome serializes");
        assert!(
            wire.get("releaseUrl").is_some(),
            "key must be present: {wire}"
        );
        assert!(wire["releaseUrl"].is_null());
    }
}
