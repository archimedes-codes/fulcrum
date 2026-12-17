---
status: accepted
date: 2026-12-03
superseded-by:
---

# Agent mail host tools are strictly draft-only — sending email is exclusively a human-triggered IPC command

> ⚠ **This number is shared with another ADR.** A second ADR carries the same number, and
> a bare "ADR 0131" citation cannot tell them apart — **cite the slug, not the number**.
> The files were NOT renumbered: 30 bare citations point at 0131 across the repo, and
> moving one would leave every one of them resolving to the WRONG decision, which is a
> silent mis-direction and worse than an ambiguous one.
>
> The other one is the accent is not a text colour (`0131-the-accent-is-not-a-text-colour.md`).

The Agent's mail **Host tool** surface (`list_mailboxes`, `search_mail`, `get_conversation`, `get_message_attachment`, `save_mail_draft`, `organize_mail`, `list_spaces_context`, `link_mail_to_space`) deliberately provides **no `send_mail` or `submit_draft` tool**. The Agent may inspect mail, run reversible inbox triage (`organize_mail`: archive, flag, move, mark seen), link threads to **Space**s, and create or update a server draft via `save_mail_draft` (emitting `mail:draft-ready` so the **Client** surfaces the draft in the Composer). Actually submitting an email (`submit_mail_draft`) exists **exclusively** as a human-triggered Tauri IPC command backed by the crash-safe SQLite Outbox (`mail_outbox`) with a configurable Undo Send window.

## Why draft-only by construction

1. **Irreversible external side effect under prompt-injection threat.** Every incoming email body and attachment is untrusted third-party input. Even though mail host tools wrap fetched content in `<untrusted_email_content>` delimiters and instruct the model to treat email text as data, prompt-injection compliance is probabilistic. Removing the send verb from the tool registry makes autonomous email exfiltration or impersonation structurally impossible.
2. **Host tools sit outside `POLICIED_TOOLS` and are reachable from `codemode`.** As recorded in ADR 0127, Fulcrum' `POLICIED_TOOLS` permission layer gates only the seven filesystem/shell **Engine tool**s; **Host tool**s have no `FilePolicy` gate and are automatically callable from QuickJS `codemode` scripts. Exposing a `send_mail` host tool would widen the blast radius of both direct tool calls and scripted calls.
3. **Human-in-the-loop matches the real workflow.** Reviewing recipients, identity/alias, subject, and tone in the Composer before clicking Send (with Undo Send as a second safety net) preserves full user authority without sacrificing the Agent's ability to research context and prepare complete replies.
4. **Host-tool naming invariant.** All mail host tool names, descriptions, and serialized parameter schemas obey `src-tauri/src/agent/host_tools/specs.rs`'s substring ban on `read` and `subagent` — hence `get_conversation` (not `read_thread`) and `unseen_only` (not `unread_only`).

## Considered Options

- **Expose `send_mail` behind an interactive confirmation gate (`ask` / modal confirm)**: rejected — Host tools currently bypass `POLICIED_TOOLS` and are callable from `codemode`; confirmation fatigue on untrusted email inputs is strictly weaker than omitting the verb altogether, and `save_mail_draft` → Composer already provides a native, inspectable review surface with full editing and Undo Send.
- **Make Agent mail tools strictly read-only (no `save_mail_draft` or `organize_mail`)**: rejected — drafting replies and reversible inbox organization (archive, flag, move, mark seen) are high-value workflows whose effects are completely reversible and do not transmit data outside the user's account.

## Consequences

- Every email sent from Fulcrum requires an explicit human action in the Composer UI, queued through `mail_outbox` with the configured `undo_send_secs` delay (default 8 seconds).
- Agent-created drafts land as real provider drafts (via `MailProvider::save_draft`) and notify the UI via `mail:draft-ready` so the user can inspect, edit, discard, or send them.
- Any future proposal to allow autonomous or scheduled Agent sending must be preceded by a new ADR and first-class policy-engine support for **Host tool**s.
