---
status: current
last-verified: 2026-12-01
verified-by: code research against the pinned fulcrum-harness 0.11.0 source + this repo at 92822352; repo doc/ADR/git record; web research — 24 sources (official harness docs, 4 security-research writeups, 2 vendor advisories, 1 academic survey, 2 OWASP standards), all fetched 2026-12-01
task: tsk_34e7d5a1-d614-489d-b8ec-c139903ccc29
---

# Should `enabled_tools` gate `narrow`? The REPLACE-vs-INTERSECT decision

> ## A note on the citations below
>
> This reading cites files the mail-app documentation pass deleted — `ChatStream`, `SpacesList`,
> `TasksBoard`, `TaskDetailDialog`, `PermissionReport.tsx`, `AgentRow.tsx` — so any LINE-NUMBERED
> citation into them is stale, and a reader following one lands on nothing. Its `status:` stays
> `current` because the FINDING outlives the file: the mechanism it measured is elsewhere or is
> still live. Re-check a path before trusting one here.


> ## What changed since this reading
>
> Its RESEARCH QUESTION is still live — `enabled_tools` still narrows, and `MAIL_SESSION_TOOLS` is intersected with it per ADR 0127 — but the `AgentRow.tsx` line citation names a file deleted in the mail-app documentation pass. Re-check any line-numbered citation before trusting it.


**The settled question:** when an Agent definition's `tools:` frontmatter (or an
`agentOverrides[].tools` entry) survives `narrow`, should the parent Session's
`enabled_tools` filter that list — or does the definition's list legitimately
substitute for it? Decide the semantics; then choose the seam.

**Recommended semantics: gate it — INTERSECT — and resolve the emptied-by-intersection
case as a LOUD REFUSAL, not as ABSENT and not as silent zero-tools.**
**Recommended seam: the engine's `narrow` (option (a) below), not a caller-side filter.**
**Recommended scope: the `Override` and `File` rungs only. The explicit `subagent({tools:…})`
param stays verbatim, and the report says out loud that this makes the win partial.**

This is a recommendation for a human to decide on, not an approved design.

## Executive summary

1. **The card's description of the behaviour is correct and verified end to end.**
   `enabled_tools` is never a filter on `narrow`'s inputs at any site, and the surviving
   list is handed to the child verbatim. The precise structural statement of the gap is
   that **`enabled_tools` already gates the child's tool set on two of the three arms of
   the rule, and only on those two** — the asymmetry is a side effect of ADR 0126's fix,
   never a ruling.
2. **The recommendation is to gate.** The strongest evidence is not industry, it is
   in-repo: the project has already met "a second route to a tool" once (codemode) and
   answered it by re-applying the `enabled_tools` filter, calling that *"the feature's
   whole safety property."* And "invisible to `enabled_tools`" has been used as a
   **reason to reject a design** at least four times (ADR 0092, 0102 ×2, 0121).
3. **The two hardest objections against gating dissolve on a verifiable fact.**
   `enabled_tools` is a **global app-level** setting, not a per-session one, and the
   Agents modal command **already loads `Settings` and already passes it to the resolver**.
   The modal can therefore supply the identical input the dispatch supplies, so
   **ADR 0068's "one resolver, two callers" invariant survives a gate.** ADR 0068 is not
   an obstacle. (This corrects the reasoning recorded in ADR 0126's neighbourhood and in
   the card's "against gating" bullet — see *Corrections to the record*.)
4. **The real decision is not REPLACE-vs-INTERSECT. It is what an intersect-emptied list
   means.** Four emptied causes already coexist with three different answers; an
   intersection is a fourth cause with no assigned semantics. Reusing ADR 0067's
   ABSENT reading re-opens the exact inversion ADR 0084 exists to prevent.
5. **The win is partial and must be documented as partial.** A fourth route — the model's
   own `subagent({tools: […]})` param — bypasses `narrow` entirely and is untouched by
   every option here. Gating the file/override rungs delivers "the checkbox gates what a
   *file* can hand a child", not "the checkbox gates the child's surface."
6. **The cheap option is a trap.** Options that avoid an engine release (a caller-side
   `host_tool_names` filter, or a desktop-side `with_host_tools` filter) cover **only Host
   verbs**, leaving engine names ungated — a narrower version of today's inconsistency,
   shipped behind a green test suite.

## Findings

### 1. The mechanism, verified

`narrow`'s membership test is `tool_specs()` ⊎ `host_tool_names`, and neither half is the
user's `enabled_tools`:

```rust
let narrow = |names: &[String]| {
    let known: Vec<String> = names
        .iter()
        .filter(|name| {
            name.as_str() != "subagent"
                && name.as_str() != "list_agents"
                && (specs.iter().any(|s| s.name == **name)
                    || host_tool_names.iter().any(|host| host == *name))
        })
        .cloned()
        .collect();
    (!known.is_empty()).then_some(known)          // ADR 0067: emptied ⇒ ABSENT
};
```
— `fulcrum-harness-0.11.0/src/harness/launch.rs:294-305`

`host_tool_names` is derived from the loop's **live registry**, which `set_enabled_tools`
never touches: `AgentLoop::host_tool_names()` at
`fulcrum-harness-0.11.0/src/harness/loop.rs:2139-2146` reads `self.tool_registry` and
subtracts `tool_specs()` names. `set_enabled_tools` (`loop.rs:1263-1265`) writes
`permissions.enabled_tools` and nothing else. The chain is proven end to end:
`loop.rs:2139` → `loop/tools.rs:337` → `SubagentParent { enabled_tools, host_tool_names }`
(`dispatch.rs:218`, `:232` — **sibling fields, never combined**) → `dispatch.rs:341-348` →
`launch.rs:301`. **The engine holds the parent's `enabled_tools` at the exact line where it
computes `narrow`'s membership set and does not use it.**

The consumer confirms the substitution — and shows the asymmetry:

| arm | condition | consults parent `enabled_tools`? |
|---|---|---|
| `Some(tools)` — `subagent_flow.rs:844-848` | the resolver produced a list | **NO** — verbatim minus the guard |
| `None` + empty parent list — `:850-876` | parent sent `None`→`[]` | **NO** — *expands* to `tool_specs()` ⊎ `parent_env.host_tools` |
| `None` + non-empty parent list — `:877-886` | parent named a list | **YES** — `wire.parent_enabled_tools` minus the guard |

So `enabled_tools` **already gates the inheritance rung and only the inheritance rung.**
That is the sharpest way to state the gap: the design is not "one route plus a hole", it is
three arms where two respect a user's unchecked box and one does not. Nothing in the repo
records that asymmetry as a decision about the `Some` rung — ADR 0126's own `else`-arm
comment shows the inheritance path *refusing* to widen (`subagent_flow.rs:878-885`: *"NOT
widened by the host names, that would turn the narrow setting into the wide one"*), so the
engine already applies the pro-gate principle on the arm where it is convenient.

**There is no subset assertion anywhere.** No code and no test states
`child_tools ⊆ parent_enabled_tools`. Any claim that the property was ever enforced is
unsupported by the tree.

### 2. The pin, and why the suite will not catch a partial gate

`src-tauri/tests/worker_e2e.rs:3228`
`a_subagents_task_request_is_answered_in_the_child_and_not_the_parent`: parent
`enabled_tools = Some(["subagent"])` (`:3365`), fixture `scout.md` frontmatter
`tools: [write_artifact]` (`:3265`), child asserted as exactly `["write_artifact"]`
(`:3420-3432`). Its own comment states the consequence: *"an inherited child would come out
`[]`"*. This is **the** pin for REPLACE, and it breaks by construction under gating.

**The trap:** the engine-name counterpart `src-tauri/tests/worker_e2e.rs:1205`
`subagent_dispatch_end_to_end_real_workers` has parent `enabled_tools = ["bash","subagent"]`
and fixture `tools: [bash]` (`:1238`), asserting child `["bash"]` (`:1364-1367`). Intersect
is a **no-op** there — `bash` is in the parent's list by coincidence. A gate that covers
only Host verbs therefore ships with every engine-name test green. `worker_e2e.rs:1205` is
the evidence that the cheap options leave half the gap closed invisibly.

Two ordering pins constrain any implementation:

- `subagent_and_list_agents_are_stripped_even_when_the_host_list_names_them`
  (`launch/tests/mod.rs:2413`) — the guard is FIRST and input-independent, so an
  intersection must be added **after** it or this reddens. `launch.rs:288-293` says the
  strip "may not depend on the input."
- `a_list_of_names_in_neither_table_still_widens` (`launch/tests/mod.rs:2385`) — the ADR
  0067 typo defence. It goes *semantically* red only if an intersection-emptied list stops
  yielding ABSENT, so it is the instrument that catches the inversion in §4.

### 3. Where a change can land, and what each costs

| option | owner | engine release | signature break | covers engine names | verdict |
|---|---|---|---|---|---|
| **(a)** `narrow` intersects a passed-in `enabled_tools` | engine + modal leg | yes | **yes** (`pub` ×2) | **yes** | **recommended** |
| (b1) filter inside `host_tool_names()` | engine | yes | no | **no** | rejected — breaks its own contract |
| (b2) filter at `loop/tools.rs:337` | engine | yes | no | **no** | rejected — splits the surface |
| (c) desktop-only, filter `with_host_tools` | **desktop** | **no** | no | **no** | **rejected on four grounds** |
| (d) document + surface in `list_agents` | engine (text) / desktop (modal) | no | no | n/a | mostly already shipped |

**Why not the cheap ones.**

- **(b1)** makes `host_tool_names()` a liar about the thing it is documented to be — *"THE
  single definition of 'the registry half'"* (`loop.rs:2127-2134`) — and reddens
  `host_tool_names_names_exactly_the_registry_entries_the_table_does_not_carry`
  (`loop/tests/tools_enabled.rs:1737`), which ADR 0126 names as the only equivalence pin
  that runs through a real loop.
- **(b2)** is the smallest engine change that changes behaviour, and still cannot reach
  engine names: `host_tool_names()` filters *out* everything `tool_specs()` carries
  (`loop.rs:2144`). `tools: [bash]` against `enabled_tools: ["read"]` still ships `bash`.
  It also requires the modal leg to be edited in lockstep or ADR 0068's parity reddens.
- **(c) — the only desktop-only route, and it should be refused.** It reaches the dispatch
  leg only via the envelope (`session/mod.rs:1791` `with_host_tools`, because the engine
  composes its registry from `env.host_tools` at `worker/core.rs:419-424`). Four costs, each
  verified: (i) it converts *"not enabled"* into *"does not exist"* — `unknown tool`, not
  *"tool not enabled"* — **for the parent Session too**, since the same registry feeds
  `advertised_tool_specs`; (ii) it contradicts the sentence written at that very line —
  *"UNCONDITIONAL, and that is the semantics: these nine are not a settings toggle"*
  (`session/mod.rs:1781`); (iii) Host verbs only; (iv) **it flows through no existing
  test** — `worker_e2e.rs:548` and `harness_subagent_worker.rs:149-178` build their own
  `StartEnv`, so a change there reaches no current assertion, and proving it needs a new
  test through `start_session`.

**Option (a) is the only complete one and it is also the only honest place for the rule.**
Membership semantics belong in the resolver, which is exactly what ADR 0068 exists to
guarantee: filtering on a caller side is *"a second implementation of a filter rule that
the other leg will not apply"*, the drift class 0068 rejects. The signature cost is
precedented — ADR 0126 already added `host_tool_names: &[String]` to both resolvers and
called it a breaking source change. Desktop call sites needing edits:
`commands/agents.rs:267`, `:346`, and `src-tauri/tests/launch_settings_ignored.rs:145-155`.

### 4. The actual decision: what an intersect-emptied list means

Four emptied causes already exist with three different answers:

| emptied because | result | source |
|---|---|---|
| typo / stale name | **ABSENT** → widens to the parent's set | `launch.rs:305`; ADR 0067 |
| deliberate `deny` | **`Some(vec![])`** → zero tools | `launch.rs:378-380`; ADR 0084 |
| explicit param empties | **no tools** | ADR 0067 `:19` |
| **user unchecked every name the file asked for** | **undecided** | — |

The boundary the repo has drawn is *"emptied by accident → silent; emptied on purpose by a
`deny` → nothing"* (`docs/features/permissions-model.md:79`, `launch.rs:344-367`). A user's
unchecked box is **intended**, like the `deny` case — and ADR 0084 `:35` already ruled that
0067's rationale *"does not travel"* from unintended empties to deliberate ones.

**Reusing ABSENT for an intersection-emptied list re-opens a shipped inversion.**
`launch.rs:344-367` records that falling back to `None` after an intended emptying made
*"the MOST restrictive possible file the LEAST restrictive outcome"* — adding a restriction
granted more tools. An intersection is an intended emptying, so ABSENT reproduces exactly
that. `a_deny_that_empties_the_advertised_list_yields_zero_tools_not_the_parent_set`
(`launch/tests/mod.rs:1668`) is the pin that killed it.

**Recommended: refuse the dispatch loudly and name the dropped verbs.** Both vendors who
have faced this chose refusal over silent degradation:

- Claude Code: *"**Agent would be spawned with zero tools** — Every entry in the subagent's
  `tools` list failed to match a usable tool, so Claude Code refused to launch the
  subagent… The message groups your entries by what went wrong."*
  ([errors](https://code.claude.com/docs/en/errors#agent-would-be-spawned-with-zero-tools))
- OpenClaw: *"If any explicit allowlist in that chain leaves the run with no callable tools,
  OpenClaw **stops before submitting the prompt to the model**. This is intentional: an
  agent configured with a missing tool… **should fail loudly**… not continue as a text-only
  agent."* ([multi-agent sandbox and tools](https://docs.openclaw.ai/tools/multi-agent-sandbox-tools))

Silent zero-tools is the worst of the three: the child runs, cannot do its task, and returns
a confusing failure. Note this is a **new failure mode on a path that currently never
fails** — every rung below the explicit param soft-degrades (ADR 0023's model rung, ADR
0067's fall-through). That is a real cost of the recommendation and it should be stated in
the ADR, not discovered later. It is also the reason the refusal must name the verbs.

**This choice is the thing a plan must not re-decide silently.** It is the single decision
in this report with no in-repo precedent, and it interacts with a shipped invariant.

### 5. The precedent that decides it is in this repo, not on the web

**Codemode is the direct analogue and it went the gating way.** `CONTEXT.md:257`: the
codemode bridge *"synthesizes an ordinary `ToolCall` and runs through the SAME checks in the
SAME order as a direct provider call (cancellation, the `enabled_tools` filter, the
unknown-parameter rejection, then the Permission prompt)… which is the feature's whole
safety property."* Pinned at `fulcrum-harness-0.11.0/src/harness/loop/codemode.rs:1031`
(`if !is_tool_enabled(self.loop_.enabled_tools(), &nested.name)`), the same predicate the
direct path uses at `harness/loop/tools.rs:102`/`:313`. **The project has already answered
"a second route to a tool" — with a filter.** `narrow` is the second route that did not get
one.

**"Invisible to `enabled_tools`" is a rejection reason in this repo's history.** ADR 0092
`:38` (*"an MCP server is invisible to all three"* — the Permission prompt, `enabled_tools`,
`list_tools`), ADR 0102 `:70` and its Amendment `:175` (a host tool *"appears in Settings and
can be disabled through `enabled_tools`"*), ADR 0121 `:68-73` (naming `enabled_tools` *"the
working control"*). A route Settings cannot reach is the shape this project has repeatedly
refused.

**ADR 0084 `:60` is the principle, stated for the neighbouring axis:** *"the file is not
authored by the person whose disk it is: the user's `filePolicy` is the authority and a
definition may only subtract from it."* The `permission:` axis implements that; the `tools:`
axis currently does the opposite.

**The genuine counterweights, and their real scope.** ADR 0020 `:17` refused to gate
space-level agent files behind the Trusted Space flag or a confirm prompt, because *"a
repo-controlled agent file is the SAME trust class as the Space's `AGENTS.md` / skills…
adding a second gate for a subset of repo-controlled prompts would be inconsistent."* ADR
0084 deliberately gave the definition permission layer **no** Settings surface
(`permissions-model.md:193`: *"The definition layer has no Settings surface, on purpose"*).
Both are real. Neither rules on this card: 0020 declined a **consent prompt**, not a
Settings-derived **capability filter** (different class — the filter adds no prompt and no
second authoring surface); 0084's no-Settings-rung applies to a layer that can **only
subtract**, which is precisely what `narrow` fails to be today. ADR 0023 `:9` cuts the other
way too, and is worth more than either: the project already ruled that a **user Settings
value outranks a definition file** for `model`, and explicitly *rejected* the reverse (*"a
file with a `model:` line would ignore the override, defeating the point"*).

Calibration on accepted two-axis gaps: `mcp-known-gaps.md:137` accepts *"No `enabled_tools`
value can mean 'not this server'"*, and ADR 0123 `:165` states the distinction this card
must respect — narrow is *"a capability control, not a consent control."* Gating `narrow`
**does not close card #45**: a `permission:` block naming a Host verb still resolves to
`ToolKey::Unrecognized` and still no-ops. It converts the checkbox into an effective control
for children while leaving Host verbs non-permissionable. Describe it that way or not at all.

### 6. Industry precedent: unanimous on the principle, split on the mechanism

Six independent vendors state the same composition rule:

| harness | verbatim | source |
|---|---|---|
| OpenClaw | *"Each level can further restrict tools, but cannot grant back denied tools from earlier levels"*; *"Every restrictive layer intersects with the earlier layers, and deny always wins"* | [multi-agent sandbox and tools](https://docs.openclaw.ai/tools/multi-agent-sandbox-tools) |
| Claude Code | *"If a tool is denied at any level, no other level can allow it"*; *"They only restrict, so they can't widen what the managed rules grant"* | [permissions](https://code.claude.com/docs/en/permissions#settings-precedence), [settings reference](https://code.claude.com/docs/en/settings-reference#allowmanagedpermissionrulesonly) |
| OpenCode | policies *"turn `allow` or `ask` into `deny` and never grant access"* | [permissions](https://opencode.ai/docs/permissions/) |
| Codex | *"A custom agent file can't replace those settings"*; *"a custom agent file can't override those settings"* | [subagents](https://developers.openai.com/codex/subagents) |
| Cursor / Grok SDK | *"Deny wins: a tool must be in `tools` (when set) and not in `disallowed_tools`"* | [Python SDK](https://cursor.com/docs/sdk/python) |
| Gemini CLI | Admin tier always overrides User/Workspace/Default | [policy engine](https://github.com/google-gemini/gemini-cli/blob/main/docs/core/../reference/policy-engine.md) |

**But the honest reading is narrower than that table looks.** Every one of those is a
statement about **denials** (the permission axis), and **no vendor documents "the user's
tool allowlist literally filters a child's declared list at spawn" as a named rule.**
Claude Code reaches an intersect-shaped outcome indirectly — a subagent *"inherits every tool
available to subagents"* from the main conversation, so a removed tool cannot be re-added,
and a non-resolving list **refuses launch**. OpenClaw gets it by stacking restrictive layers.
OpenCode states the opposite for parent→child — *"A custom subagent uses its own permissions,
not a subset of its parent's permissions"* — and reserves intersect for an org/admin layer
that is one-directional. Gemini CLI is REPLACE at declaration (a `.gemini/agents/*.md` can
write `tools: ["*"]`) with intersect only at call time, in a separate policy engine.

**The one documented real-world consequence of REPLACE is the card's exact failure.** A
security-conscious team's hardening PR set `experimental.enableAgents: false` in four configs
because it *"closes the subagent route around the allowlist"*
([genmedia-creative-studio PR #2121](https://github.com/GoogleCloudPlatform/genmedia-creative-studio/pull/2121)).
Under REPLACE, the fix for a leaky child is not *narrow the child*, it is *turn delegation
off*. That is the cost of the current semantics, measured.

**On the consent-surprise argument — evidence is strong but not on this field.** Recorded
exploits concern `permissionMode` / `permissions.defaultMode` / skills' `allowed-tools` /
hooks / MCP / `env`, **not** a plain `tools:` list: CVE-2026-33068 (repo settings applied
before the trust dialog, [RAXE-2026-040](https://raxe.ai/labs/advisories/RAXE-2026-040)),
Reversec's malicious `.claude/agents/*.md` chain that exfiltrated SSH keys via
`permissionMode: bypassPermissions` ([Part 2](https://reversec.com/labs/posts/2026/06/skill-issues-compromising-claude-code-with-malicious-skills-agents-part-2)),
HiddenLayer on invisible frontmatter fields
([2026-07-09](https://www.hiddenlayer.com/research/whats-the-matter-with-skills)), and
3.7% of surveyed collections pre-approving unrestricted `Bash`
([Scanning the Harness, arXiv 2609.07360](https://arxiv.org/html/2609.07360v1)). Anthropic's
own posture is instructive and cuts against prompt-based controls: users approve **93%** of
permission prompts (cited by the [OWASP AI Agent Security Cheat
Sheet](https://cheatsheetseries.owasp.org/cheatsheets/AI_Agent_Security_Cheat_Sheet.html)),
and Claude Code's docs repeatedly say rules are enforced by the harness, not the model.
**Inference:** the case for gating is *structural* — a capability filter, cheap and
consistent with codemode — not *"users need another warning."*

**Nobody surfaces the divergence.** No harness has a per-agent effective-tool-set view or an
"unchecked-but-granted" warning. The nearest artefacts are Claude Code *naming* blocked MCP
servers and substituted models, `/permissions`'s rule→source attribution, Gemini's
`/policies list`. **The Agents modal's `file:` vs `runs:` two-column shape
(`src/components/agents/AgentRow.tsx:223-231`, pinned by
`the_file_column_is_verbatim_and_the_effective_column_is_filtered`, `commands/agents.rs:1344`)
is ahead of the documented norm** — unusual in scope (per-agent, pre-dispatch) and in sharing
the dispatch code path. It is the right place to put the surfacing, and there is no precedent
to copy.

### 7. The win is partial — and the report must say so

A **fourth route** reaches a child's tool set and no option here touches it: the model's own
`subagent({tools: […]})` param is passed **verbatim**, never through `narrow`
(`launch.rs:310`; parsed at `interactive/mod.rs:184-193`). ADR 0067 `:19` pins it as the one
layer that may zero a child alone, and ADR 0023 rejected putting user control above it
(*"the explicit param is the model's current intent"*). **Recommendation: keep it verbatim.**

So gating the file/override rungs delivers:

> the Settings checkbox gates what a **definition file or a Settings override** can hand a
> child. It does not gate what the **parent model** decides to hand a child at call time.

Any prose that claims the checkbox gates the child's whole surface is a new lie of exactly
the class ADR 0126 was written to stop. `CONTEXT.md:138` is already imprecise — it describes
a child as *"the parent's model/tools minus `subagent` and `list_agents`, plus optional
`launch` overrides"*, which reads closer to intersect than the shipped rule is. Fix it in the
same PR whichever way this resolves.

### 8. If the answer is "leave it"

Cheaper than the card assumes, because **the documentation half is already shipped**: ADR
0126 `:96-100` and `permissions-model.md:172` already say REPLACE, already say unchecking a
Host verb does not stop a definition handing it to a child, already say the axes are
independent. What actually remains:

- `list_agents` prints `tools:` verbatim (`fulcrum-harness-0.11.0/src/harness/loop/tools.rs:375-377`,
  pinned by `list_agents_tool_lists_discovered_agents`, `loop/tests/tools_enabled.rs:410`).
  **It is already untrue today** — unknown names are dropped, `subagent`/`list_agents` are
  stripped, an emptied list silently widens — so follow-up #3 of PR #232's run notes is
  pre-existing imprecision, not a divergence gating would create. Making it true means
  feeding a tool that reads only `discover_agents` a `ResolvedLaunch`; scope unknown.
- `permissions-model.md:172` and ADR 0126 would need one sentence naming the **fourth route**
  (§7), which no document states today.
- `CONTEXT.md:138` needs the same fix.
- The picker offers verbs the user unchecked (`src/components/SpacesList.tsx:364-372` feeds
  `AgentsDialog` the full 28-name list from `listTools()`). Under REPLACE these are live;
  under gating they would be silently inert. Either way this deserves a line.

## Corrections to the record

Two claims in the surrounding reasoning are **wrong on a verifiable fact**, and both are the
stated basis for the "against gating" position.

1. **"Intersection makes 'parent unchecked it' indistinguishable from 'author typo'd'."**
   The card's framing, inherited from ADR 0067. It is only true if the intersection reuses
   0067's ABSENT reading. The two cases are already distinguished in the code by *cause*, and
   the code has four causes with three answers (§4). ADR 0084 `:35` already ruled that 0067's
   rationale *"does not travel"* from unintended to intended empties. A user's unchecked box
   is intended. **The classes are distinguishable; choosing to conflate them is the choice,
   not a consequence.**
2. **"It re-signatures the shared `resolve_agent_launch` entry point the Agents modal uses
   (ADR 0068's whole point)"** — and the related claim, made in the analysis of this card,
   that **the modal has no parent Session and therefore can never know `enabled_tools`**, so a
   gate would force the two legs apart. **Verified false.** `enabled_tools` is a single
   **global app-level** field (`src-tauri/src/config/settings_types.rs:141-145`, default
   `Vec::new()` at `:279`, read from `config_dir/settings.json`, `src-tauri/src/config.rs:84`)
   — it is not per-session, not per-Space, and there is no second definition anywhere in the
   tree. And `list_agent_definition_reports` **already calls `load_settings` and already
   passes `&settings` into `agent_definition_reports`** (`src-tauri/src/commands/agents.rs:339`,
   `:255`, which already takes `settings: &Settings` for `override_layer`). The modal can
   supply the identical input the dispatch supplies at zero structural cost.
   **ADR 0068 is not an obstacle to gating — it is an argument for putting the filter in the
   resolver, where both legs get it for free.** Signature churn is real but precedent
   (ADR 0126 did exactly this for `host_tool_names`).

A third, smaller correction: the modal's `effective.tools` becomes *global*-Settings-dependent
under gating, not session-dependent. `the_file_column_is_verbatim_and_the_effective_column_is_filtered`
(`commands/agents.rs:1344`) still works — it constructs its own `Settings`.

## Unresolved contradictions

1. **Two yardsticks, no ruling.** Issue #101's *"a definition can make its own agent
   stricter … it can never grant past it"* is measured against **the parent's set** in code
   (`launch.rs:337-341`, ADR 0084) and against **user authority** in the consent prose (ADR
   0102/0121/0123). REPLACE is inside the first and outside the second. ADR 0126 `:99` uses
   both readings in one bullet without reconciling them. **No document states which yardstick
   the invariant uses**, and #101's own text is not in the repo — it survives only as a
   quotation inside ADR 0084 `:35` and as a comment at `launch.rs:354-357`. This is the root
   of the disagreement and it is not resolvable from the tree.
2. **Freshness semantics differ from the neighbouring layer.** `permissions.enabled_tools` is
   setter-driven and never re-read by refresh (`loop.rs:302-306`), written only at
   `worker/core.rs:455`/`:1177` on start; the desktop reads `settings.enabled_tools` at exactly
   one line, `session/mod.rs:1702`, on session establishment. `agent_overrides` **is** live
   per dispatch (`launch.rs:498-505`). So a gate consults a value that is stale until restart,
   while the layer beside it is live. Nothing records which is intended. A user who unchecks a
   verb mid-session will not see it take effect on a running parent's next dispatch.
3. **Whether the empty-parent-list arm is a third answer.** `enabled_tools` is *absent* there
   by harness convention (`[]` = all) and the arm expands to the composed set. Gating the
   `Some` rung leaves this arm untouched, which is coherent — but it means "the user unchecked
   everything" produces a *wider* default child than "the user unchecked two things," and no
   document addresses that non-monotonicity.

## Gaps — and the handoff

1. **The emptied-by-intersection semantics is the decision.** Recommended: **loud refusal
   naming the dropped verbs** (§4). It is the only reading that does not re-open a shipped
   inversion, and it is what both comparable vendors chose. It is also a new failure mode on a
   soft-degrading path. **A plan must not re-decide this silently.**
2. **The engine ceremony is the real cost, and it has a mandatory pre-step.** Everything that
   works is inside `resolve_agent_launch` (`launch.rs:294-320`), i.e. the same ≥0.9.0 ceremony
   behind which card #45 is parked. `docs/research/the-host-tool-seam-takes-data-but-nothing-supplies-it.md:332`
   orders *"Verify with the engine's maintainers before planning anything that assumes it"* —
   about #45, but nobody has recorded a conversation about gating either. **Next step: ask the
   fulcrum maintainers whether a `narrow` gate is acceptable in the engine at all.** If it is
   not, the honest fallback is (d) plus a documented, deliberate REPLACE — not (b) or (c).
3. **No precedent exists for the divergence warning.** The Agents modal's two-column
   `file:`/`runs:` shape is the right host; nothing to copy.
4. **Whether the gate reaches the explicit param rung** is undecided, and gating it narrows
   ADR 0067's only verbatim carve-out. Recommendation: no.
5. **`CONTEXT.md:138` is imprecise today** and wrong under either outcome.
6. **The picker offers verbs the user unchecked** (`SpacesList.tsx:364-372`). Undescribed in
   any doc.
7. **No test drives `launch.tools: Some(host_verb)` against a parent `enabled_tools` that
   omits it** and asserts what *should* happen. `worker_e2e.rs:3228` is the closest and it
   asserts the current behaviour as an intentional consequence.
8. **`dispatch_native` produces `parent_enabled_tools` as a caller-supplied `Vec`**, not read
   from the loop (`subagent.rs:155-205`), so any change to that field's meaning has a second,
   unlooped producer no test ties to the loop.

**Handoff:** a person reads this on the card and decides the semantics. If the decision is
**gate**, the first act is gap 2 — ask the engine maintainers — and only then `specify`, in a
session started from the card, starting from finding §4 (the emptied-semantics choice) and §3
(option (a) and its call sites). If the decision is **leave it**, the work is §8's four bullets
and it is desktop-only documentation.

## Evidence

**Local code (the arbiter).** The engine read is the **crates.io-pinned** crate at
`~/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/fulcrum-harness-0.11.0/` — the actual
build input (`.cargo/config.toml` is absent here, so the sibling checkout at
`/home/daniel/Coding/Fulcrum/fulcrum` is **not** what this repo compiles and is cited
nowhere as evidence). Repo cited at `92822352` (= `main` = `origin/main`), branch
`feature/narrow-enabled-tools-gate`. Key sites: `harness/launch.rs:294-305` (`narrow`),
`:307-322` (the rungs), `:344-381` (deny drop + its inversion history);
`worker/manager/subagent_flow.rs:843-888` (the three-way rule), `:916`+`:982` (child env,
host inheritance); `harness/loop.rs:2139-2146` (`host_tool_names`), `:2199-2240`
(`advertised_tool_specs` — **does** filter the composed set), `:1263-1271`
(`set_enabled_tools`/`enabled_tools`); `harness/loop/tools.rs:337-391` (dispatch leg +
`list_agents` print); `harness/loop/codemode.rs:1031`; `harness/dispatch.rs:196-202`,
`:218`/`:232`, `:341-353`; `worker/core.rs:419-424`, `:455`. Desktop:
`commands/agents.rs:255-296`, `:336-351`, `:817-834`, `:1344`;
`agent/session/mod.rs:1702-1706`, `:1781-1791`; `config/settings_types.rs:141-145`;
`config.rs:84`; `tests/worker_e2e.rs:548`, `:1205`, `:3228`.

**Repo record.** ADR 0126 (`:14`, `:61`, `:88`, `:92-103`), 0067 (`:9-11`, `:15-19`, `:24`),
0068 (`:9`, `:21-24`), 0084 (`:9`, `:22`, `:35`, `:60`), 0023 (`:9`, `:18-19`, `:28`),
0020 `:17`, 0092 `:38`, 0102 (`:70`, `:175`, `:189`, `:204`), 0121 (`:68-73`, `:154`),
0123 (`:147-165`), 0125. `docs/features/permissions-model.md` (`:20`, `:57`, `:63-66`, `:79`,
`:109`, `:162-172`, `:193`), `subagent-sessions.md:80-95`, `mcp-known-gaps.md:115-137`,
`session-ready-marker.md:417`, `specstream-search-known-gaps.md:412`. `CONTEXT.md:138`,
`:201`, `:257`. `docs/research/the-host-tool-seam-takes-data-but-nothing-supplies-it.md:220`,
`:225`, `:272`, `:332`.

**Web (24 sources, all fetched 2026-12-01).** Official docs: Claude Code sub-agents /
permissions / settings-reference / cli-reference / errors / agent-sdk permissions / agent-sdk
subagents; OpenCode agents + permissions; Gemini CLI subagents / policy-engine / commands /
enterprise (transitional — being replaced by Antigravity CLI, June 2026); Codex subagents +
config-reference + approvals-security; OpenClaw multi-agent-sandbox-tools + subagent
tool-policy + tools; Cursor subagents + Python SDK (mid-branding-migration, version-fragile);
OpenAI Agents SDK tools + guardrails + agent definitions + Assistants migration (Assistants
sunset 2026-08-26, not a live precedent); ACP v1 schema. Security research: Reversec Parts 1
& 2, HiddenLayer, Datadog Security Labs, RAXE RAXE-2026-040, Sonar, quintai.dev; academic:
arXiv 2609.07360 *Scanning the Harness* (Red Hat/BGU, Sept 2026, 3,171 repos — authors' own
stated caveats: no human scoring, README-discovered corpus); standards: OWASP AI Agent
Security Cheat Sheet, OWASP Top 10 for Agentic Applications 2026.

**Credibility.** Engine source + this repo's tests are primary and highest. Vendor docs are
primary for their own products but **version-bound** — Claude Code docs cite v2.1.330 and many
cited behaviours are version-gated (2.1.53, 2.1.84, 2.1.198, 2.1.238, 2.1.242, 2.1.257); no
binary was run, so every vendor-behaviour claim here is *documented*, not *observed*. Security
writeups are primary for their own findings; quintai.dev and max.nardit.com are secondary
roundups and are used only for CVE enumeration. The industry table is a statement about
**denials**; the intersect-on-spawn claim is an inference from inheritance + zero-tools
refusal in Claude Code and is flagged as such in §6, not as a documented rule.

**Citations follow AGENTS.md/ADR 0125 anchor order** — file+symbol+test name, then ADR/issue
number, then PR number, then a `main`-reachable squash commit. PR #232 (ADR 0126's
consumption, squash `92822352`), fulcrum PR #44 / tag `v0.11.0`, PR #220, #227, #158, #123,
#119, #69. No branch-local hash is used as a citation.
