---
status: accepted
date: 2026-09-26
superseded-by:
---

# Trusted Space: trust is enforced desktop-side, not in the gate

> ## Superseded by the coding-workspace deletion
>
> Trusted Space is gone: `db.upsert_space` has zero production call sites, the `spaces` table is not created, and no `trusted_space` accessor survives outside tests. What survives of the idea is narrower and lives elsewhere — the per-Session permission gate and the Beyond-boundary policy still decide, and `Settings` still carries a per-tool allowlist. Read this as the ruling that made trust a SUPPRESSOR of prompts and never a widener, which is the half worth keeping.
>
> Stamped rather than deleted: this ADR's slug is cited, and ADR 0140's rule is that the
> archive is condensed in place with every slug preserved. Its `status:` stays `accepted` —
> the decision was never reversed, the SYSTEM it decided about is gone.

A **Trusted Space** is a Space whose Sessions skip the Permission prompt for the gated tools (`bash`/`edit`/`write`): the desktop auto-approves them. Enforcement is **desktop-side** — on a `Confirm` request the desktop looks up the session's Space (by canonical `cwd`) and, when trusted, responds `confirmed: true` immediately without emitting a prompt; the bundled gate extension (`gate.ts`) is **unchanged**. `sudo_exec` (the desktop's own confirm + password modal) and `ask` (a `Select` request, not a `Confirm`) are unaffected by trust. Trust is stored per-Space (a `trusted` flag on the `spaces` row), defaults to off, is fail-closed (no Space row = untrusted), takes effect immediately (per-request lookup — no session restart), and Subagent Sessions inherit it through the same `handle_extension_ui_request` path.

**Trust suppresses a prompt the policy would raise, and is not the only thing standing between the agent and the machine.** This ADR was written while the gated tools always prompted. That premise no longer holds, and it is the one clause of the original text that moved (ADR 0030, 2026-10-07): file access became a per-direction policy (`reads` / `writes` / `shell` in `settings.json`), and all three **default to `Allow`** ("Don't ask me"), so out of the box no Space — trusted or not — gets a prompt for `bash`/`edit`/`write`. Trust's job is unchanged (suppress the prompt, never widen a deny); what changed is that a prompt now exists only when the relevant direction's policy is `Ask`. The untrusted-Space prompt this ADR establishes is therefore **opt-in**: set `shell` and `writes` to `Ask` and everything described below behaves exactly as it did. Read "skips the prompt" as "suppresses a prompt the policy would raise", not as "is the only thing standing between the agent and the machine".

**Considered Options**

- **Spawn-time gate bypass** (omit `-e` / an env var such as `PI_FULCRUM_GATE=off`): rejected — it would take effect for *new* Sessions only (a mid-session toggle silently not working), the gate would carry a second code path, and "who decides permissions" would have two answers.
- **A per-Session flag**: rejected — trust would die with the session. The user's trust decision is about the *folder* (the Space), not a conversation.
- **A Config option advertised over RPC**: rejected — trust is a desktop concept, not an agent concept; the agent has no business knowing about it (the agent is the source of truth for config options; this is the desktop's source of truth).

**Consequences**

- The desktop is the **sole decider of permissions**; the gate is a pure requester. Future permission policies (allowlists, per-tool rules) belong desktop-side, not in `gate.ts`.
- The `Confirm` request type is the gate's by invariant (`ask` emits `Select`, `sudo_exec` is a desktop modal) — trust cannot accidentally suppress `ask` answers or `sudo_exec` confirms.
- Auto-approved calls emit **no `permission-request` event** — the transcript shows the tool call and its result as usual, with no prompt; the user's visibility into "what is auto-approved" is the trust flag on the Space itself.

Condensed to one current statement under ADR 0140 (2026-12-11); its amendment stack is absorbed here. What falls is this ADR's premise that a prompt is always there to suppress, which ADR 0030 removed. What STANDS untouched: trust is stored per-Space and defaults to off; enforcement is fail-closed; the decision is desktop-side and `gate.ts` is unchanged; `sudo_exec` and `ask` are unaffected by trust; Subagent Sessions inherit through `handle_extension_ui_request`; and all three Considered Options' rejections stand.