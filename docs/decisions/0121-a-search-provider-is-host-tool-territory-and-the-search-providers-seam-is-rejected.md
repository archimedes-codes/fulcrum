---
status: accepted
date: 2026-11-26
superseded-by:
---

# A Search provider is Host-tool territory; the `ToolCtx.search_providers` seam is rejected, and `all_providers()` stays the only failover ladder

> ⚠ **This number is shared with another ADR.** A second ADR carries the same number, and
> a bare "ADR 0121" citation cannot tell them apart — **cite the slug, not the number**.
> The files were NOT renumbered: 90 bare citations point at 0121 across the repo, and
> moving one would leave every one of them resolving to the WRONG decision, which is a
> silent mis-direction and worse than an ambiguous one.
>
> The other one is periodic update checks and GitHub release notes (`0121-periodic-update-checks-and-github-release-notes.md`).

Adding Search provider #6 (Keenable) cost **two repos, two commits, ten crate files, one irreversible
`cargo publish`, and a pin bump** (`140a342a` + crate `477d3d4`, which had to be a MINOR because
`WebSettings` is a plain `pub struct` whose new field breaks every full struct literal). A desktop **Host
tool** shipping the same class of capability cost **one commit, one repo, zero crate files** (`d4b4995b`,
`mark_done`). `docs/research/keenable-as-a-search-provider.md` §F4 had recommended the opposite route —
add `ToolCtx.search_providers` + `AgentLoop::set_search_providers` so future providers become desktop-only —
and its stated blocker was a measurement: *"Measured: zero hits for `host_tools|HostToolCall` anywhere in
`fulcrum/src`."* That measurement is false at crate `fulcrum-harness` 0.8.0. ADR 0102 shipped (`adec7dbe`),
then `mark_done` (`d4b4995b`), and the mechanism the seam was invented to replace now exists.

**We decided: a Search provider is a Host tool.** Its substance acts on host-owned state — the user's API
key and proxy setting — and on nothing the engine confines, so ADR 0102's own discriminator puts it on the
Client side: *"A tool whose substance the engine already confines stays an **Engine tool**"*, and
`web/mod.rs:3-5` states the corollary outright — *"Egress is NOT policy-gated (ADR 0056): outbound web
requests are network calls, not file system operations."* The frozen-`ToolCtx` invariant that keeps `bash`
engine-side has **nothing to protect** on a URL fetch. The desktop can also do this without the crate's
cooperation because `src-tauri/src/agent/web.rs:76` already re-exports the crate's network layer
(`pub use fulcrum_harness::web::{cache, config, net, providers, tools}`), so a Supervisor-side provider
inherits `net::safe_fetch`'s SSRF guard, its DNS-rebind-safe `resolve_to_addrs` pinning
(`web/net.rs:195-259`), and `strip_cross_origin_headers`' `x-api-key` removal (`net.rs:123`) — the crate no
longer exclusively holds the network hygiene, only the dispatch site, and `StartEnv.host_tools` reaches past
it. **We explicitly reject the `ToolCtx.search_providers` seam**: `ToolCtx` (`tools/types.rs:144-229`) has no
`#[non_exhaustive]`, so its new field breaks **13 full struct literals** (10 crate + 3 desktop) and is a
MINOR bump by the crate's own ruling — one irreversible release spent buying a transport that already ships.
The ~44-site / 23-file registration checklist that a crate-resident provider owes (`docs/research/`
§F3, incl. `clear_web_env` at `web/config.rs:147-157` which has **no pin anywhere** and fails "green on CI,
wrong on a developer's machine") is the cost this decision avoids paying per provider.

**Accepted costs, stated so nobody rediscovers them as a bug.** A Host tool cannot BE `web_search` —
`host_entries` (`tools/exec/registry.rs:513-520`) drops any spec whose name `tool_specs()` already carries
and logs it via `refused_host_tool_names`, so a host provider is an **additional** verb with a new name. It
cannot supply `get_search_content` continuity, because `global_cache()` (`web/cache.rs:158-161`) is a
`static OnceLock` in the **Worker** and the Supervisor cannot write it, so it emits no `responseId` the
engine's `get_search_content` resolves and the `[N chars truncated — get_search_content with response_id …]`
handoff is unreachable for it. And it cannot be the `defaultProvider` or enter failover, because
`AVAILABILITY_ORDER` / `SEARCH_PROVIDERS` are crate constants and `WebConfig::from_web_settings`
(`web/config.rs:88-93`) filters any unlisted `defaultProvider` down to `"auto"`. **If** those three are ever
required, the cheapest crate change is **not** the rejected seam — it is widening `all_providers()` to read a
declarative row from the `StartEnv.web` that is already on the wire, the ADR 0014 model-provider pattern: no
new `ToolCtx` field, no literal breakage, no `AgentLoop` API change.

**Considered options.** (1) *The injection seam* — rejected above; strictly dominated on both cost and
outcome. (2) *Extract `web/providers/` out of the crate* — rejected: it is a **breaking public-API removal**
that decouples nothing that was coupled (the subtree is a strict leaf and nothing outside `web/` names
`web::providers`, re-verified at 0.8.0), strips free `web_search` from the `fulcrum serve` daemon, and still
blocks the next provider on a publish — friction relocated, not removed. (3) *Keep providers in the crate and
reduce the site count* — viable and honest, but it leaves every future provider gated on a hand-run
`cargo publish`, which `fulcrum/AGENTS.md` notes is irreversible (*"that name is burned permanently"*), and
the arithmetic above shows the release buys nothing the Host-tool path does not already provide.

**Consequences.** Search providers now live in **two homes** — the six shipped ones in the crate, the next
ones in `src-tauri/src/agent/host_tools/` — which is surprising without this document and is the reason it
exists. `CONTEXT.md`'s **Host tool** entry's claim that the board verb is *"the first and so far only
tenant"* is **already amended** — the obligation this `Consequences` ordered has been discharged on the
branch that shipped the verb, and the entry now names this ADR's **Search provider** as the second
tenant, records that nine verbs ship, and states the compose-time name-collision rule that forced
`specstream_search` over `web_search`: a rule this ADR predicted as an accepted cost and `CONTEXT.md`
now carries as a naming law. `docs/decisions/0123-…` stamped the same event on the day it moved the
host-verb census; this ADR carried no stamp at all on 2026-11-30, which is the inconsistency the
discharge closed. Two pre-existing
limitations become load-bearing rather than academic: a definition's `permission:` block naming a Host tool
is parsed, retained as `ToolKey::Unrecognized`, announced, and **never enforced** (`definition_verdict` is
reachable only from inside `policy_verdict`, which already returned `None` for a non-`POLICIED_TOOLS` name),
so `specstream_search: deny` frontmatter is a **silent no-op** — `ToolKey` was deliberately NOT
widened when `narrow` became host-aware (card **#45** is still open, and
[ADR 0136](0136-a-permission-deny-on-a-key-with-an-advertised-twin-drops-the-tool-as-a-capability-control.md)
confirms `ToolKey::Unrecognized` is still the only disclosure-only case), so the consent control is
absent for a Host verb and that absence is unchanged in status.

`narrow`, by contrast, DOES reach Host verbs — the pre-2026-12 sentence that "`narrow` cannot filter
Host verbs at all" is **reversed**, not merely qualified.
[ADR 0126](0126-the-resolver-is-fed-the-composed-tool-surface-a-definition-can-narrow-to-a-host-tool.md)
(`fulcrum-harness` 0.11.0, fulcrum PR #44, tag `v0.11.0`; consumed desktop-side in #232) widened
`narrow`'s membership test from a definition's `tools:` against the 19 engine specs (`harness/launch.rs`
read it there, 280-291 at that time) to `tool_specs()` ⊎ `host_tool_names` — the **COMPOSED** set ADR
0102's 2026-11-25 Amendment asked for by name — so `specstream_search` or any other Host verb named in a
definition's `tools:` now survives the narrowing instead of emptying out and widening to the parent's
set. ADR 0126 is the durable record of that change, including the fourth `tool_specs()` read site it
closed and the probe figures that measured it. **And ADR 0126's position was itself amended the next
day**: [ADR 0127](0127-enabled-tools-gates-narrow-a-definition-can-only-choose-from-what-the-user-enabled.md)
(`fulcrum-harness` 0.12.0, fulcrum PR #46, tag `v0.12.0`; consumed here in #238 and #239) added a THIRD
step — guard → membership → **gate** — that INTERSECTS the `Override` and `File` rungs' membership
survivors with the parent Session's `enabled_tools` through the same `is_tool_enabled` predicate, and
**REFUSES the dispatch** when the gate empties a rung; the explicit `subagent({tools: […]})` param is
never gated, so the checkbox gates what a file or an override can hand a child and not what the parent
model hands one at call time. ADR 0127 supersedes the "REPLACE, not intersect" and "unchecking a Host
verb does not stop a definition handing it to a named child" sentences ADR 0126 had recorded, so the
current position is that **Settings outranks a definition file on the `tools:` axis too**.

The control that reaches Settings for a **Session** is `enabled_tools` — the crate's `is_tool_enabled`
predicate, installed by `AgentLoop::set_enabled_tools` from `StartEnv.enabled_tools` in
`worker/core.rs`'s `default_build_loop`, BEFORE the prompt build so the `<tools>` section and the
enabled set cannot disagree, and applied to the COMPOSED set by `advertised_tool_specs`; the value is
installed VERBATIM, and the filter that decides what a child is told is `advertised_tool_specs` over the
composed set — which is what makes unchecking a Host verb remove it from the `<tools>` section instead of
advertising and refusing it. `enabled_tools` reaches Settings via `list_tools`, pinned by
`commands/settings.rs`'s
`list_tools_lists_the_engine_tools_and_the_host_tools_together`. `narrow` is a SECOND, INDEPENDENT
selector for a **definition's child**, not a subset of the first: before ADR 0127 it replaced the
parent's list outright, and after it the two are gated together on the `Override` and `File` rungs.
`enabled_tools` is therefore no longer the *only* control that can restrict a Host verb, but it is still
the only one that reaches Settings and the only one that can turn a Host verb off for a **Session**. Finally, this decision does NOT make
the metered-provider failover gap
(`docs/features/keenable-search-known-gaps.md` §2) fixable by moving code — that gap needs a per-provider
"this one is paid" attribute on the `SearchProvider` trait, which is a crate change regardless of where a
NEW provider lives, and its §2 text asserting *"the fix is a crate release, so it is out of this repo's
reach"* remains true for the six shipped providers. **The five accepted defects of the verb that
shipped are recorded in `docs/features/specstream-search-known-gaps.md`** — the vendor envelope observed
once, so the residual is vendor **drift**; the missing third leg of the proxy ladder; the unguarded
`PROVIDER_KEY_URLS` key set; the absent spend readout; and the Abort that settles the model's view
without touching the call. **Five stands** — two of those items changed SHAPE on 2026-11-30 without
changing STATUS, and each is named here after the defect rather than after the artifact that used to
carry it. §1 of that file now carries the narrower residual for the first item: the verb has been run
against the live vendor with a real key, so the envelope has been observed **once**, an unreadable `data`
is a hard error rather than the empty answer it used to be, and what no offline test can catch is vendor
**drift** — a field renamed inside `sources[]`, or `sources` itself renamed, both of which still parse
`Ok`. The third item's docblock half is closed — `PROVIDER_KEY_URLS` now names both populations its key
set holds (the crate's `SEARCH_PROVIDERS` plus the desktop-owned ids in
`commands/search_providers.rs`'s `DESKTOP_OWNED_SEARCH_PROVIDERS`, *"a key here with neither is dead
code"*) — so what is open is that the key set has **no mechanical rule on it**:
`grep -rn 'PROVIDER_KEY_URLS' src-tauri/` returns ZERO matches, `search_provider_vocabulary.rs` parses
the two provider LISTS and not this object, so an id that is neither a crate provider nor a
desktop-owned one is caught by nothing, and the only gate the table itself has is the `as const`
key-exactness its docblock calls "the only gate this table can have". What closes the other half is a
guard over those keys, and it has one prerequisite worth naming here because it is not obvious from
outside: `SPECSTREAM_PROVIDER_ID` is `pub` but `DESKTOP_OWNED_SEARCH_PROVIDERS` — the authority on
"desktop-owned", the list a second desktop provider must join — is a private `const`, so a guard cannot
name it from an integration test until it is widened, and a test written against the `pub` id alone
would re-spell the set and move the drift rather than remove it. §3 of that file carries the full shape
of both residuals. That file carries the defects and this ADR carries the decision; neither restates the
other, and a reader who has accepted the decision should read that file before deciding what the next
desktop-owned provider costs.
### The absorbed amendment stack, and what each marker's statement is now

Four dated markers once sat on this file's own stack; all four are discharged above and none of them
rests on this page any more. They are named here so a reader holding an older checkout, or a citation
pointed at the marker text, can still find the ruling each one carried — including the two defects the
2026-11-30 sittings recorded as having CHANGED SHAPE rather than status, because *"five stands"* is a
claim about the count and the count is the evidence:

1. **The 2026-11-30 `specstream_search` marker on the two owed `Consequences` obligations.** Both were
   discharged on the branch that shipped the verb, and the discharge is now the body text: the
   `CONTEXT.md` **Host tool** amendment (made — second tenant, nine verbs, the compose-time
   name-collision rule) and the `enabled_tools` citation, which was a `file:line` that never resolved
   (`dispatch.rs:196-201`; there is no `dispatch.rs` under the crate's `tools/exec/` at the pinned
   `fulcrum-harness` 0.10.0 and there was none at 0.8.0 either — that directory holds `access`, `bash`,
   `fs_tools`, `registry`, `search`, `skills` and `tests`, which is where this ADR's other `tools/…`
   citations really do live) and is now a **symbol** citation. **The numbers were right and the directory
   was wrong**: `is_tool_enabled` sits at exactly 196 through 201 of the crate's `harness/dispatch.rs` in
   both 0.8.0 and 0.10.0, so the citation was *checkable-looking* and unresolvable — the worst form of
   the defect this repo's no-`file:line` rule exists to prevent, and the coincidentally perfect line
   numbers are why nobody caught it. The claim this ADR turns on is not that a predicate exists but that
   the filter runs over the **composed** set, which is why `advertised_tool_specs` is named and not the
   predicate alone. The date on that sitting is the date of the sitting, matching every commit on the
   branch that shipped the verb (2026-11-29 / 2026-11-30); the `2026-12-02` a sibling file and
   `docs/decisions/0123-…` carry for the same event is a different convention and is deliberately not
   copied — see the note in `docs/features/keenable-search-known-gaps.md`'s front matter, which records
   the disagreement rather than settling it.
2. **The 2026-11-30 marker on the enumeration's THIRD item.** Shape changed, status did not: the
   `PROVIDER_KEY_URLS` docblock was written, so the open defect is the key set having no mechanical rule
   on it. Folded into the enumeration above.
3. **The 2026-11-30 marker on the enumeration's FIRST item.** Shape changed, status did not: the vendor
   probe has been made, so the residual is vendor drift. Folded into the enumeration above.
4. **The ADR 0126 marker of 2026-12-01 on the `narrow` clause.** The `narrow` half is SUPERSEDED and the
   `permission:`-gate half STANDS; both are now in the body, and the body carries ADR 0127's further
   amendment on top, because ADR 0126's own position was amended the next day.

- Condensed to one current statement under ADR 0140 (2026-12-11); its amendment stack is absorbed here.
