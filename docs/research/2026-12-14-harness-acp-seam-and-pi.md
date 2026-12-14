---
status: current
last-verified: 2026-12-14
verified-by: >-
  mixed instruments — 5 researcher angles (Claude Code ACP path, the ACP-native
  CLI ecosystem, Pi disambiguation, a local subsystem audit against the live ACP
  spec, and a local Pi-history reconstruction) run read-only in the worktree
  `../archimedes-per-space-harness` on branch `feature/per-space-harness-research`
  off `main` @ `6e34d5a7`. Every load-bearing local claim was re-verified by the
  main agent directly (`manager.rs` auto_approve branch, `client.rs:331`
  `clientCapabilities`, `protocol.rs:11` version pin, `discovery.rs:142` api
  field, `translate.rs:217` update arms, `usage.rs:127` hard-coded subcommand,
  `AGENTS.md`'s posture line ("the desktop's own Rust runtime is the **default** Agent harness"), ADR
  0143's decision item 2, **Model-driven routing**). The two contested claims between
  angles were settled with external measurement, not judgement — `pi-acp` at
  542,058 downloads/week vs `@agentclientprotocol/claude-agent-acp` at 1,662,729,
  and `@earendil-works/pi-coding-agent@1.10.0` carrying `@earendil-works/pi-mcp`
  as a direct dependency (both from the npm registry, 2026-12-14). **No harness
  was spawned and no adapter was run**: every claim about an adapter's behaviour is
  from reading its source, docs, or registry metadata.
task: tsk_b527e8c9-aca8-43b7-a54b-f4d9c4158812
---

# Which harnesses actually reach the ACP seam — and where Pi belongs

Research question: *of the harnesses issue #157 named (OpenCode, Claude Code, Pi, ACP), which are
reachable through the seam ADR 0143 shipped — and should Pi sit behind it?*

Two rulings came out of this, both made by the owner in-session on the evidence below:

1. **Pi is ruled OUT of the ACP seam.**
2. **Per-Space harness selection is ruled OUT as a feature.** Issue #157 closes.

Both rulings are recorded durably, with the measured tree-side evidence, in
`docs/features/external-harness-seam-and-per-space-harness.md`; this report is the evidence behind it.

## Executive Summary

**The card's premise is false.** Issue #157 read as a build question — "explore swappable agent
harnesses" — but `aeb2ad04` (PR #286) already made adding a harness a **configuration act**. There is no
`match` on harness id in the Rust session path — no hard-coded command, and no per-harness capability
assumption; an `external_harnesses` row gets discovery → picker → session → prompt → tools →
permissions → resume → cross-harness switching with zero Rust changes. So "the other three harnesses"
is not a build question and needed no research to answer.

**What the research did find is a per-vendor distinction the code cannot express.** "Speaks ACP" is a
claim about a mandatory floor of four methods, and the ecosystem splits sharply on **who owns the
contract**:

- **First-party**: `agy acp` (Google — the one that shipped), `opencode acp` (Anomaly), plus
  `gemini --acp`, `copilot --acp --stdio`, `cursor agent acp`, and ~30 others.
- **Org-hosted adapters**: `@agentclientprotocol/claude-agent-acp` and
  `@agentclientprotocol/codex-acp`, co-authored by the vendor *and* JetBrains *and* Zed.
- **Sole-author adapter**: `pi-acp`, authors `["Sergii Kozak"]` — and it is the only ACP path Pi has.

**Pi is ruled out, and the reason is not the adapter's quality.** `pi-acp` is healthy — 542k
downloads/week, 7 contributors, 54 test files, CI, listed in the official ACP registry and in Zed's
docs. The decisive fact is that **hosting Pi behind ACP removes a capability Pi has today**: the adapter
accepts `mcpServers` in `session/new` and stores them *without wiring them through* (README
Limitations; PR #164 unmerged), while Pi 1.10.0 ships `@earendil-works/pi-mcp` as a **direct
dependency** — measured against the registry, not inferred. Two of Pi's four interactive dialogs
degrade to chat text, and Pi has **no permission model** at all, so the only ACP-visible gate is
whatever an extension opts into. ACP can carry Pi's *transcript*; it cannot carry Pi's *ecosystem*.

**The prior decision does not block this, and never did.** ADR 0022 contains **no prohibition
sentence** — its operative clause enumerates four removed *mechanisms* and its rationale is a bootstrap
rationale. It forbids Pi as the **native** harness, not an external user-configured process. So the
Pi ruling is a ruling about *fit*, not a reversal of a merged decision.

**What actually blocks the seam is the client, not the harnesses.** The audit found the shipped client
advertises `clientCapabilities: {}` — literally empty — which the spec says means every omitted
capability is **UNSUPPORTED**. Combined with no `authMethods` parsing anywhere in `agent/acp/`, that
produces the finding that outranks the whole card: **27 of the 43 agents in the ACP registry's own CI
matrix return `auth_required` on `session/new`, and this client's probe treats that as a crash.** The
error goes to a debug file that does not exist unless `FULCRUM_DEBUG=1`; the harness silently
contributes zero models; the user is told nothing and has no in-app way to sign in.

## Findings

### 1. Adding a harness is configuration, not code

The full path, traced and harness-agnostic: `settings_types.rs:60-86` (`ExternalHarnessConfig`) →
`session/mod.rs:640-647` (`append_external_harness_models`) → `acp/discovery.rs:97-146` (builds `Model`
rows) → `session/config_options.rs:55-101` → `session/external/config.rs:51-191` (selection dispatch)
→ `agent/session/external/mod.rs:31-39` (`spawn_spec_from` copies `command`/`args`/`env` verbatim) →
`acp/client.rs:132-139`.

`antigravity` appears in the tracked Rust files **only** in tests and doc comments, measured
**case-insensitively** (`git ls-files -- '*.rs' | xargs grep -n -i antigravity` → 12 lines, all inside
`src-tauri/src/`: `discovery.rs:177-178`, `usage.rs:190-191`, `external_harness.rs:19,102,108`,
`settings_types.rs:57,62,65,681`, `handoff.rs:4`). The rule is stated because the rule changes the
list: case-**sensitively** `settings_types.rs` yields `62,681` and nothing else — `:57`, `:65` and
`:681` all carry a capital A — so that file's `57,62,65,681` is complete only case-insensitively, and
:65` is `(e.g. "Antigravity")`. The frontend's
`ANTIGRAVITY_PRESET` (`ExternalHarnessesPanel.tsx:16`) is a convenience button only; `makeCustomHarness`
(`:87-103`) creates a placeholder the user edits.

**The one exception** is the usage-left indicator, which is hard-wired to an `agy`-shaped CLI:
`usage.rs:127` runs `cmd.args(["usage", "--json"])` against *whatever* command is configured, and
`usage.rs:51-55` parses that tool's specific JSON envelope. For any other harness it returns nothing,
and `commands/acp.rs:27-33` swallows the error into one debug line. The feature is simply absent, and
nothing says so.

### 2. Per-vendor ACP reachability

| Harness | Verdict | Invocation | Contract owner |
|---|---|---|---|
| Antigravity | first-party | `agy acp` | Google LLC |
| OpenCode | **first-party** | `opencode acp` | Anomaly |
| Claude Code | **adapter** | `npx @agentclientprotocol/claude-agent-acp` | Anthropic + Zed + JetBrains |
| Codex | **adapter** | `npx @agentclientprotocol/codex-acp` | OpenAI + JetBrains + Zed |
| Pi | **adapter, sole author** | `npx pi-acp` → spawns `pi --mode rpc` | one person |

**Claude Code has no ACP of its own.** Anthropic's CLI reference contains zero occurrences of "ACP";
the docs index has no ACP page; the feature request is still open (anthropics/claude-code#24411,
reviving the closed #6686). What exists is an adapter driving Claude Code through the official Agent
SDK. The same is true of Codex, where the ACP path is `@agentclientprotocol/codex-acp` wrapping
`codex app-server` — a protocol OpenAI labels "experimental and isn't supported for production
workloads". OpenCode, by contrast, implements ACP **in its own tree** (`packages/opencode/src/acp/`)
and publishes the most complete agent-side ACP documentation in the ecosystem.

So `settings_types.rs:57`'s comment — *"(e.g. Antigravity via `agy acp`, Claude Code, Codex, Pi)"* —
is right that all four are driveable and wrong if read as four ACP speakers. Two are adapters; the
fourth has one.

### 3. Pi: three findings, in increasing weight

**(a) Pi has no first-party ACP.** Verified as a strong negative: `earendil-works/pi` @
`0c67f91`, an 8,765-file tree with **zero** occurrences of `acp` in any path, and zero matches across
`README.md`, `docs/cli.md`, `docs/how-pi-works.md`, `docs/index.md`, `docs/cli-integration.md`,
`docs/mcp.md`, `docs/security.md`. Pi documents exactly four integration modes — print, JSON, RPC, SDK.
ACP is not among them.

**(b) The adapter is healthy; the "hobby package" reading is wrong.** Two angles contradicted each
other and the disagreement was settled by measurement:

```
pi-acp                                    542,058 downloads / week
@agentclientprotocol/claude-agent-acp   1,662,729 downloads / week
```

`pi-acp` has 7 contributors (top: svkozak 140, ryanabx 69), 54 test files, `ci.yml`, weekly releases,
and is listed both in the official ACP registry (`id: "pi-acp"`, v0.0.36) and in Zed's external-agents
docs as "Pi Coding Agent … an ACP-integrated External Agent". It implements 11+ handlers including
`requestPermission`, and emits config options with ids `model` and `thought_level` — exactly the two
`protocol.rs:262-270` looks for, so this client's discovery would populate.

The residual risk is narrow and specific: **no vendor and no editor consortium has signed the
contract.** Compare registry authors — `claude-acp` → `['Anthropic','Zed Industries','JetBrains']`;
`codex-acp` → `['OpenAI','JetBrains s.r.o','Zed Industries']`; **`pi-acp` → `['Sergii Kozak']`**.
Pi's roadmap can break it with no coordination obligation, and `0.0.x` semver plus the README's own
"expect some minor breaking changes" means there is no compatibility floor.

**(c) The decisive finding: the seam is a capability regression for Pi.** `pi-acp` accepts `mcpServers`
on `session/new` and **stores them without wiring them through** — verbatim from its README Limitations;
PR #164 ("Mount session/new MCP array on the pi process") is unmerged. Meanwhile Pi 1.10.0 carries
`@earendil-works/pi-mcp` as a direct dependency, and `docs/mcp.md` documents a first-party MCP client
(stdio + streamable HTTP + OAuth). **Hosting Pi behind ACP therefore removes a capability Pi has
today** — and it makes this repo's own ADR 0018 `mcp` proxy tool dead weight against a Pi backend.

The same pattern recurs twice: 2 of Pi's 4 interactive dialogs (`input`, `editor`) are cancelled with
a chat message, and `custom()` returns `undefined`; and Pi has **no permission protocol** — its
`docs/security.md` says plainly that it "does not ask for approval before every tool call", with safety
resting on project trust and OS containment. A host relying on ACP's permission primitive gets a gate
that is opt-in per extension, not a security boundary.

Pi's own docs point a non-Node host with a rich UI at **RPC** ("language-independent integrations,
process isolation, IDEs"); what Pi would actually prefer — the in-process SDK — is unreachable from
Rust. This is the same shape as the decision this repo already made once: `docs/research/pi-rpc-replaces-acp.md`
found the adapter "loses 17 distinct things" and recommended dropping it.

### 4. The prior Pi decision is narrower than its title

`056e9742` (2026-10-03) ripped out the external Pi harness: it flipped
`docs/research/pi-rpc-replaces-acp.md` to `status: retired`, **deleted 7 ADRs** (`0001`–`0005`, `0009`,
`0012`), removed `src-tauri/src/bin/fake_pi.rs` (920 lines) and `src-tauri/tests/pi_wire_smoke.rs` (378
lines), and left a dangling pointer at a deleted `docs/roadmap/pi-rpc-swap.md`. Pi was the **default
agent entry** in shipped code before that — `git show 056e9742^:src-tauri/src/config/registry.rs` has
`id: "pi"`, `args: ["--mode","rpc"]`.

But the scope resolves cleanly in Pi's favour. `grep -n -iE 'never|must not|forbid|prohibit|again'
docs/decisions/0022-native-harness-only.md` returns **one** hit, about re-entering API keys. The file is
28 lines and is a *removal record*, not a rule: its operative sentence names four mechanisms
(the `pi --mode rpc` process, the env-gated bridge socket, the registry with `pi` as default, the
model-catalog seeding) and its rationale is "the external path was a bootstrap and testing vehicle".
It also predates `fulcrum-harness` entirely — zero mentions of it.

Two consequences worth stating precisely:

- The Pi ruling is a ruling about **fit**, not a reversal of a merged decision, so it needs no ADR.
- Admitting Pi as an `external_harnesses` row would **not** have revived `pi-archimedes` either.
  ADR 0143:22 already forecloses the bridge channel ("external harnesses enter only via the standard
  ACP stdio protocol and explicit user configuration"), which is a different channel from the bridge
  socket and the extension API the suite couples to. The suite stays dead.

### 5. Per-Space harness selection — ruled out

ADR 0143 routes through the unified model picker: `external_harnesses` is a **global settings** field
and the picker is reached from `SessionConfigBlock`, i.e. **per Session**. ADR 0143's **routing** text is
silent on Space: its decision routes per Session and nowhere says a Space carries a harness. Its only
occurrence of the word today is the Consequences bullet added on this branch recording that per-Space
harness selection is ruled **out** — so `grep -ci "space"` over the ADR reads **1** here and read **0**
at `6e34d5a7`; scope that instrument to a rev or read the hit, or it will look like the ruling was never
written down. Per-Space selection would mean a Space carrying a default harness that Sessions
inherit — a layer nothing in the shipped design anticipates, and one the ecosystem evidence gives no
pressure toward: the harness choice is a property of *which model you want*, and the model picker is
already the surface that expresses it. **Ruled out; issue #157 closes.**

### 6. Contradictions found and resolved

| Contested claim | Resolution | Instrument |
|---|---|---|
| `pi-acp` is "a weak personal 0.0.x" vs "well maintained" | **Well maintained.** 542k dl/wk, 7 contributors, 54 tests, CI, registry + Zed listed | npm downloads API, GitHub API |
| `pi-acp` "supports only `loadSession` + `session/list`" | **Wrong** — that read the capability *advertisement*, not the implementations. 11+ handlers incl. `requestPermission` | `svkozak/pi-acp` adapter source at `0f7cafcf` — a rev of the adapter's own repo, not of this one |
| ADR 0143 says `api: Some("acp")`; code says `openai-completions` | **Code is right, ADR was wrong** — now corrected in place (see §Repairs) | `discovery.rs:142` read directly |
| "Pi has no native MCP client" (retired research doc) | **Stale.** True at 0.87.1, false at 1.10.0 | registry: `pi-mcp` is a direct dep |

### 7. What blocks the seam is the client — five defects the card never contemplated

Ranked by what a real user would notice. All verified in code, not inferred.

1. **Authentication is a dead end, and it hits ~63% of the ecosystem.**
   `grep -rn "authMethods\|auth_methods\|authenticate" src-tauri/src/agent/acp/` → **nothing**.
   `InitializeResult` (`protocol.rs:126-136`) has no such field, `client.rs` has no `authenticate`
   method among its 706 lines, and `clientCapabilities.auth.terminal` is never advertised. An
   `auth_required` on `session/new` is indistinguishable from a crash: `discovery.rs:113-118` sends the
   message to debuglog (a no-op unless `FULCRUM_DEBUG=1`) and falls back to a static `models` list
   that both UI presets ship empty. **The user sees a harness with no models and no explanation, and
   has no in-app way to sign in.** The only recovery is an external terminal plus a refresh — which
   re-probes, costing up to 10 s each time, because `succeeded` stays false.
2. **`clientCapabilities: {}`** — `client.rs:331`, verified literally empty. The spec: "MUST treat all
   capabilities omitted in the `initialize` request as UNSUPPORTED". Off: `fs/*`, `terminal/*`,
   `elicitation/create`, MCP server handoff (`mcp_servers: Vec::new()` at `client.rs:344`), subagents,
   notices, compaction, boolean config options. A third of the protocol is dark, which is *why*
   Fulcrum' own tool/file policy cannot be enforced against an external harness.
3. **`auto_approve` grants durable permissions with no human in the loop.** Verified path,
   `manager.rs:465-477`: `.find(|o| o.kind.starts_with("allow"))` — and `"allow_always".starts_with("allow")`
   is `true`. It takes the **first** match, so the *agent's* option ordering decides whether a
   convenience toggle pre-approves destructive tool calls for the life of the agent's stored decision.
   Neither the config field (`settings_types.rs:78-81`) nor the UI switch
   (`ExternalHarnessesPanel.tsx:184-191`, a bare `Switch` labelled "Auto-approve") distinguishes the two.
   The manual path renders both as distinct buttons; the automated path throws that away.
4. **`usage --json` is hard-coded** (`usage.rs:127`) — see §1. Inert for every non-`agy` harness,
   silently.
5. **`context_usage_update` is not a spec variant.** `translate.rs:217` handles
   `"context_usage_update" | "compaction_update"`; the spec's stabilised name is **`usage_update`**, and
   the payload differs (`{used, size, cost}` vs this repo's `{usedTokens, windowTokens}` at
   `src/lib/tauri/types.ts:1113-1119`). `compaction_update`'s forwarded frame carries `compactionId`/`status` and no
   `active`, which is what `store/sessions.ts:2754` reads. **Neither arm can fire correctly for either
   name** — dead code that reads as working functionality. 14 further spec variants fall through
   `_ => None` (`translate.rs:224`), including `plan` checklists and `user_message_chunk` (so a resumed
   ACP session shows no user bubbles).

Also verified, lower severity: `session/close` is sent as a *notification* then the child is killed
(`client.rs:402-410`) where the spec requires a request gated on `sessionCapabilities.close`; the
protocol version is a bare constant (`protocol.rs:11`) whose negotiated reply is parsed and **never
read**, so a v2 agent would report every turn as `EndTurn` the moment it was accepted; and
`external/config.rs` has **no test module**, so the cross-harness handoff ADR 0143 headlines is
untested, as is `try_start_external_session`, the `auto_approve` branch, the `-32601` branch, and both
timeout paths.

## Evidence

**Primary — protocol and registry** (read directly, 2026-12-14):
agentclientprotocol.com `/protocol/v1/{overview,initialization,prompt-turn,tool-calls,session-setup,authentication}`,
`/protocol/v2/migration`, `/rfds/{message-id,token-usage,mcp-over-acp}`,
`/get-started/{agents,clients,registry}`, `/announcements/acp-v2-preview`;
`github.com/agentclientprotocol/{agent-client-protocol,registry,claude-agent-acp,codex-acp}`;
`cdn.agentclientprotocol.com/registry/v1/latest/registry.json` and its CI probe matrix
`.protocol-matrix/latest.md` (43 agents, generated 2026-12-13 — the single best health signal in this
report, because it is machine-run rather than marketing); Anthropic's
[code.claude.com CLI reference](https://code.claude.com/docs/en/cli-reference);
[opencode.ai/docs/acp](https://opencode.ai/docs/acp);
[developers.openai.com/codex/app-server](https://developers.openai.com/codex/app-server);
[zed.dev/docs/ai/external-agents](https://zed.dev/docs/ai/external-agents).

**Primary — local, at `6e34d5a7` in `../archimedes-per-space-harness`:**
`src-tauri/src/agent/acp/{client,discovery,handoff,manager,protocol,translate,usage}.rs`,
`src-tauri/src/agent/session/external/{mod,config}.rs`,
`src-tauri/src/commands/{acp,settings}.rs`, `src-tauri/src/config/settings_types.rs`,
`src-tauri/src/storage/db/external_harness.rs`, `src/components/settings/ExternalHarnessesPanel.tsx`,
`src/lib/usageLeft.ts`, `docs/decisions/{0022,0025,0125,0140,0143}-*.md`,
`docs/research/pi-rpc-replaces-acp.md`. Pinned dependency `fulcrum-harness 0.12.10` read from the local
cargo registry for `is_selectable` (`catalog.rs:107-113`), `WireApi::parse` (`wire.rs:48-56`), and
`DEFAULT_CONTEXT_WINDOW`.

**Measured, not quoted** — the two claims that settled the contested findings:
npm registry downloads for `pi-acp` (542,058/wk) and `@agentclientprotocol/claude-agent-acp`
(1,662,729/wk); npm `@earendil-works/pi-coding-agent@latest` → `version: 1.10.0`,
`dependencies` contains `@earendil-works/pi-mcp`.

**Credibility caveat:** the ACP directory at `agentclientprotocol.com/get-started/agents` is
community-PR-edited and uneven — 10+ rows give only "Project repository" with no invocation, i.e.
*claimed* but not *documented*. The registry matrix is the trustworthy layer. Third-party write-ups
(agentrq, harnessnotes, linkly) were used only for corroboration, and one widely-repeated claim
(`openai/codex#9085` closed as "not planned") appears **only** there and is therefore not relied on.

## Repairs made in this session

Both were chosen by the owner from the findings, and both are permitted by ADR 0140, which replaced
the append-only convention and states that `docs/decisions/` bodies are now rewritten in place with
numbers and filenames byte-identical.

1. **ADR 0143 §2 corrected.** It claimed enabled entries "contribute `Model` entries tagged
   `api: Some("acp")`". The code sets `api: Some("openai-completions")` (`discovery.rs:142`), and the
   ADR's version is not merely wrong but *harmful*: `WireApi::parse("acp")` returns `None`, so
   `is_selectable()` is false, and a reader who "fixed" the code to match would grey out every
   external-harness model with the note "unsupported wire" (`ModelPickerDialog.tsx:83`). The corrected
   text names the `acp://` `base_url` discrimination and why the field carries the routing fact.
2. **ADR 0143 Consequences extended** with two facts the ADR omitted: that adding a harness is
   configuration (with the usage-left exception), and the per-vendor contract-owner distinction that
   governs which CLI can safely use the seam — including this report's two rulings, linked.
3. **`AGENTS.md`'s opening posture line repaired.** It read "the desktop's own Rust runtime is the
   **only** Agent harness (a native session, ADR 0022)", citing 0022 as authority for banning external
   harnesses — stale since `aeb2ad04`, and actively misleading on precisely this question. Now reads
   "**default** Agent harness … external harnesses enter only as user-configured ACP processes (ADR 0143)".

**Not repaired, flagged instead:** `CONTEXT.md`'s **Agent harness** entry carries the *identical* stale
claim — "the desktop's own Rust runtime is the **only** harness (ADR 0022)". It was outside the two repairs the owner
selected, so it is recorded here rather than edited. It should be fixed alongside the next touch of
that glossary.

## Unresolved Contradictions

None outstanding. The two that arose during the run were both settled by measurement and are recorded
in §6 with the instrument that settled them.

## Gaps

**What this session did not establish:**

- **Nothing was run.** No harness was spawned, no adapter was executed, no ACP handshake was observed.
  Every adapter-behaviour claim is from reading source, docs, or registry metadata. The `auth_required`
  consequence (§7.1) is derived by tracing the code's error path, not observed at runtime.
- **Every `git log -S` pickaxe probe stalled and was killed at deadline**, including pathspec-bounded
  and blob-restricted variants — reproducing issue #157's own warning. So there is **no completeness
  claim** on "every commit that ever touched a Pi string". What was established cheaply instead:
  pathspec-bounded logs and `--stat`-bounded `git show` returned in seconds, and the pre-`0022` tree
  was read directly via `git ls-tree` / `git show <rev>:<path>`. A pickaxe probe that times out is not
  evidence of absence — this report makes no absence claim on that axis.
- **`pi-archimedes` is unreadable from this worktree.** Every statement about it is this repo's
  assertion about it, not inspection.
- **Pi 1.x RPC-surface drift is unmeasured.** The retired research doc's "33 commands / ~21 events"
  counts were taken at 0.87.1 and Pi is now 1.10.0; the doc itself warned the surface is
  "stable-but-unversioned" and to pin the version.
- **The usage-left indicator's real-world failure was not observed** — only its code path.
- **Windows and macOS behaviour of the probe is unverified**, per this repo's standing rule that
  neither local target proves the other's `cfg` arm.

**Next step.** Issue #157 is closed by the two rulings and needs no further work on harness
selection. The findings do point at work, and the honest sequencing is: **fix §7.1 (authentication) and
§7.2 (`clientCapabilities`) before onboarding any new harness**, because until then a harness that
needs login — 27 of the 43 registry agents — silently appears broken rather than unauthenticated, and
adding harnesses to a seam with those gaps multiplies a defect rather than a feature set. §7.3
(`auto_approve` selecting `allow_always`) is the one with a security shape and should not wait. Each
is a separate concern from this card; they were deliberately **not** filed here, by the owner's choice.