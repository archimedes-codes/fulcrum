//! `specstream_search` — ADR 0121's desktop-owned **Search provider**, and the second
//! tenant of `host_tools` after [`super::session::mark_done`].
//!
//! # Why this verb exists HERE, and why it is not called `web_search`
//!
//! ADR 0121's discriminator: a Search provider's substance acts on host-owned state —
//! the person's API key and proxy setting — and on nothing the engine confines, so it
//! is a Host tool. The mechanism is already in place and this file is its proof: the
//! Supervisor is the only process with the [`Db`], so the key is a SQLite read, and
//! the crate's hardened fetcher is reachable from here through the desktop's re-export
//! at `agent/web.rs` (`pub use archimedes_codes_harness_web::{cache, config, net, providers,
//! tools}`), which means this verb inherits the SSRF blocklist, the DNS-rebind
//! `resolve_to_addrs` pinning, the 5 MB / 15 s / 10 s bounds, and
//! `strip_cross_origin_headers`' credential removal on a cross-origin hop — without
//! the crate shipping a release, which is the whole decision.
//!
//! The NAME cannot be `web_search`: `host_entries` (`tools/exec/registry.rs`) DROPS any
//! host spec whose name `tool_specs()` already carries, and `web_search` is one of the
//! crate's 19. A verb spelled that way would be silently un-advertised.
//! `super::super::tests::surface`'s disjointness case is the pin.
//!
//! # What the move does NOT buy, and cannot
//!
//!   * **No `get_search_content` continuity.** `web/cache.rs`'s `global_cache()` is a
//!     `static OnceLock` living in the **Worker**; this process cannot write it, so a
//!     minted `responseId` would be a handle that can never resolve. `details`
//!     therefore carries `provider`, `resultCount` and `results` and NOTHING else —
//!     all three are already in the frozen producer vocabulary of
//!     `src/lib/toolDetailsRegistry.test.ts`, so a fourth key (a `responseId`, or the
//!     cost below) is four coordinated edits there PLUS its `PRODUCER_KEYS.length`
//!     pin, which `exec/session.rs`'s "four coordinated edits" comment undercounts.
//!   * **No failover, no `defaultProvider`.** `AVAILABILITY_ORDER` / `SEARCH_PROVIDERS`
//!     are crate constants. This verb is an ADDITIONAL door to the live web, not a
//!     seventh entry in the engine's ladder.
//!   * **No user Abort.** See the deadline section below.
//!
//! # The endpoint is a `const`, and that is the SSRF stance
//!
//! `net.rs` EXPLICITLY allows loopback (`127.0.0.0/8`, `::1`) — ADR 0057, local dev
//! access is essential for a coding agent — so nothing here re-guards it, and nothing
//! here needs to: the URL is a constant this file constructs, never a value the model
//! or a Settings field supplies. The moment the base URL becomes configurable, a
//! private or loopback host MUST be refused client-side before the fetch, because
//! `safe_fetch` will not do it for you.
//!
//! # The deadline, and what it does not cover
//!
//! One [`super::with_board_deadline`] (`HOST_CALL_TIMEOUT` = 30 s) wraps the whole
//! verb, and it is entered DIRECTLY rather than through [`super::spawn_host_call`]:
//! that helper parks a SYNC closure on the blocking pool because `rusqlite` is a
//! blocking driver, and an `async` fetch inside it would park a blocking-pool thread
//! for the duration of a socket. The `Db` read this verb does is the one blocking
//! piece, so it goes on the pool by itself, inside the one deadline.
//!
//! The budget works because `safe_fetch`'s own `OVERALL_TIMEOUT` is 15 s inside the
//! 30 s backstop — so exactly ONE fetch fits, and a future version that retried or
//! fetched twice in sequence would NOT fit and must widen the bound deliberately
//! rather than by accident.
//!
//! What the bound does NOT do is carry a user's Abort. `exec::run` has no `ctx.cancel`
//! in this process (the Worker holds the turn token, not the Supervisor), so the
//! [`CancellationToken`] passed to `safe_fetch` is a fresh, never-cancelled one — the
//! same shape `commands/settings.rs`'s Test button uses. A user who stops the turn
//! while this call is in flight therefore waits out the fetch. Recorded, not fixed:
//! threading a token here means a new parameter on `exec::run`, and `router.rs` — the
//! only caller — is size-ratcheted at its recorded figure with zero headroom.
//!
//! One verb test in the mirror child,
//! `agent::host_tools::tests::search::specstream_search_with_a_stored_key_gets_past_the_key_gate`,
//! spends this budget on PURPOSE and against the REAL endpoint: it points at
//! `SPECSTREAM_SEARCH_URL` rather than a `wiremock` because its subject is which gate
//! the call stopped at (the key gate, or the vendor's), and only the shipped constant
//! can answer that. It accepts `Ok` or `Err` and requires only that the sentence is not
//! the config refusal, so it cannot fail on the network — but on a host that resolves
//! DNS while blackholing TCP it costs `safe_fetch`'s 10 s `CONNECT_TIMEOUT`, and it is
//! the ONLY non-ignored test in the lib suite that makes a live public egress call. A
//! slow suite with that one test at the top of the timing list is the clock, not a
//! flake.
//!
//! # The proxy: two legs of the crate's ladder, and why the third is missing
//!
//! The crate resolves a web proxy as `HTTPS_PROXY` → `HTTP_PROXY` → `settings.proxy`
//! — the `proxy` arm of `archimedes-codes-harness-web`'s `WebConfig::from_web_settings`, cited by
//! symbol because that ladder is unchanged from 0.8.0 through the pinned 0.10.0.
//! This file implements the FIRST TWO and not the third, and the third is not
//! laziness: `exec::run` carries no
//! `config_dir`, so nothing below it can call `load_settings`, and reaching one means
//! threading a parameter through `router.rs`, which is size-ratcheted with ZERO
//! headroom. A process-global config-dir singleton was rejected as the worse option —
//! it is invisible state that a test cannot reset.
//!
//! Why the env half is the load-bearing half: `safe_fetch`'s `else` arm is
//! `builder.no_proxy()`, which ACTIVELY disables reqwest's own env/system proxy
//! detection. Passing `proxy: None` therefore means *no proxy at all*, not "fall back
//! to the environment", so an implementation that skipped the env ladder would send a
//! corporate-network user's search out directly and fail. `settings.web.proxy` is the
//! one leg not honoured here — a real, recorded gap. It is not a regression: NO
//! existing desktop HTTP call honours that field today either.

use std::sync::Arc;

use reqwest::header::{HeaderMap, HeaderValue, AUTHORIZATION, CONTENT_TYPE};
use serde::Deserialize;
use serde_json::{json, Value};
use tokio_util::sync::CancellationToken;

use super::{missing, req_str, to_details, with_board_deadline};
use crate::agent::tools::ToolResult;
use crate::agent::web::net::{safe_fetch, FetchOpts, NetError};
use crate::agent::web::providers::common::{
    clean_snippet, format_http_error, format_provider_error, truncate_results,
};
use crate::agent::web::providers::types::SearchResultItem;
use crate::storage::{Db, HostToolError};

/// The ONE endpoint this verb can reach. A `const` on purpose — see the module
/// header's SSRF section. Verified against the vendor's own OpenAPI at plan time:
/// `POST /v1/web-search` (`operationId: webSearchPost`) is preferred over the GET
/// twin because the question then never appears in an address.
///
/// Pinned by a literal in the inline test below, because the SSRF stance argued above
/// is otherwise a docblock and nothing else.
const SPECSTREAM_SEARCH_URL: &str = "https://api.specstream.ai/v1/web-search";

/// The provider id: the storage key this verb fetches its credential under, and the id
/// the Settings row writes under. **The single owner of that spelling in Rust.**
///
/// WHY IT IS HERE. This string used to live twice — five literals in this file, plus
/// `pub const SPECSTREAM_PROVIDER_ID` in `commands/search_providers.rs` — and the test
/// joining them asserted the const equalled a literal re-typed into the test, which
/// survives renaming all five literals here while the Settings row keeps writing under
/// `specstream`: a configured provider that then refuses with "no API key configured".
/// One `const`, named at every site, makes that drift unrepresentable instead of
/// tested-for.
///
/// WHY THIS HOME IS LEGAL. Production `agent/` code names `crate::commands::` ZERO
/// times (three occurrences in code, all three inside `#[cfg(test)]` regions, and this
/// very docblock spells the path twice more in prose — three in code, five in text), so
/// the verb cannot name the IPC layer's const, and the reverse edge is the ordinary one
/// — `commands/settings.rs` already names
/// `crate::agent::host_tools::host_tool_specs()` to build the very tool list this verb
/// appears in. `commands/search_providers.rs` reaching the same module is that edge.
/// The path it spells is `crate::agent::host_tools::SPECSTREAM_PROVIDER_ID`, one
/// `pub(crate) use` hop in `host_tools/mod.rs` — the hop that file ALREADY carries for
/// `exec::run`, for the identical reason: `exec` is a private module and the crate's
/// other half needs two of its names.
///
/// THE SENTENCE ABOVE IS PINNED, not measured, and it used to be only measured — which
/// is what made it worth nothing: `tests/agent_layering_census.rs`
/// (`agent_production_code_never_names_the_ipc_layer`) walks `src-tauri/src/agent`,
/// strips comments and the `#[cfg(test)]` regions, and refuses any production line that
/// names the IPC layer. So a future `agent/` file that names `crate::commands::` reddens
/// that census instead of quietly making THIS paragraph false while everything still
/// compiles. Its sibling
/// `the_walk_is_not_blind_every_live_hit_is_in_a_test_target` pins the "three in code"
/// figure below, so the number in this sentence cannot rot either.
///
/// Two homes were rejected. `storage/db/search_providers.rs` is nameable by both layers
/// but its own header states it holds NO provider vocabulary — "keyed by the CALLER's
/// `provider_id` string and nothing else" — and a provider-name const there would make
/// that false. `config.rs` is the leaf both depend on but owns the settings DOCUMENT,
/// and this id is not a settings field.
///
/// The id is a `const` and not an enum for Task 1's reason: a second desktop-owned
/// provider is one row plus one entry in the Settings layer's list, not a table, a
/// migration or a crate release (ADR 0121).
pub(crate) const SPECSTREAM_PROVIDER_ID: &str = "specstream";

/// The advertised range, and the bound, in one place.
///
/// The spec in `host_tools/specs.rs` tells the model "1 to 20" and nothing outside
/// that range may leave this process. The vendor's GET documentation says 1..100
/// (1..200 with images) and its POST body schema restates no bounds at all, so the
/// narrower pair is OURS — an advertised bound the executor does not enforce is a
/// prompt that lies, and `0` in particular is not "zero results" but an unspecified
/// request on a metered API.
///
/// HOW the range is enforced, stated precisely because "clamped" alone is not what the
/// code does: a value `serde_json` cannot read as a `u64` is REFUSED, and only a `u64`
/// is CLAMPED. A negative, a float and a non-number all fail `Value::as_u64()` and take
/// the refusal arm naming the key ([`missing_count`]); `0` and `50` are genuine `u64`s
/// and take the clamp. That split is deliberate — `50` is a count the model did send and
/// simply asked too many of, while `1.5` is a mis-typed count and rounding it would
/// invent a number nobody sent — but either way the process sends nothing outside
/// `MIN_RESULTS..=MAX_RESULTS`, which is the invariant the spec's sentence promises.
/// The same bound then applies to the ANSWER (`SpecStreamPage::results`), so a vendor
/// that ignores `num` cannot over-deliver into a transcript row either.
const MIN_RESULTS: u64 = 1;
const MAX_RESULTS: u64 = 20;

/// `specstream_search` — live web results, as ranked sources.
///
/// `params`: `{ query: String }` required; `num_results: Integer` optional.
///
/// The signature is every other verb's signature, and that is the point of ADR 0121:
/// the key lives in SQLite precisely so this arm could take `db: &Arc<Db>` from
/// `exec::run` with no signature change and no `router.rs` edit.
pub(super) async fn specstream_search(
    db: &Arc<Db>,
    params: &Value,
) -> Result<ToolResult, HostToolError> {
    specstream_search_inner(db, params, SPECSTREAM_SEARCH_URL).await
}

/// The same body with the endpoint as an argument, TEST-ONLY.
///
/// A door has to exist for the cases whose subject is the REQUEST BYTES — the clamp,
/// the bearer header, which credential won — because nothing aimed at a public vendor
/// can observe them, and a test that asserted only the verdict would pass with the
/// body mis-built. This is the ONLY way to redirect the fetch, it is compiled out of
/// the shipped binary, and [`specstream_search`] above is the sole production entry,
/// so `SPECSTREAM_SEARCH_URL` remains the only endpoint a real Session can reach.
#[cfg(test)]
pub(crate) async fn specstream_search_at(
    db: &Arc<Db>,
    params: &Value,
    endpoint: &str,
) -> Result<ToolResult, HostToolError> {
    specstream_search_inner(db, params, endpoint).await
}

async fn specstream_search_inner(
    db: &Arc<Db>,
    params: &Value,
    endpoint: &str,
) -> Result<ToolResult, HostToolError> {
    // THE ARGUMENT, read before anything else, on the shared `req_str` rule: a model
    // that gets `missing or invalid `query` string` can fix it; one that gets
    // `invalid params` cannot. An all-whitespace query is refused too — it is the same
    // non-answer, and the crate's own `validate_query` refuses it.
    let query = req_str(params, "query")?.trim().to_string();
    if query.is_empty() {
        return Err(missing("query"));
    }

    // One deadline for the whole verb — see the module header for why this is entered
    // directly and not through `spawn_host_call`.
    let db = db.clone();
    let endpoint = endpoint.to_string();
    with_board_deadline("specstream_search", async move {
        // ── 1. The credential: env FIRST, then the stored row ───────────────
        //
        // Read PER CALL and never cached at startup, matching the crate's layering
        // (the env-first `or_else` chain in `WebConfig::from_web_settings`) at the
        // site that resolves it. Storage answers from
        // the row and ONLY from the row (`db/search_providers.rs`'s own rule), so the
        // precedence has exactly one home — here — and the Settings screen and the live
        // request cannot drift apart.
        //
        // The env arm is `.trim()`-filtered for the same reason the store trims: a
        // `SPECSTREAM_API_KEY=""` left by a half-configured shell profile is not a key.
        let env_key = std::env::var("SPECSTREAM_API_KEY")
            .ok()
            .filter(|v| !v.trim().is_empty());
        let key = match env_key {
            Some(key) => Some(key),
            // The one blocking piece, so the one piece on the pool (`rusqlite` holds a
            // connection mutex; `spawn_host_call`'s own doc states why that matters).
            None => {
                let reader = db.clone();
                let stored = tokio::task::spawn_blocking(move || {
                    Db::search_provider_api_key(&reader, SPECSTREAM_PROVIDER_ID)
                })
                .await
                .map_err(|e| HostToolError::Io {
                    message: format!("Supervisor `specstream_search` key lookup failed: {e}"),
                })??;
                stored.filter(|v| !v.trim().is_empty())
            }
        };
        let Some(key) = key else {
            // `Invalid` and NOT `Io`: the call was well-formed and is simply not
            // admissible yet. And it names BOTH places a key can live, because naming
            // one sends a person to a dead end — Settings is the only answer inside the
            // app, the env var is the only answer for a headless run.
            return Err(HostToolError::Invalid {
                message: "no SpecStream API key configured — add one in Settings \
                          ▸ Web search, or set SPECSTREAM_API_KEY"
                    .to_string(),
            });
        };

        // ── 2. The count: `u64` values are CLAMPED, anything else is REFUSED ─────
        //
        // What the code actually does, stated because the advertised bound and the
        // enforced one must be describable in one sentence: `Value::as_u64()` is `None`
        // for a negative, for any float and for a non-number, so `-5` and `1.5` land in
        // the REFUSAL arm, not the clamp. Only a genuine `u64` reaches `clamp`. That
        // asymmetry is deliberate — a float is a model that mis-typed a count, and
        // quietly rounding it invents a number nobody sent on a metered API, while `50`
        // is a number the model did send and simply asked for too many of. The spec in
        // `host_tools/specs.rs` advertises "1 to 20" and the sentence below states the
        // same pair, so a refusal is never about a bound the model was not told.
        let num_results = match params.get("num_results") {
            None | Some(Value::Null) => 5,
            Some(v) => v
                .as_u64()
                .ok_or_else(|| missing_count("num_results"))?
                .clamp(MIN_RESULTS, MAX_RESULTS),
        };

        // ── 3. The request ─────────────────────────────────────────────────
        let mut headers = HeaderMap::new();
        // `Authorization: Bearer`, which is what THIS vendor's OpenAPI specifies — the
        // `x-api-key` scheme `keenable.rs` uses would be a 401 here. `strip_cross_origin
        // _headers` removes `authorization` on a cross-origin hop, so a redirect away
        // from the vendor does not carry the key with it.
        headers.insert(
            AUTHORIZATION,
            HeaderValue::from_str(&format!("Bearer {key}")).map_err(|_| {
                HostToolError::Invalid {
                    message: "the SpecStream API key could not go out as an authorization \
                          header: it contains a character the header grammar refuses. A \
                          stored key is kept verbatim, so re-save it without the stray \
                          control character."
                        .to_string(),
                }
            })?,
        );
        // Enforced by the API, not a negotiation hint — the same lesson `keenable.rs`
        // records for its own POST.
        headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));

        // `compact: true` is the vendor's own "sources only, no answer / rows / passages
        // / handoff" mode, which is exactly the title + url + snippet shape this verb's
        // formatting and the frozen `details` vocabulary assume. Our public `query` maps
        // to the vendor's `q` HERE, so the model never learns the vendor's spelling.
        let body = json!({ "q": query, "num": num_results, "compact": true });
        let body_bytes = serde_json::to_vec(&body).map_err(|e| HostToolError::Invalid {
            message: e.to_string(),
        })?;

        let opts = FetchOpts {
            method: reqwest::Method::POST,
            headers,
            body: Some(body_bytes),
            proxy: proxy_from_env(),
        };
        // A fresh, never-cancelled token: `exec::run` has no `ctx.cancel` in this
        // process, so there is nothing to wire it to (module header).
        let cancel = CancellationToken::new();

        // ── 4. The fetch, through the crate's hardened path ────────────────
        let outcome = safe_fetch(&endpoint, &opts, &cancel).await?;
        if !(200..300).contains(&outcome.status) {
            // The vendor documents `402` ("No key: the x402 PaymentRequired answer for
            // this one call") and a `default` error envelope. Both must reach the model
            // as a sentence NAMING THE STATUS — a 401, a 402 and a 429 need three
            // different fixes. The crate's own helper, so a Search failure reads the
            // same shape whichever of the seven providers produced it.
            return Err(HostToolError::Io {
                message: vendor_error_sentence(outcome.status, &outcome.body),
            });
        }

        // ── 5. The answer ──────────────────────────────────────────────────
        let body_str = String::from_utf8_lossy(&outcome.body);
        let page = parse_specstream(&body_str)?;

        // THE RESPONSE IS BOUNDED TOO, and not only by the request above. `num_results`
        // is the number the clamp sent and the number the vendor is asked to honour; if
        // it sends more, `results()` has already cut them (see its docblock for the
        // transcript-row argument and the six crate providers that do the same).
        let results = page.results(num_results as usize);

        // ZERO RESULTS IS AN ANSWER. The repo's own rule (`board.rs`: an absent card is
        // `Ok`, because an `is_error` result invites the model to retry the same call),
        // and here the rule costs real money — a metered call that legitimately found
        // nothing must not be re-spent chasing a failure that never happened.
        let mut details = to_details("results", &results)?;
        let obj = details
            .as_object_mut()
            .expect("`to_details` builds a one-key object");
        // EXACTLY three keys. No `responseId` (this process cannot back one) and no
        // `priceUsd` (a fourth producer key is four edits plus a length pin, and a cost
        // a user is told about needs no renderer — it rides the text below).
        obj.insert("provider".to_string(), json!(SPECSTREAM_PROVIDER_ID));
        obj.insert("resultCount".to_string(), json!(results.len()));

        if results.is_empty() {
            let mut text = format!(
                "no results from SpecStream for `{query}` — the search ran and found \
                 nothing, so try different words"
            );
            if let Some(cost) = page.price_line() {
                text.push('\n');
                text.push_str(&cost);
            }
            return Ok(ToolResult::ok_text(text, Some(details)));
        }

        // The crate's own text shape (`web/tools.rs`): `[title](url)`, a blank line, the
        // snippet — joined by blank lines.
        let entries: Vec<String> = results
            .iter()
            .map(|r| {
                let mut entry = format!("[{}]({})", r.title, r.url);
                if !r.snippet.trim().is_empty() {
                    entry.push('\n');
                    entry.push_str(r.snippet.trim());
                }
                entry
            })
            .collect();
        let mut text = entries.join("\n\n");
        if let Some(cost) = page.price_line() {
            text.push_str("\n\n");
            text.push_str(&cost);
        }
        Ok(ToolResult::ok_text(text, Some(details)))
    })
    .await
}

/// The count parameter's refusal, and why it is not [`missing`].
///
/// `missing` says "missing or invalid `{key}` **string**" — true of every parameter the
/// board verbs take, and WRONG of this one. A model that sent `num_results: 1.5` and
/// got told its *string* was invalid will go and "fix" the type of a parameter that was
/// already numeric, which is a refusal that sends the fix in the wrong direction. What
/// the shared helper exists to guarantee is kept: the sentence NAMES THE KEY. What is
/// dropped is the noun that mis-describes it, and the advertised range is restated so
/// the model has something to aim at rather than a second guess.
///
/// Local to this verb because `missing` lives in `exec/mod.rs` above the split: its
/// two readers, `req_str` and `opt_str`, serve every board and Session verb whose
/// parameters genuinely are strings — plus this file's own `query`. A sibling that
/// only this arm uses does not belong above them.
fn missing_count(key: &str) -> HostToolError {
    HostToolError::Invalid {
        message: format!(
            "missing or invalid `{key}` number — send a whole number from {MIN_RESULTS} to \
             {MAX_RESULTS}"
        ),
    }
}

/// The two env legs of the crate's proxy ladder — `HTTPS_PROXY` then `HTTP_PROXY`,
/// the order and the empty-means-absent rule copied from the `proxy` arm of
/// `archimedes-codes-harness-web`'s `WebConfig::from_web_settings` (unchanged 0.8.0 → 0.10.0).
///
/// The module header states why the third leg (`settings.web.proxy`) is absent and why
/// omitting this function entirely would be worse than omitting the third: `safe_fetch`
/// calls `no_proxy()` when `proxy` is `None`, so `None` is a DECISION and not a fallback.
fn proxy_from_env() -> Option<String> {
    ["HTTPS_PROXY", "HTTP_PROXY"].iter().find_map(|key| {
        std::env::var(key)
            .ok()
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
    })
}

// ── The vendor's response ────────────────────────────────────────────────────

/// `{ "data": WebSearchPage }`, and only the fields this verb answers with.
///
/// Unknown fields are IGNORED, which matters on a live API: the vendor's `sources[]`
/// items also carry `site`, `modified`, `excerpt` and `highlights`, and a strict
/// struct would turn a vendor addition into a desktop failure with no desktop bug.
#[derive(Deserialize)]
struct SpecStreamResponse {
    data: Option<SpecStreamPage>,
}

#[derive(Deserialize)]
struct SpecStreamPage {
    sources: Option<Vec<SpecStreamSource>>,
    price_usd: Option<f64>,
}

#[derive(Deserialize)]
struct SpecStreamSource {
    #[serde(default)]
    title: String,
    #[serde(default)]
    url: String,
    #[serde(default)]
    snippet: String,
    /// The vendor's name for it; the wire name this app already uses is
    /// `publishedDate`, and the rename happens in [`SpecStreamPage::results`].
    #[serde(default)]
    published: Option<String>,
}

impl SpecStreamPage {
    /// Map to the CRATE's `SearchResultItem`, BOUNDED to `limit`, rather than to a
    /// local twin.
    ///
    /// That type owns the `publishedDate` rename and its `skip_serializing_if`, so
    /// `details.results` is the SAME shape the engine's own `web_search` puts there —
    /// one owner, one frontend reader, and a whitespace-only `published` is omitted
    /// rather than shipped as `"   "` (the `.filter` guard `tavily.rs` / `keenable.rs`
    /// both carry, for the same reason: an empty date renders an empty chip).
    ///
    /// THE BOUND IS PART OF THE MAPPING, which is why it is a parameter and not a line
    /// at the call site: `num` and `compact` are what we ASKED for, and a vendor that
    /// ignores them answers with what it likes — `safe_fetch`'s only ceiling is a 5 MB
    /// body, and without a bound that body becomes the tool result, `details.results`,
    /// and a persisted transcript row verbatim. `vendor_error_sentence`'s own docblock
    /// refuses that on the ERROR path ("a 5 KB body must not become a 5 KB transcript
    /// row"); the success path, far likelier, had no equivalent until this line. Every
    /// crate provider bounds its own answer after parsing — `truncate_results` at
    /// `brave.rs:143`, `tavily.rs`, `duckduckgo.rs:149`, `searxng.rs`, `perplexity.rs:153`,
    /// `keenable.rs:180` — so the helper is the crate's, the limit is the same number the
    /// request asked for, and nothing about the frozen `details` shape changes (a bounded
    /// array is still the `results` key; no fifth key, no `responseId`).
    ///
    /// THE SNIPPET GOES THROUGH THE CRATE'S `clean_snippet`, and that is the choice
    /// this verb had to make rather than inherit. Four of the seven providers do
    /// (`brave.rs:70`, `tavily.rs:64`, `duckduckgo.rs`, `searxng.rs:66`); `keenable.rs`
    /// skips it and SAYS WHY — its snippets are Markdown and the helper's whitespace
    /// collapse destroys a Markdown table. This vendor's documented `compact` payload is
    /// "one best-matching snippet per source", a SERP-shaped string, and nothing in the
    /// OpenAPI or the integration research claims Markdown in it, so the SERP majority
    /// is the right precedent: a snippet carrying `<b>` tags or `&amp;` arrives CLEAN at
    /// a ReactMarkdown renderer instead of arriving as markup, which is the whole reason
    /// the helper exists. If a future probe shows Markdown here, this is the sentence to
    /// overturn and the `keenable.rs:6` deviation guard is the pattern to copy.
    fn results(&self, limit: usize) -> Vec<SearchResultItem> {
        let mut results: Vec<SearchResultItem> = self
            .sources
            .as_deref()
            .unwrap_or_default()
            .iter()
            .map(|s| SearchResultItem {
                title: s.title.clone(),
                url: s.url.clone(),
                snippet: clean_snippet(&s.snippet),
                published_date: s.published.clone().filter(|v| !v.trim().is_empty()),
            })
            .collect();
        truncate_results(&mut results, limit);
        results
    }

    /// The cost sentence, or `None` when the vendor sent no figure or sent `0`.
    ///
    /// Text and not `details`, and absent rather than zero-rendered: `0` is not
    /// information about a metered call, and quoting a number the vendor did not send
    /// is the phantom-figure mistake ADR 0082 names. `{}` on an `f64` prints the
    /// shortest form, so `$0.005` is what the vendor's `0.005` becomes — no rounding
    /// that would make a small price look like a big one, or the reverse.
    fn price_line(&self) -> Option<String> {
        self.price_usd
            .filter(|p| *p > 0.0)
            .map(|p| format!("This call cost ${p} at SpecStream's metered rate."))
    }
}

/// Parse the envelope, with the crate's provider-error sentence on a failure.
///
/// A `data` object that is MISSING or `null` is an ERROR and not an empty page. The
/// two are not the same fact and only one of them is about the web: `sources: []` is
/// what a search that ran and found nothing looks like, while an envelope with no
/// `data` at all is the vendor (or a proxy answering for it) speaking a shape this
/// struct has never seen. Folding the second into the first was the original defect —
/// `{}`, `{"data":null}` and a `{"error":{…}}` body on a `200` all answered
/// `results = 0`, and because a zero-result answer is `Ok` by the rule below the verb
/// told the model "the search ran and found nothing" about a response it had not
/// parsed. A model relays that as a fact about the web, and it is a fact this process
/// has no evidence for — on a metered call, moreover, one the person paid for.
///
/// `sources` itself stays OPTIONAL: an omitted `sources` on a present `data` is a
/// legitimate empty page, and an empty page is an answer (`board.rs`'s rule, restated
/// at the call site — an `is_error` there invites a retry that re-spends the money).
fn parse_specstream(body: &str) -> Result<SpecStreamPage, HostToolError> {
    let parsed: SpecStreamResponse = serde_json::from_str(body).map_err(|e| HostToolError::Io {
        message: format_provider_error(SPECSTREAM_PROVIDER_ID, e.to_string()),
    })?;
    let Some(data) = parsed.data else {
        return Err(HostToolError::Io {
            message: format_provider_error(
                SPECSTREAM_PROVIDER_ID,
                "the response carried no `data` object — the envelope did not match the \
                 vendor's documented shape",
            ),
        });
    };
    Ok(data)
}

/// The non-2xx sentence: the crate's `[specstream] error: HTTP {status}` shape, with
/// the vendor's body text appended when it has any.
///
/// The body is appended because the vendor's error envelope names a CODE
/// (`invalid_token`, `payment_required`) that is the difference between "re-save your
/// key" and "add a payment method", and a bare status cannot say which — the same
/// reason the crate's `format_http_error_with_body` exists, and the shape is kept
/// byte-identical so a Search failure reads the same whichever of the seven providers
/// produced it. The CLIP below is what this call site adds on top of that helper: the
/// sentence becomes a persisted transcript row, and `safe_fetch` caps a body at 5 MB,
/// so an error path that pasted a whole large body into a tool result would be a
/// second defect wearing the first one's clothes.
fn vendor_error_sentence(status: u16, body: &[u8]) -> String {
    let head = format_http_error(SPECSTREAM_PROVIDER_ID, status);
    let text = String::from_utf8_lossy(body).trim().to_string();
    if text.is_empty() {
        return head;
    }
    // Char-boundary safe, because a vendor message is UTF-8 and a byte cut can land
    // inside one character — a panic here would replace a readable vendor error with a
    // crashed host call.
    let clipped: String = text.chars().take(400).collect();
    format!("{head}: {clipped}")
}

/// The `NetError → HostToolError` map, and the reason it lives HERE.
///
/// [`super::spawn_host_call`] is generic over the error its closure yields so a verb
/// whose substance fails in a NEW way joins it through its own `From` impl instead of
/// hand-spelling a `map_err` and drifting from the sentence table. `NetError` is that
/// new way, and `Io` is its only honest arm: a refused route, an unresolved host, a
/// 5 MB overflow and a 15 s expiry are all "the transport failed", which is what `Io`
/// means here — the model retries none of them on a board-shaped assumption, and none
/// of them is the caller's argument being wrong (`Invalid`) or a row being missing
/// (`NotFound`).
///
/// In this module and not beside the `DbError` / `BoardError` impls in `storage`,
/// because `storage` names `crate::agent` ZERO times by rule — a `From` impl over a
/// `web::net` type placed there would invert the one edge that keeps the storage layer
/// below the agent.
impl From<NetError> for HostToolError {
    fn from(e: NetError) -> Self {
        HostToolError::Io {
            message: format_provider_error(SPECSTREAM_PROVIDER_ID, e),
        }
    }
}

#[cfg(test)]
mod tests {
    //! The three private pieces the verb cases in
    //! [`crate::agent::host_tools::tests::search`] cannot reach.
    //!
    //! The mirror child `host_tools/tests/search.rs` holds this verb's BEHAVIOUR cases
    //! — what a call answers, with which sentence, over which wire bytes. What lives
    //! HERE is the machinery underneath that door: [`proxy_from_env`],
    //! [`SpecStreamPage::price_line`] and [`vendor_error_sentence`] are unreachable
    //! through `run` OR through the test-only `specstream_search_at`, so a mirror child
    //! could only reach them by widening three helpers for no production reason. ADR
    //! 0113 permits this: the mirror binds the NAMING of a `tests/` directory that
    //! exists, and `exec/session.rs` carries the same inline region for the same
    //! mechanical reason — a unit with no door the mirror can open.
    //!
    //! `proxy_from_env` is the one that matters most and the one hardest to see: a
    //! missing env leg produces a `None`, `safe_fetch` then calls `no_proxy()`, and the
    //! search goes out DIRECTLY. On a corporate network that is a failure no CI machine
    //! has, and it is exactly the "green on CI, wrong on a developer's machine" class
    //! ADR 0121 names.

    use super::*;

    /// Env restore guard — a third copy of the private `RestoreEnv` in
    /// `commands/settings.rs`, `storage/db/tests/search_providers.rs` and this verb's
    /// mirror (`tests/search.rs`), because all three are private to their module
    /// and the restore must happen even when an assertion panics. Panicking mid-ladder
    /// without this would leave `HTTPS_PROXY` set for every sibling test in the binary
    /// — the exact leak the guard exists to prevent.
    struct LadderEnv(&'static str, Option<std::ffi::OsString>);
    impl Drop for LadderEnv {
        fn drop(&mut self) {
            match self.1.take() {
                // SAFETY: the `ENV_LOCK` is still held at drop time (this guard is
                // declared after the `_lock` guard and outlives it in reverse).
                Some(v) => unsafe { std::env::set_var(self.0, v) },
                None => unsafe { std::env::remove_var(self.0) },
            }
        }
    }

    /// Set `key` (or clear it, when `value` is `None`) for the rest of the test.
    /// Caller must hold `env_lock()`.
    fn ladder_env(key: &'static str, value: Option<&str>) -> LadderEnv {
        let prev = std::env::var_os(key);
        match value {
            // SAFETY: `ENV_LOCK` is held by the caller.
            Some(v) => unsafe { std::env::set_var(key, v) },
            // SAFETY: as above.
            None => unsafe { std::env::remove_var(key) },
        }
        LadderEnv(key, prev)
    }

    /// The ladder's ORDER and its empty-means-absent rule — the crate's, in the
    /// `proxy` arm of `archimedes-codes-harness-web`'s `WebConfig::from_web_settings` (unchanged
    /// 0.8.0 → the pinned 0.10.0), reproduced and pinned.
    ///
    /// `HTTPS_PROXY` wins when both are set (the crate's order), a whitespace-only
    /// value is ABSENT rather than a proxy string `safe_fetch` would reject as an
    /// invalid URL, and neither set gives `None` — which is the branch that becomes
    /// `no_proxy()` downstream, so it is asserted and not assumed.
    #[test]
    fn the_proxy_ladder_is_https_then_http_and_treats_blank_as_absent() {
        let _lock = crate::test_support::env_lock();
        // Both cleared for the whole test; each arm below re-arms what it needs.
        let _clear_https = ladder_env("HTTPS_PROXY", None);
        let _clear_http = ladder_env("HTTP_PROXY", None);
        assert_eq!(proxy_from_env(), None, "neither var set ⇒ no proxy");

        let _http = ladder_env("HTTP_PROXY", Some("http://only-http:3128"));
        assert_eq!(
            proxy_from_env().as_deref(),
            Some("http://only-http:3128"),
            "`HTTP_PROXY` alone is honoured"
        );

        let _https = ladder_env("HTTPS_PROXY", Some("  http://https-first:3129  "));
        assert_eq!(
            proxy_from_env().as_deref(),
            Some("http://https-first:3129"),
            "`HTTPS_PROXY` wins when both are set, and the value is trimmed"
        );

        let _clear_again = ladder_env("HTTPS_PROXY", None);
        let _blank = ladder_env("HTTP_PROXY", Some("   "));
        assert_eq!(
            proxy_from_env(),
            None,
            "a whitespace-only value is ABSENT — forwarding it would make `safe_fetch` \
             fail on an unparseable proxy URL instead of going without one"
        );
    }

    /// A `200` whose envelope carries NO `data` object is an ERROR, and a `data`
    /// object with no `sources` is still the zero-results ANSWER.
    ///
    /// THE MUTATION THIS EXISTS FOR: `data.unwrap_or_default()`, which makes all four
    /// unreadable envelopes below answer `results = 0` — indistinguishable from a
    /// search that ran and found nothing. On a metered, paid-for call that is the
    /// worst possible answer to be wrong about, because `is_error: false` is what tells
    /// the model to relay it as a FACT ABOUT THE WEB ("I searched, there is nothing")
    /// instead of a failure it must not repeat. The four bodies here are the shapes
    /// measured to produce that false answer: `{}`, `{"data":null}`, a vendor error
    /// envelope, and a `data` whose fields are simply absent.
    ///
    /// The other half of the assertion is the boundary that must NOT move: an omitted
    /// or empty `sources` is a legitimate empty page, and the repo's rule (`board.rs`,
    /// restated at the call site) is that a metered call that genuinely found nothing
    /// answers `Ok` — an `is_error` there invites a retry that spends the money twice.
    #[test]
    fn an_envelope_with_no_data_object_is_an_error_and_an_empty_page_is_not() {
        // (a) NO `data` ⇒ Err, naming the provider and the missing object.
        for envelope in [
            "{}",
            r#"{"data":null}"#,
            r#"{"error":{"code":"payment_required","message":"no payment method"}}"#,
            r#"{"request_id":"req_1","query":"q","took_ms":412}"#,
        ] {
            let err = match parse_specstream(envelope) {
                Ok(page) => panic!(
                    "`{envelope}` answered with {} result(s) instead of failing — that \
                     is the false \"the search found nothing\" on a paid-for call; the \
                     envelope never matched the vendor's shape",
                    page.results(20).len()
                ),
                Err(e) => e,
            };
            let sentence = err.to_string();
            assert!(
                sentence.contains("[specstream] error:"),
                "the failure keeps the crate's provider-error shape so a Search failure \
                 sounds the same whichever provider produced it; got {sentence}"
            );
            assert!(
                sentence.contains("no `data` object"),
                "and it NAMES the missing object — `malformed response` alone sends a \
                 model to the vendor's status page instead of to the shape mismatch; \
                 got {sentence}"
            );
            // The model-facing-sentence ban (`read` / `subagent`), checked HERE because
            // the mirror child's helper is private to its own file and this sentence
            // escapes this module the same way any other tool result does.
            for banned in ["read", "subagent"] {
                assert!(
                    !sentence.contains(banned),
                    "the refusal contains `{banned}`; got {sentence}"
                );
            }
        }

        // (b) A page WITH `data` and no sources is an ANSWER, not a failure.
        for envelope in [
            r#"{"data":{"sources":[]}}"#,
            r#"{"data":{}}"#,
            r#"{"data":{"price_usd":0.005,"request_id":"req_1"}}"#,
        ] {
            let page = parse_specstream(envelope)
                .unwrap_or_else(|e| panic!("`{envelope}` is an empty page: {e}"));
            assert!(
                page.results(20).is_empty(),
                "`{envelope}` maps to zero results — an omitted `sources` is NOT an \
                 error, so a metered zero-hit search stays the answer the repo's rule \
                 says it is"
            );
        }
        // And the cost figure survives the empty page, because the sentence that says
        // "nothing was found" is exactly where "and it still cost you" belongs.
        assert!(
            parse_specstream(r#"{"data":{"sources":[],"price_usd":0.005}}"#)
                .expect("an empty page parses")
                .price_line()
                .is_some(),
            "a zero-result page that reports a price still says so"
        );
    }

    /// The refusal's own wording, checked against the ban at the top of this file.
    ///
    /// A tool result reaches the model exactly as a spec does, and the mirror child's
    /// `assert_no_banned_substrings` is private to its own file, so a sentence that
    /// leaves this module gets measured HERE.
    #[test]
    fn the_count_refusal_names_the_key_and_never_calls_it_a_string() {
        let sentence = missing_count("num_results").to_string();
        assert!(
            sentence.contains("num_results"),
            "the shared helper's whole purpose is that the refusal NAMES the key; got \
             {sentence}"
        );
        assert!(
            !sentence.contains("string"),
            "and it does NOT call a NUMBER a string — `missing`'s wording is right for \
             the six board verbs, whose parameters all genuinely are strings, and wrong \
             here: a model told its `num_results` string is invalid goes and re-types a \
             parameter that was already numeric; got {sentence}"
        );
        for banned in ["read", "subagent"] {
            assert!(
                !sentence.contains(banned),
                "the refusal contains `{banned}`; got {sentence}"
            );
        }
    }

    /// A vendor that over-delivers is TRUNCATED, and a snippet that arrives as markup
    /// arrives CLEAN.
    ///
    /// The two halves of the response-side bound, both unreachable through `run`
    /// because no mock need over-deliver for the verb to answer correctly — so this
    /// asserts the mapping itself. The truncation is the crate's `truncate_results`,
    /// the same call every crate provider makes after parsing; the cleaning is the
    /// crate's `clean_snippet`, which four of the seven run their snippets through and
    /// which `keenable.rs` alone skips (Markdown) after saying so.
    #[test]
    fn an_over_delivering_page_is_cut_to_the_limit_and_its_snippets_are_cleaned() {
        let sources: Vec<serde_json::Value> = (0..30)
            .map(|i| {
                json!({
                    "url": format!("https://example.dev/{i}"),
                    "title": format!("Title {i}"),
                    "snippet": format!("  a <b>bold</b> &amp; entity'd snippet {i}  ")
                })
            })
            .collect();
        let page = parse_specstream(&json!({ "data": { "sources": sources } }).to_string())
            .expect("a page with 30 sources parses");

        // (a) The COUNT is bounded by what the request asked for, not by what arrived.
        assert_eq!(
            page.results(20).len(),
            20,
            "the advertised maximum leaves the process"
        );
        assert_eq!(
            page.results(3).len(),
            3,
            "and so is the model's own smaller ask"
        );
        // `truncate_results`' own guard is `limit > 0`, so a limit of 0 cuts NOTHING —
        // which is precisely why `MIN_RESULTS = 1` is load-bearing rather than tidy:
        // without the clamp, a `num_results: 0` would send `num: 0` AND answer with the
        // vendor's whole page. Asserted here so the two bounds are pinned together.
        assert_eq!(
            page.results(0).len(),
            30,
            "a limit of 0 is a NO-CUT in the crate's helper, so the clamp's floor of 1 \
             is what stops a `num_results: 0` from answering with the entire page"
        );
        assert_eq!(
            page.results(50).len(),
            30,
            "a limit above what arrived cuts nothing — the bound refuses to ADD sources"
        );

        // (b) The SNIPPET is cleaned: tags stripped, entities decoded, whitespace
        // collapsed. Uncleaned, this string is markup arriving at a ReactMarkdown
        // renderer, and it is the half of the response a person actually looks at.
        let snippet = &page.results(1)[0].snippet;
        assert_eq!(
            snippet, "a bold & entity'd snippet 0",
            "HTML tags stripped, `&amp;` decoded, whitespace collapsed — the crate's \
             `clean_snippet`, the same one `brave.rs` / `tavily.rs` / `searxng.rs` run \
             their snippets through; got {snippet:?}"
        );
    }

    /// The endpoint is a `const`, and this pins WHICH address that `const` holds.
    ///
    /// The module header's SSRF section argues the base URL must stay a constant
    /// because `safe_fetch` deliberately admits loopback (ADR 0057) and therefore will
    /// NOT refuse a private host for you; nothing but this line makes that argument
    /// checked rather than merely asserted. A future "make the endpoint configurable"
    /// change that points it at `127.0.0.1` or a link-local metadata address passes
    /// every other test in this file — the mock cases take the endpoint as an argument
    /// precisely so they can leave the constant alone — and reddens HERE.
    #[test]
    fn the_shipped_endpoint_is_the_vendor_host_and_nothing_else() {
        assert_eq!(
            SPECSTREAM_SEARCH_URL, "https://api.specstream.ai/v1/web-search",
            "the ONE endpoint a real Session can reach, pinned as a literal — see the \
             module header's SSRF section for why a configurable base URL would need a \
             client-side private/loopback refusal FIRST"
        );
    }

    /// `0` and a missing figure give NO cost line.
    ///
    /// ADR 0082's phantom-figure rule in a sentence: printing `$0` for a vendor that
    /// sent no number tells a user the call was free on the strength of an absent
    /// field, and the whole point of the line is that this verb's cost is real.
    #[test]
    fn a_cost_line_appears_only_when_the_vendor_sent_a_figure() {
        let page = |price: Option<f64>| SpecStreamPage {
            sources: None,
            price_usd: price,
        };
        assert_eq!(page(None).price_line(), None, "no figure ⇒ no sentence");
        assert_eq!(
            page(Some(0.0)).price_line(),
            None,
            "`0` is not information about a metered call"
        );
        assert_eq!(
            page(Some(0.005)).price_line().as_deref(),
            Some("This call cost $0.005 at SpecStream's metered rate."),
            "the shortest form of the vendor's own figure — no rounding that would \
             make $0.005 read as $0.01 or as $0"
        );
    }

    /// The non-2xx sentence names the status, keeps the vendor's code, and is CLIPPED.
    ///
    /// The clip is the assertion that discriminates: `safe_fetch` admits a body up to
    /// 5 MB, and this sentence is persisted as a transcript row.
    #[test]
    fn a_vendor_error_names_the_status_and_clips_the_body() {
        assert_eq!(
            vendor_error_sentence(402, b"{\"code\":\"payment_required\"}"),
            "[specstream] error: HTTP 402: {\"code\":\"payment_required\"}",
            "the status AND the vendor's own code — a 401 and a 402 need different fixes"
        );
        assert_eq!(
            vendor_error_sentence(429, b"   "),
            "[specstream] error: HTTP 429",
            "an empty body gives the bare status sentence, not a trailing colon"
        );

        let huge = "x".repeat(5000);
        let sentence = vendor_error_sentence(500, huge.as_bytes());
        assert!(
            sentence.chars().count() < 500,
            "a 5 KB body must not become a 5 KB transcript row; got {} chars",
            sentence.chars().count()
        );
        assert!(
            sentence.starts_with("[specstream] error: HTTP 500: "),
            "and clipping the body never clips the status; got {sentence}"
        );

        // A multi-byte body clipped at the boundary must not panic.
        let multibyte = "é".repeat(600);
        let _ = vendor_error_sentence(500, multibyte.as_bytes());
    }
}
