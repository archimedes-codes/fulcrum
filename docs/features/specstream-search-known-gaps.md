---
status: live
last-verified: 2026-11-30
verified-by: >-
  Written in one sitting at this branch's HEAD on 2026-11-29 (branch-only, so no hash is quoted as a
  durable handle: this repo squash-merges, and `AGENTS.md` records that a pre-squash hash resolves
  nowhere afterwards). Read in full in this tree: `src-tauri/src/agent/host_tools/exec/search.rs`
  (module header, `specstream_search_inner`, `proxy_from_env`, `SpecStreamResponse`/`SpecStreamPage`/
  `SpecStreamSource`, `parse_specstream`, `vendor_error_sentence`, and its inline `mod tests`),
  `src-tauri/src/agent/host_tools/exec/mod.rs` (`run`, `exec`, `with_board_deadline`,
  `HOST_CALL_TIMEOUT`), `src-tauri/src/agent/host_tools/exec/session.rs` (the "four coordinated edits"
  passage), `src-tauri/src/agent/host_tools/tests/search.rs`, `src-tauri/src/agent/host_tools/specs.rs`,
  `src-tauri/src/agent/host_tools/tests/surface.rs`, `src-tauri/src/agent/session/router.rs` (the
  `HostToolCall` arm and `push_config_update`), `src-tauri/src/agent/session/mod.rs` (`SessionManager`'s
  fields and the `with_desktop_config` hop), `src-tauri/src/agent/web.rs`, `src-tauri/src/config.rs`,
  `src-tauri/src/commands/settings.rs` (`list_tools` and its host-verb loop, `test_search_provider`,
  `get_provider_budget`), `src-tauri/src/commands/search_providers.rs`, `src-tauri/src/storage/db/
  search_providers.rs`, `src-tauri/tests/search_provider_vocabulary.rs`,
  `src/components/settings/WebSearchSection.tsx`, `src/components/settings/WebSearchSection.test.tsx`,
  `src/components/ToolCallCardHeader.tsx`, `src/lib/toolOutput.ts`, `src/lib/toolDetailsRegistry.test.ts`,
  `scripts/check-file-size.sh`, `scripts/file-size-baseline.txt`, `AGENTS.md`, ADR 0121,
  `docs/research/specstream-search-integration-and-the-desktop-owned-provider.md`,
  `docs/features/keenable-search-known-gaps.md` and `docs/features/mcp-known-gaps.md`. In the PINNED
  crate: `src-tauri/Cargo.toml` declares `fulcrum-harness = "0.10.0"` and `Cargo.lock` pins 0.10.0, and
  every crate claim below was read at `fulcrum-harness-0.10.0` (`web/config.rs`, `web/net.rs`,
  `web/tools.rs`, `web/providers/registry.rs`, `web/providers/keenable.rs`, `web/providers/brave.rs`,
  `harness/loop/gate.rs`, `harness/launch.rs`, `harness/loop.rs`, `tools/exec/registry.rs`,
  `worker/host_tools.rs`, `definition_permission.rs`, `provider_auth/budget.rs`) and RE-CHECKED at
  0.8.0 as well, because the pin moved since the plan this work was written against; the ladder and
  the `no_proxy()` arm are identical at both, and every citation of them below — and in the code
  comments — names the symbol rather than a version-pinned registry path, which a reader's machine
  may not hold. `reqwest` re-measured at the locked `0.12.28`
  (`async_impl/client.rs`, `proxy.rs`) and `hyper-util` at the locked `0.1.20`
  (`client/proxy/matcher.rs`), with `cargo tree -e features` to settle which features are actually
  enabled for which copy. Measured here, not carried: `router.rs` measures 1309 code lines under the
  guard's own classifier and the ledger records 1309; `grep -rn '\.proxy(' src-tauri` returns ZERO
  matches; `PRODUCER_KEYS` measures 40 names and `expect(PRODUCER_KEYS.length).toBe(40)` is the live
  pin; `grep -rn 'PROVIDER_KEY_URLS' src-tauri/` returns ZERO matches; `POLICIED_TOOLS` carries SEVEN
  names and `definition_verdict` has exactly one call site; `host_tool_specs()` yields NINE
  `ToolSpec {` literals. NOT executed at the sitting this block was written at: no SpecStream API key
  existed in that environment, so no authenticated call was made there and nothing written that day
  rested on a live 200. **That is no longer the state of the branch** — the live vendor check has since
  been run against a real key, and §1 is the section that carries what it settled; read §1 rather than
  this sentence for what rests on live bytes.
  AMENDED 2026-11-30, one pointer only: the closing section's note about
  `keenable-search-known-gaps.md` §2 asserted that file's stale `details.provider` measurement was
  still standing and asked whoever next edits it to fix that. The correction LANDED on this same
  branch, in the commit that rewrote §2's provider-attribution paragraph, so the pointer now records
  the ask as discharged and the note's `last-verified` moved with it — a file whose verification date
  is older than the correction it carries argues against itself. Nothing else in this file changed and
  no gap here was opened or closed by it.
  AMENDED 2026-11-30, §3 only: that section asked for a docblock amendment it had not made, and the
  amendment LANDED in the commit that re-titled §3 — the `PROVIDER_KEY_URLS` docblock now names both
  populations its key set holds and cites `DESKTOP_OWNED_SEARCH_PROVIDERS` for the desktop-owned one. §3
  is reframed accordingly: the docblock half is recorded as done and the section now carries only the
  half still open, the mechanical guard over the object's key set, plus the fact found while writing it
  up — `DESKTOP_OWNED_SEARCH_PROVIDERS` was, at that sitting, a private `const`, so that guard could not
  name the authority on "desktop-owned" from an integration test until it was widened. That was true when
  it was written; the next amendment records it as spent.
  AMENDED 2026-11-30, §3 only, second pass: the widening that clause named as the prerequisite LANDED —
  `DESKTOP_OWNED_SEARCH_PROVIDERS` is `pub` in `commands/search_providers.rs` now, beside the already `pub`
  `SPECSTREAM_PROVIDER_ID`, so an integration test can name both authorities and the blocking half of that
  clause is discharged. What §3 carries is therefore unchanged in substance and unchanged in status: the
  mechanical guard over the object's key set is still the whole of the open item, and the paragraph that
  prescribed the widening now records it as done and names the one remaining sentence — parse the object's
  keys against `SEARCH_PROVIDERS ∪ DESKTOP_OWNED_SEARCH_PROVIDERS`, both halves named by the real
  authorities. The reason that matters, which survives the widening untouched, is that a guard written
  against the `pub` id alone would re-spell the desktop-owned set inside the test and so move the drift
  instead of removing it. That paragraph also carried a bare per-branch commit hash as evidence of the
  `const`'s age; it is replaced by the fact it stood for, because this repo squash-merges — `AGENTS.md`
  records it — and a pre-squash hash resolves nowhere once the branch is deleted, which turns a durable
  claim into an unverifiable one. No gap was opened or closed by this pass either; §3 changed shape, not
  status.
  AMENDED 2026-11-30, §1 and this block's `NOT executed` sentence: **that sentence was overtaken by the
  branch it sits on.** It asserted that no SpecStream key exists in this environment and that no
  authenticated call was ever made, and §1 was written to match. The live check has since been RUN —
  `specstream_search_answers_the_live_vendor_with_a_real_key` executed against the real vendor, and its
  own in-file comments carry what the probe saw (`price_usd: 0.005`; `published` omitted for 2 of 3
  sources), which is the tree's evidence, not a claim carried from a plan. §1 now separates what that
  single authenticated call settled from the parse-shape question it cannot settle, and the sentence
  below is kept in its corrected form rather than deleted, because the fact that the file once said the
  opposite is the reason §1 needed re-reading at all. Also corrected in §1: the shipped `parse_specstream`
  no longer folds an unreadable envelope into an empty answer — it errors — so the symptom this section
  told maintainers to look for was no longer the symptom. No gap was opened or closed by this pass; §1
  changed shape, not status, and the residual it now names is narrower and still real.
---

# SpecStream Search provider — known gaps

Accepted, unfixed defects and deliberately-unbuilt scope in `specstream_search`: ADR 0121's
desktop-owned Search provider, the second tenant of `agent/host_tools/` after `mark_done` and the first
Search provider this repo ships without a crate release. They live here because the plan family that
recorded them is deleted on ship and, per `AGENTS.md`, a durable fact or accepted defect goes to
`docs/features/` while the branch is still open — not to a comment in the plan, and not to a code
docblock, which is where all five of these sat when this file was written.

**Search provider, not provider.** As in `keenable-search-known-gaps.md`: the bare word **provider** in
this repo means the model endpoint. Everything here is about a `web_search`-shaped backend.

**Two homes, and this file is the second one.** The six shipped Search providers live in the crate;
`specstream_search` lives in `src-tauri/src/agent/host_tools/exec/search.rs`. That split is ADR 0121's
decision and its `Consequences` section is the argument — read it rather than re-litigating it here.
This file covers only what the desktop owns. The metered-failover question is NOT here: it belongs to
`keenable-search-known-gaps.md` §2, and see the pointer at the end of this file for what this branch
changed about it.

## 1. The vendor's parse shape has been observed exactly once, so vendor drift is caught by nothing but the manual check

Every response shape in `exec/search.rs` was **OpenAPI/doc-sourced at the time this section was written**. `SPECSTREAM_SEARCH_URL`
is the `const` `https://api.specstream.ai/v1/web-search`; the request body is
`json!({ "q": query, "num": num_results, "compact": true })`; the response is parsed as
`SpecStreamResponse { data }` → `SpecStreamPage { sources, price_usd }` → `SpecStreamSource { title,
url, snippet, published }`, with `published` renamed to the wire name this app already uses,
`publishedDate`, inside `SpecStreamPage::results`. All of that was read from the vendor's published
OpenAPI — `WebSearchPage`, and `WebSearchSource` requiring `['url','title','snippet']` — and from
`docs/research/specstream-search-integration-and-the-desktop-owned-provider.md` §F4.

**That has since been checked against one real 200, and this section must be read as what one call
settled and what it cannot.** The live case
(`specstream_search_answers_the_live_vendor_with_a_real_key`, `#[ignore]`d because it spends ~$0.005)
has been run with a real key on this branch. Its own in-file comments record what the probe saw —
`price_usd: 0.005`, and `published` **omitted** for 2 of 3 sources — and the assertions it makes on
live bytes are the record of the shape it confirmed: `data` present, `data.sources` an array, every
`sources[].url` `http`-schemed, every `sources[].title` non-empty, `published` absent-or-non-empty and
never `""`, `resultCount` agreeing with the array, exactly the three frozen `details` keys, no
`responseId`, and the cost sentence present in the text. **So the OpenAPI reading of the top-level
envelope and of the source fields was right.** What one call cannot do is distinguish "the shape is
this" from "the shape was this, that day, for that query" — which is the whole residual of this
section, and it is narrower than the one this section used to describe.

**The two names in the brief for this are not equal, and the tree says which is right.** The research doc
names `WebSearchPage` and `WebSearchSource`; **`WebSearchCall` appears nowhere in this repo** — not in the
research doc, not in a code comment. The one operation-level fact the code carries is the docblock's
"`POST /v1/web-search` (`operationId: webSearchPost`) is preferred over the GET twin because the question
then never appears in an address". Quote the two schema names that exist.

**And the endpoint was also hit live WITHOUT a key, and the docs were wrong about it.** That is
research contradiction **C1**: the docs promise `401 missing_api_key` for an unauthenticated call, and a
live keyless probe returned **`402` with an x402 crypto-payment request**. Read together with the
authenticated probe above, the honest summary is that the endpoint has now been met twice and the
documentation has already been caught wrong once — so "the OpenAPI says so" is a weaker warrant here
than it would be anywhere else, and that is why the residual below is worth a section rather than a
sentence.

**What the offline tests do cover.** `host_tools/tests/search.rs` runs the real verb against a `wiremock`
server over a hand-built `two_source_body()` fixture, and covers: credential precedence
(`specstream_search_prefers_the_environment_key_over_the_stored_row`,
`specstream_search_builds_the_header_from_the_stored_row_when_env_is_clear`), the missing-key refusal
sentence naming both places a key can live, the clamp
(`specstream_search_clamps_num_results_to_the_advertised_range`) and the default, the bearer header and
the three frozen `details` keys
(`specstream_search_sends_a_bearer_key_and_answers_the_three_frozen_detail_keys`), zero-results-as-`Ok`,
the non-2xx sentence, and the cost line in the text. `exec/search.rs`'s own inline `mod tests` covers
`proxy_from_env`'s ladder order, `SpecStreamPage::price_line` and `vendor_error_sentence`'s clip.

**The symptom this section used to describe is GONE, and a maintainer sent looking for it would be
looking for the wrong thing.** It used to say that an unreadable envelope fell through an `unwrap_or`
default and answered **"no results from SpecStream"** — a success on bytes that carried sources. That
was the shipped behaviour then and it was wrong. `parse_specstream` now returns `Err` on a `data` that
is **missing** (`{}`, a vendor error envelope on a `200`, a body with only request metadata), **`null`**,
or **wrongly typed** (`{"data":[]}`, `{"data":"oops"}`, `{"data":7}`, `{"data":{"sources":{…}}}`), and
the refusal keeps the crate's `[specstream] error:` provider-error shape while NAMING the missing
`data` object and the envelope. Two pins hold that: the inline
`an_envelope_with_no_data_object_is_an_error_and_an_empty_page_is_not` (four unreadable envelopes, plus
the boundary that must NOT move — `sources` omitted on a present `data` is still the legitimate
zero-results ANSWER) and the seam-level
`specstream_search_refuses_a_200_whose_envelope_carries_no_data`, which drives the shipped wrapper and
asserts the failure is not the zero-results sentence and not the config refusal.

**What no test here can catch, restated for the shipped parser — and it is now about DRIFT, not about
the initial reading.** Every `SpecStreamSource` field is `#[serde(default)]` and unknown fields are
IGNORED on purpose (the vendor's `sources[]` items also carry `site`, `modified`, `excerpt` and
`highlights`, and a strict struct would turn a vendor addition into a desktop failure with no desktop
bug). Silence-on-unknown is what leaves two drift paths open, both measured against the shipped
struct, not argued:

- **A renamed field INSIDE `sources[]`** (`link` for `url`, `heading` for `title`) still parses `Ok` and
  answers N results with **empty** titles and URLs — the transcript row renders N empty anchors, and
  the `resultCount` badge agrees with them, so nothing looks wrong. The live probe's per-source
  assertions are what rule this out *for the shape it saw*; they rule nothing out for the next one.
- **`sources` itself renamed or absent on a present `data`** still answers the **zero-results** sentence
  on a paid call — the one surviving route to the symptom above. `data` is guarded; `sources` is
  deliberately not, because an omitted `sources` genuinely means "an empty page" and the repo's rule
  (`board.rs`, restated at the call site) is that a metered call that found nothing answers `Ok` rather
  than inviting a retry that spends the money twice.

A vendor that reorganises its envelope therefore lands on one of two outcomes, and only one of them is
loud: a `data` that stops matching is an error the model is told about, while a `sources` that stops
matching is a confident "the search ran and found nothing". Every one of those cases passes CI, because
CI's fixture and the struct come from the same reading.

**The manual check someone with a key must run.** Export `SPECSTREAM_API_KEY`, then
`cargo test --lib -- --ignored --nocapture agent::host_tools::tests::search::specstream_search_answers_the_live_vendor_with_a_real_key`
(it spends ~$0.005; do not loop it). With no key anywhere it asserts the config refusal instead of
failing, so a CI box without one stays green and a green there proves the door and not the vendor.
That case carries the transcript assertions; the thing it cannot replace is a **second** run at a
different time on a different question, which is the only instrument here that can tell drift from
shape. Read the printed `resultCount` / `first title` / `first url` / `cost line` / `publishedDate`
lines rather than the exit code alone — **a row whose results carry empty titles is §1 firing now**,
where an empty result set used to be the tell.

## 2. `settings.web.proxy` is not honoured by `specstream_search`, and `proxy: None` is an active `no_proxy()`

`proxy_from_env` implements the **first two legs** of the crate's proxy ladder — `HTTPS_PROXY`, then
`HTTP_PROXY`, each `.trim()`-filtered so blank means absent — and not the third. The crate's ladder is
three legs (`WebConfig::from_web_settings`): `non_empty_env("HTTPS_PROXY")` → `non_empty_env("HTTP_PROXY")`
→ `web.and_then(|w| non_empty_str(&w.proxy))`. Re-read at the pinned 0.10.0 and at 0.8.0; both carry
all three legs, so the fact holds across the version drift and the code comment names this symbol
rather than a version-pinned path.
The third leg — the field the Settings ▸ Web search row writes — is not read anywhere below `exec::run`.

**Why it cannot be read today.** The host-tool entry point is `exec::run(db, origin, is_subagent, tool,
params)`: it carries a `Db` and a frame identity and **no `config_dir`**, and nothing downstream of it can
call `load_settings`. The value exists one struct away — `SessionManager` holds a private `config_dir:
PathBuf`, and `router.rs`'s `HostToolCall` arm already clones `self.driver.db` out before `tokio::spawn`
for exactly this reason — so this is not a missing fact, it is a signature change: `run` gains a
parameter, and its **only** caller is `SessionManager::route_event` in `router.rs`, which the size
ratchet holds at **1309 code lines with zero headroom** (`scripts/file-size-baseline.txt` records 1309;
`grep -vcE '^[[:space:]]*(//|\*|/\*|$)'` on the file measures 1309). Any edit there is a
`scripts/check-file-size.sh --update` diff a reviewer sees, which is the mechanism working as designed
and not an excuse.

**No process-global config-dir singleton was introduced as a workaround**, and none should be. The
alternative was rejected in the module header for the right reason: it is invisible state that a test
cannot reset — the same "green on CI, wrong on a developer's machine" class ADR 0121 refuses to buy with
a `ToolCtx` field.

**The load-bearing detail, verified in the vendored crate, and it makes this worse than "one field
ignored".** `safe_fetch` does not treat `proxy: None` as "fall back to the environment":

```rust
if let Some(ref proxy_str) = opts.proxy {
    builder = builder.proxy(reqwest::Proxy::all(proxy_str)?);
    …
} else {
    builder = builder.no_proxy();
}
```

That `else` arm is at the same place in 0.8.0 and 0.10.0. And `reqwest` 0.12.28's
`ClientBuilder::no_proxy()` does two things: `self.config.proxies.clear()` **and**
`self.config.auto_sys_proxy = false`. `ClientBuilder::build()` pushes `ProxyMatcher::system()` only
`if config.auto_sys_proxy`, and that matcher is the one that reads `ALL_PROXY`/`all_proxy`,
`HTTP_PROXY`/`http_proxy`, `HTTPS_PROXY`/`https_proxy` and `NO_PROXY`/`no_proxy` (plus the macOS/Windows
system proxy configuration, when `hyper-util`'s `client-proxy-system` feature is on — measured with
`cargo tree -e features`: it is enabled for the `reqwest` 0.13.5 copy that `tauri-plugin-updater` pulls,
not for the 0.12.28 copy this verb links against, so on this target the loss is the env names). **So
passing `None` is a decision to disable reqwest's own detection, not a request to use it.**

Because the verb re-implements the two uppercase env legs itself, the practical residue of that
`no_proxy()` is narrower than "no proxy at all" and needs stating exactly: the names this verb cannot
see are **`ALL_PROXY`/`all_proxy`, the lowercase `http_proxy`/`https_proxy` spellings, and `NO_PROXY`** —
all of which reqwest would have honoured on its own. `NO_PROXY` is the one to note, because it is lost on **both** legs: reqwest's
`Proxy::new` — the constructor behind the `reqwest::Proxy::all` this verb's proxy string goes through —
sets `no_proxy: None`, so an explicit proxy matches every destination and only the auto-detected
`ProxyMatcher::system()` ever consults `NO_PROXY`. A user who sets `NO_PROXY` to keep their proxy off
certain hosts has no way to say that to this verb whichever way its ladder resolves.

**The user-visible consequence.** A person who sets a proxy in Settings ▸ Web search and exports no
`HTTPS_PROXY`/`HTTP_PROXY` is **not** proxied for `specstream_search`. And the same person's `web_search`
**is** — the crate's providers each take `opts.proxy.clone().or_else(|| config.proxy.clone())` from a
`WebConfig` built by the three-leg ladder. One Settings field, two Search doors, one of which ignores
it. The row's own description ("empty = HTTPS_PROXY / HTTP_PROXY env") is honest about the env and silent
about the verb.

**This is inherited, not widened — measured.** `grep -rn '\.proxy(' src-tauri` returns **0 matches** at
this HEAD. Not one desktop HTTP path configures a reqwest proxy: the other callers build
`reqwest::Client::new()` (`provider_auth/refresh.rs`, `commands/settings.rs`, `session/mod.rs`) or go
through `safe_fetch` with an env-derived `FetchOpts.proxy`. `specstream_search` is the first desktop call
to attempt the ladder at all, and it attempts two of three legs.

**The fix, and its price.** Thread a `config_dir` (or better, a resolved `Proxy`) into `exec::run` and
out to the verb's `FetchOpts`. That costs one parameter, one `router.rs` edit, and a ledger `--update` in
the diff. Do not "fix" it by dropping the `proxy` field so reqwest auto-detection returns: that would
make the verb agree with `ALL_PROXY` and `NO_PROXY` while still ignoring `settings.web.proxy`, and it
would trade a missing leg for a silent one.

## 3. `PROVIDER_KEY_URLS`'s key set is the one provider vocabulary with no rule on it

`src/components/settings/WebSearchSection.tsx` has a module-level `const PROVIDER_KEY_URLS` carrying six
keys — `brave`, `tavily`, `perplexity`, `searxng`, `keenable`, `specstream` — and it holds **two
populations**: a hand-copy of the crate's provider ids **plus** the desktop-owned ids. Its opening sentence
used to name only the first — *"Keys are the provider ids the crate knows (`SEARCH_PROVIDERS`); a key here
with no crate provider is dead code."* — while the inline comment on the `specstream` entry in the object
below it explained at length that `specstream` is not a crate `SEARCH_PROVIDERS` id and cannot be one.
**Amended 2026-11-30:** that sentence now names both populations and points at the set the second one
lives in, `commands/search_providers.rs`'s `DESKTOP_OWNED_SEARCH_PROVIDERS`. The docblock half of this item
is closed. What a docblock cannot close is the half that follows, and it is still open.

Adding `specstream` to either crate-shaped list is not available: the crate's `SEARCH_PROVIDERS: [&str; 6]`
and `AVAILABILITY_ORDER` (identical lists at 0.10.0) are Rust constants, and
`src-tauri/tests/search_provider_vocabulary.rs` `include_str!`s this file, parses the `closedSelectValue(…)`
option array (`closed_select_options`) and the `<SelectItem>` menu (`select_item_values`), and compares both
to those constants in both directions — so putting `specstream` in either reddens a **Rust** test. That is
ADR 0121's accepted cost, and the inline comment on the `specstream` key says so in as many words.

**The open defect is the guard scope, and the docblock itself states it.** It says so twice: "that pin
reads the two provider LISTS and not this object", and again in its closing line, where the `as const`
key-exactness is called "the only gate this table can have". The tree agrees:
`grep -rn 'PROVIDER_KEY_URLS' src-tauri/` returns **0 matches** — re-measured at this HEAD. Nothing on the
Rust side parses this object. What the TypeScript side pins is narrower than drift in the vocabulary:
`WebSearchSection.test.tsx`'s "every keyed row links to the page where its key is minted" reads the rendered
links off the DOM against six hard-coded URLs (literals on purpose — the comment there says reading the
constant back "would make this a tautology") and asserts exactly six `Get key` links, so a **wrong URL**, a
**swapped pair**, or a **missing/extra link** is caught. What nothing catches is a new id appearing in
`PROVIDER_KEY_URLS` that is neither a crate provider nor a desktop-owned one. That is now the whole of this
gap: the object's key set is the one provider vocabulary in this repo with no rule on it.

**The guard that would close it, and what its desktop half is allowed to name.** The test that makes drift
loud asserts **every key of `PROVIDER_KEY_URLS` is either in `SEARCH_PROVIDERS` or a known desktop-owned
id** — the same "parse, don't grep" shape the vocabulary pin already uses, pointed at the object instead of
the two lists, and it belongs in `search_provider_vocabulary.rs`, which already holds the `include_str!`,
the `strip_block_comments` step and both parsers. The decision is what the desktop half of that rule is
allowed to name, and the widening has settled it: `SPECSTREAM_PROVIDER_ID` is `pub`
(`fulcrum_lib::commands::search_providers::SPECSTREAM_PROVIDER_ID`, one const, consolidated so the verb
and the Settings layer cannot drift to two spellings) and `DESKTOP_OWNED_SEARCH_PROVIDERS` — the list that
is actually the authority on "desktop-owned" — is `pub` in that module now, so an integration test can name
it; the widening landed ahead of the guard, and the guard is still the open half. A guard written against
the `pub` id alone would re-spell the desktop-owned set inside the test and so move the drift rather than
remove it: `commands/search_providers.rs`'s own docblock advertises that a second desktop-owned provider is
"one row plus one entry in `DESKTOP_OWNED_SEARCH_PROVIDERS`" (and `exec/search.rs` repeats it), so that
provider would land in the list and stay invisible to a pin written against the `pub` id. The widening is
done — that `const` is `pub` now — so the remaining shape is the one sentence: parse the object's keys
against `SEARCH_PROVIDERS ∪ DESKTOP_OWNED_SEARCH_PROVIDERS`, both halves named by the real authorities
rather than re-spelled in the test. **The docblock amendment and the widening are done; that test is not.**

## 4. No spend/credits readout; `price_usd` reaches the model but not the UI

There is no cost surface for this verb anywhere.

**Why the existing budget read cannot carry it.** `commands/settings.rs`'s `get_provider_budget` is the
crate's LiteLLM-ledger machinery (`provider_auth/budget.rs`: `GET /key/info`, `GET /v2/user/info`,
`GET /team/info?team_id=`), and its rows are keyed by the **model** provider id — `SettingsPage.tsx`
builds `budgets` as a `Record<string, ProviderBudgetRowDto[]>` "by PROVIDER id (issue #132)". A Search
provider id is a different vocabulary (the same distinction §"Search provider, not provider" insists on),
so a `specstream` row has nothing to attach to even if the numbers existed. And Keenable's `usage` object
— the analogous per-call figure on the metered crate provider — is discarded at parse: the crate's
`KeenableResponse` struct carries a `results` field and nothing else, so `usage` never reaches a
`WebConfig`, a `details`, or a UI. That is `keenable-search-known-gaps.md` §7, unchanged.

**What this verb does ship: the cost, in the text.** Verified in `exec/search.rs` — `price_usd` IS
surfaced, in the model-facing text and nowhere else. `SpecStreamPage::price_line()` maps
`price_usd.filter(|p| *p > 0.0)` to `"This call cost ${p} at SpecStream's metered rate."`, and that line
is appended in **both** result arms — after the joined `[title](url)` entries, and after the
zero-results sentence. `specstream_search_reports_what_the_call_cost_in_the_text` pins it, and
`a_cost_line_appears_only_when_the_vendor_sent_a_figure` pins the `0`-and-absent rule (ADR 0082's
phantom-figure rule: never print `$0` on the strength of an absent field). So the model can report what
one call cost. Nobody else can.

**Why `details` deliberately carries only `{provider, resultCount, results}`** — `to_details("results",
…)` plus two `insert`s into the same object — **and no cost key.** A fourth producer key is not a
one-line change in this repo; it is a coordinated edit in `src/lib/toolDetailsRegistry.test.ts`, whose
`PRODUCER_KEYS` is a frozen copy of the producer union guarded four ways. Measured at this HEAD the pin
reads `expect(PRODUCER_KEYS.length).toBe(40)` and the array measures exactly 40 names.

`exec/session.rs`'s comment bills this as "four coordinated edits (the frozen producer tuple, its length
pin, the fixture group, and the annotated reason in the unread-key table)". **That undercounts, but not
in the way it sounds** — the length pin is already one of its four. What it collapses is "the frozen
producer tuple", which is **two** literal sites spelling all forty names in order: the `as const`
`PRODUCER_KEYS` array and the `FrozenProducerTuple` type alias, joined by `FROZEN_TUPLE_PIN:
AssertEqual<…> = true` so a mismatch fails the **build**, not the test run. The same guard also asserts
`[...PRODUCER_KEYS].sort()` equals itself, so a key must be inserted in alphabetical position in **both**
copies. Honest count for one new `details` key: **five literal edits** (array, tuple alias, length pin,
Part-3 fixture group, `UNREAD_BY_NAME_REASONS` entry — that last one exhaustive at compile time via
`Record<UnreadProducerKey, string>`) **plus an ordering constraint**, where the comment says four. The
verb's module header repeats the four; both are the same undercount and both should be corrected when
someone next touches either.

**Deliberate, and cheap to revisit.** The cost rides the text because a figure the model is told about
needs no renderer, and adding a producer key to buy the same sentence a second time would be a wire
change with a build-seal on it for zero new information. What is genuinely missing is a **balance**
readout, and the research doc lists it as one of the three things this integration would want (its
recommendation names "a spend/balance readout" outright, and records that `X-Balance-Cents` and
`GET /v1/capacity/balance` exist on the vendor's side). Building it needs a place to put a number that is
not a Search-provider id and not a model-provider id — which is the same unowned slot §5 of the Keenable
file describes for a credential store: a real seam, its own design pass, not a key in `details`.

## 5. A user Abort does not interrupt the verb, and `permission:` cannot scope it (`narrow` can now narrow TO it, not into it)

**Abort.** `exec::run` has no `ctx.cancel` in this process — the Worker holds the turn token, the
Supervisor does not — so the `CancellationToken` the verb hands `safe_fetch` is a fresh, never-cancelled
`CancellationToken::new()`, the same shape `commands/settings.rs`'s `test_search_provider` uses. The only
bound on the call is `with_board_deadline`'s `HOST_CALL_TIMEOUT` = **30 s**, and `safe_fetch`'s own
`OVERALL_TIMEOUT` is **15 s** inside it (`CONNECT_TIMEOUT` 10 s, `MAX_BODY_BYTES` 5 MB). That budget is
tight by construction: **one** fetch fits, and a future version that retried or fetched twice in sequence
would not — the module header says the bound must then be widened deliberately rather than by accident.

**Read the Worker half before writing this up as a hung turn.** The crate's `worker/host_tools.rs`
`call_host_tool` **does** race the turn token, and on cancellation it returns
`cancelled_tool_result()` — the model sees `"cancelled"` promptly, and `HostToolCleanup` removes the
pending entry. So the user does not watch a stalled turn. What actually happens is: the model is told the
call was cancelled, the metered request keeps running to its 30 s bound and its money is spent, and the
Supervisor's eventual answer arrives at a pending map whose entry is gone — which that module's own
rule-1 comment says is "correctly ignored". The honest statement of the gap is therefore: **an Abort
settles the model's view of the call and does nothing to the call itself.** Threading a real token means
a parameter on `exec::run` and the same `router.rs` edit §2 already costs.

**`permission:` cannot scope it either, and the failure is silent in a specific way.** A definition's
`permission:` row naming a host verb is parsed, retained as `ToolKey::Unrecognized`, and announced as
`FrontmatterNote::UnrecognizedToolKey` — never dropped, never enforced. Two independent reasons, both
verified at 0.10.0:

- the gate never consults it. `definition_verdict` is private and has **exactly one call site**, inside
  `policy_verdict`, whose first line is `let dir = policed_direction(&tc.name)?;` over `POLICIED_TOOLS` —
  **seven** names (`bash`, `read`, `find`, `grep`, `ls`, `write`, `edit`). A host verb is not among them,
  so `policy_verdict` returns `None` and `definition_verdict` is unreachable for it.
- the pre-wire deny filter cannot see it either. `harness/launch.rs`'s filter maps each `ToolKey` through
  `tool_key_name`, and `ToolKey::Unrecognized(_) => None`. So `specstream_search: deny` frontmatter acts
  on neither leg. It is a **silent no-op** with an announcement attached, exactly as ADR 0121's
  `Consequences` records.

**`narrow` can narrow TO the verb, and can no longer be cited as a hole** (was: *"cannot filter host
verbs at all"*; reversed 2026-12-01 by
[ADR 0126](../decisions/0126-the-resolver-is-fed-the-composed-tool-surface-a-definition-can-narrow-to-a-host-tool.md)).
`fulcrum-harness` 0.11.0 (fulcrum PR #44, tag `v0.11.0`) widened `narrow`'s membership
test from `tool_specs()` alone to `tool_specs()` ⊎ `host_tool_names` — the **composed** set — so a
definition's `tools: [specstream_search]` now yields exactly that verb for the child instead of emptying
and widening to the parent's whole set under ADR 0067's emptied-means-absent rule, which itself is
**unchanged** (a name found in NEITHER table still widens: the typo defence stands). What `narrow`
still does **not** do is scope the verb's **execution** — it selects which tools a child is given, never
what a call may cost or how long it may run, so the Abort gap above is untouched by it. The crate's own
`launch.rs` block that used to record the old limitation as an accepted decision with three reasons now
describes shipped behaviour; ADR 0126 carries the reversal, the fourth `tool_specs()` read site it
closed, and the probe figure that measured it.

**What DOES work: `enabled_tools`.** `list_tools()` composes `tool_specs()` with
`host_tool_specs()`, so the verb reaches the Settings checkbox list, and the crate's advertised-set
function filters the **composed** set by `enabled_tools` — unchecking it genuinely un-advertises the verb
rather than advertising-and-refusing it. The control that notices a new verb arriving there is the loop
in `commands/settings.rs`'s `list_tools_lists_the_engine_tools_and_the_host_tools_together`, whose own
comment reads *"Every new host verb goes here"*, and `specstream_search` is in it — the ninth. ADR 0121
names `enabled_tools` as the working control for a Host verb for exactly the reasons above; the
`permission:` limitation in this section is **pre-existing for every host verb**, is recorded in
`docs/decisions/0121-a-search-provider-is-host-tool-territory-and-the-search-providers-seam-is-rejected.md`,
and is neither opened nor closed by this branch.

## What is NOT a gap

Recorded so a future reader does not file these as findings.

- **The transcript names the answering engine.** `searchProviderOf` (`src/lib/toolOutput.ts`) reads
  `details.provider` and `ToolCallCardHeader` renders it verbatim, with no display-name map and no
  invented value. This verb emits `provider: "specstream"`, so the row says `specstream`. (The
  sibling `keenable-search-known-gaps.md` §2 used to assert *"nothing in `src/` reads that field
  (measured: no `details.provider` reader)"* — a measurement that predated `searchProviderOf`. **That
  correction has LANDED, in this same branch**, in the commit that rewrote §2's provider-attribution
  paragraph: the file now names `searchProviderOf` and the badge and keeps the gap open on the
  `was_auto_resolved` half instead. This pointer no longer asks anyone to fix that file — the ask is
  discharged, and §2's `last-verified` carries the dated stamp that says so.)
- **No `get_search_content` continuity is not a defect here.** `web/cache.rs`'s `global_cache()` is a
  `static OnceLock` in the Worker and this process cannot write it, so a minted `responseId` would be a
  handle that can never resolve. Emitting none is the honest answer, and it is ADR 0121's accepted cost.
- **The `const` endpoint is the SSRF stance, not a limitation.** `net.rs` deliberately allows loopback
  (`127.0.0.0/8`, `::1` — ADR 0057), so nothing here re-guards it, and nothing needs to: the URL is a
  constant this file builds and never a value the model or a Settings field supplies. The moment the base
  URL becomes configurable, a private or loopback host must be refused client-side first, because
  `safe_fetch` will not do it for you. (Note the crate's own `test_safe_fetch_proxy_blocks_private_ip`:
  `safe_fetch` verifies a **proxy** address against the same blocklist, so the guard is real — it just
  does not apply to a host the code chose.)
- **Zero results is `Ok`, on purpose, and it costs real money.** A metered call that legitimately found
  nothing must not be re-spent chasing a failure that never happened — the `board.rs` rule, applied where
  it has a price.
- **`specstream_search` is housed in `toolOutput.ts` — the only host verb that is.** It appears in
  `VERBS` (`Searched`/`Searching`), `TOOL_ICONS` (`GlobeIcon`, the `web_search` glyph) and
  `summarizeToolCall` (`str("query")`), so its row reads `GlobeIcon · Searched · <query> · specstream`.
  That is a deliberate exception, not the house treatment: the other eight host verbs appear in none of
  the three, and none of them carries a provider badge. This one does, and unhoused it read
  `WrenchIcon · specstream_search · {"query":"…","num_results":3} · specstream` — the raw argument blob
  in the summary slot and the engine name twice.
- **The key never crosses IPC.** `SearchProviderKeyDto` carries `configured` and `hasEnvOverride` and no
  key field, so the Settings row is write-only by construction. A posture, deliberately chosen, not a gap.

## Where the metered-failover question lives

It is **`docs/features/keenable-search-known-gaps.md` §2**, and this branch does not change its substance:
`AVAILABILITY_ORDER` is a crate constant, `specstream_search` is not in it, cannot be the
`defaultProvider`, cannot be failed into, and cannot fail over to anything. The fix §2 asks for is a
per-provider "this one is paid" attribute on the crate's `SearchProvider` trait, and ADR 0121's
`Consequences` states explicitly that moving a NEW provider's code does not make that gap fixable here.

What this branch does change is worth one sentence, because it is easy to overclaim. The transcript now
names **which engine answered** — so a failover into a metered provider is finally **visible**. It is
still not **attributable as a failover**: the badge says `keenable`, and nothing says *"because brave
returned 429"*. The `was_auto_resolved` flag that distinguishes those two states is consumed inside the
crate and never reaches `details` (Keenable §2 records that both halves of that gate are pinned
crate-side). Visible is not the same as explainable, and the gap §2 describes is the second thing, not
the first.
