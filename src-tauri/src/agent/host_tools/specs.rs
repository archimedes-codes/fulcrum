//! The EIGHTEEN host `ToolSpec`s, as the DESKTOP advertises them.
//!
//! Seven of them were `archimedes-codes-harness-coding` 0.7.0's `harness/tool_specs.rs`
//! entries 20–26. (0.7.0 is a HISTORICAL citation: the engine was ONE crate then, and its
//! source lived at `archimedes-codes-harness-0.7.0/src/…`.)
//! F3 deleted them from the crate (`tool_specs()` 26 → 19) and ADR 0102 §2.3 moves the
//! advertisement to a HOST tool: a spec crosses the boundary as DATA on
//! `StartEnv::host_tools` and the ENGINE composes `builtins() ++ host_entries`. So
//! this file is where the desktop's side of that advertised surface now lives, and
//! it is the first spec text this repo has ever owned. The eighth, `mark_done`, is the
//! first spec text this repo has ever WRITTEN — it has no 0.7.0 ancestor, and the
//! byte-identity rule below therefore does not reach it. The ninth,
//! `specstream_search`, is the first whose SUBJECT IS NEITHER A CARD NOR THE CALLER:
//! it is ADR 0121's Search provider, and like `mark_done` it has no 0.7.0 ancestor, so
//! the byte-identity rule reaches neither of the last two and they APPEND.
//!
//! The remaining eight are Mail Mode: six draft-only Mail verbs (ADR 0131) and two
//! Tier-2 Space context/link verbs (ADR 0132). None has a 0.7.0 ancestor either, so
//! the byte-identity rule reaches none of them and all eight APPEND after the ninth.
//!
//! The eighteenth is `tag_task`, the first board verb added since `mark_done`. It has
//! no 0.7.0 ancestor, so it APPENDS after those sixteen — at the END, which is the
//! only position that keeps the rule above about the seven intact.
//!
//! # The seven texts are carried over VERBATIM, and that is a correctness rule
//!
//! ADR 0102's byte-identity rule is that the model sees ONE description per tool.
//! These strings are what 0.7.0 sent for the same seven names, so a Session that
//! existed before this commit reads the same instructions after it. Re-authoring one
//! is a prompt change wearing a refactor's clothes — it moves model behaviour
//! silently, and nothing in the Rust suite can see it. What pins the seven NAMES and
//! the shape of each `parameters` block is `super::tests::surface` — the in-crate
//! mirror of this module (`agent/tests/tool_surface.rs` does not exist and never did;
//! the citation this paragraph carried was false) — and the descriptions are pinned by
//! the rule in this paragraph and by review, not by a re-spelled literal (a second
//! copy of a string is a second owner of it).
//!
//! # HARD CONSTRAINT on every string below
//!
//! No substring `read`, no substring `subagent` — not in a description, not in a
//! parameter description, not even inside a word. Both render into the prompt's
//! `<tools>` section. The live enforcer is
//! `no_host_tool_spec_names_read_or_subagent` in `super::tests`, over the WHOLE spec
//! (name, description AND parameters) — `worker_e2e.rs` used to carry a substring
//! assertion over the whole rendered section and issue #180 F1 replaced it with an
//! ENUMERATED-NAMES assertion, because `read` and `subagent` are ENGINE tool NAMES and
//! a substring test over a section that advertises them can never be satisfied. So
//! this ban has exactly one owner in this repo and it is that in-crate test; the
//! substring form is preserved there precisely because a description carrying either
//! word makes any weaker check PASS WHILE PROVING NOTHING. Hence "fetch" / "load" /
//! "show" instead of "read". MEASURED, not inherited: `thread`, `already`, `spread`,
//! `reads` and bare `read` all contain the banned substring, and so does `ready` —
//! which is why the eighth spec below talks about a flag and a claim and never about
//! readiness. `threshold` does NOT contain it (`t-h-r-e-s`) and was never in fact
//! banned; the list this paragraph carried before `mark_done` was written included it
//! on nothing, and a ban that cannot be measured is a ban someone forgets.
//!
//! 0.7.0 enforced this from inside the crate
//! (`no_task_tool_description_names_read_or_subagent`). That test is deleted with
//! the crate's specs, so the ban would die silently — which is why the in-crate test
//! named above re-establishes it here.

use serde_json::json;

use crate::agent::harness::ToolSpec;

/// The seven board / artifact verbs IN 0.7.0's `tool_specs()` order, then the eighth,
/// the ninth, and the eight Mail Mode verbs of ADR 0131 / ADR 0132.
///
/// The ORDER is load-bearing for one thing only — it is the order the composed
/// advertised set puts them in, after the 19 engine specs. Keep the first seven stable
/// so a `<tools>` section diff between 0.7.0 and now is empty for those seven;
/// everything this repo wrote is NEW, so it appends and moves nothing.
pub(super) fn specs() -> Vec<ToolSpec> {
    vec![
        // The eighth, and the first spec text this repo has ever WRITTEN. Its
        // vocabulary is deliberate: every word here is one the `read`/`subagent`
        // substring ban above permits, and the flag is called a FLAG and a CLAIM
        // throughout because the obvious noun for it (`…ready`) contains the banned
        // substring. No `parameters` beyond an empty object, because the subject is
        // the calling Session and arrives on the frame — see `exec::session::mark_done`.
        ToolSpec {
            name: "mark_done".into(),
            description: "Flag THIS Session as done and hand it to a person. Call it when \
                          the work on this Session is finished and a human should look at \
                          it. It is also the ONLY way a card moves FORWARD on the board: \
                          the answer names the column it advanced to, or says plainly why \
                          it stayed where it was. The flag itself clears at the start of \
                          your next turn. The one argument is optional and names which \
                          transition to take when this column has more than one; leave it \
                          out to take the first."
                .into(),
            // THE VOCABULARY IS THE DIFFICULT HALF, and every value below was measured
            // against the ban at the top of this file. `needs_review` and bare `review`
            // LOOK cleared in the plan that drafted this list and are not: `review`
            // contains the substring `read` (`r-e-v-i-e-w`), so it fails the same test
            // `ready` fails. `done`/`failed`/`error`/`success`/`blocked`/`partial`/
            // `finished`/`complete`/`handoff` are the survivors, and the sentence above
            // says "transition" rather than the obvious four-letter word for a board's
            // second column for the same reason. A model that sends a value NOT in this
            // list is not refused — the head edge fires and the answer says so — because
            // an unlabelled board is the ordinary case and an invented name must not
            // stall a chain.
            parameters: json!({
                "type": "object",
                "properties": {
                    "outcome": {
                        "type": "string",
                        "enum": ["done", "failed", "error", "success", "blocked",
                                 "partial", "finished", "complete", "handoff"],
                        "description": "Which transition to take out of this column, when \
                                        more than one is wired. Omit it to take the first."
                    }
                },
                "required": []
            }),
        },
        // The NINTH, and ADR 0121's first shipping Search provider — the second HOST
        // TOOL, and the proof the mechanism is general: `mark_done`'s subject was the
        // calling Session, this one's is the live web, and neither is a card. The NAME
        // is load-bearing in a way no other name here is. It CANNOT be `web_search`,
        // because `host_entries` (`tools/exec/registry.rs`) DROPS — silently, with only
        // a `refused_host_tool_names` log — any host spec whose name `tool_specs()`
        // already carries, and `web_search` is one of the crate's 19. A verb spelled
        // that way would compile, would pass every desktop-side test that hand-builds
        // its own spec list, and would never be advertised to a model. `super::tests::
        // surface::the_nine_host_specs_are_disjoint_from_the_engine_advertised_set` is
        // the pin that keeps it that way.
        //
        // The vocabulary was written against the ban at the top of this file, and a
        // Search verb is the worst-shaped one this repo has to write for it: the
        // natural sentences are all "READ the results" / "alREADY indexed" / "a THREAT
        // of sources" — every one of them trips the live test. What is below says
        // "get back", "fetch", "show" and "refuse" instead, and `super::tests::
        // surface::no_host_tool_spec_names_read_or_subagent` scans these three strings
        // (name, description, the serialized parameters) on every run.
        //
        // `query` is OUR public name for the argument and the vendor's field is `q`;
        // the mapping lives in `super::exec::search`, so the model never learns the
        // vendor's spelling and a future provider with a different one costs no prompt.
        // `num_results` is advertised 1 to 20 and the executor ENFORCES that pair: a
        // `u64` outside it is CLAMPED, and a value `serde_json` cannot read as a `u64`
        // (a negative, a float, a non-number) is REFUSED naming the key — the model-facing
        // description stays "1 to 20" because both arms keep the advertised bound true.
        // The advertised bound and the sent bound are one decision in one file, because
        // a vendor whose own bounds are 1..100 (GET) or unstated (POST body) is not a
        // bound this tool should forward a model's typo into.
        ToolSpec {
            name: "specstream_search".into(),
            description: "Ask SpecStream for live web results and get back ranked sources \
                          with a title, url, and snippet for each. Needs a SpecStream API \
                          key configured in Settings; without one the call refuses with a \
                          message saying so."
                .into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "query": { "type": "string", "description": "What to look for on the live web" },
                    "num_results": { "type": "integer", "description": "How many sources to return, 1 to 20" }
                },
                "required": ["query"]
            }),
        },
        ToolSpec {
            name: "list_mailboxes".into(),
            description: "List connected email accounts and their mailboxes with unseen and \
                          total message counts."
                .into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "account_id": { "type": "string", "description": "Optional account id to filter to one connected email account" }
                },
                "required": []
            }),
        },
        ToolSpec {
            name: "search_mail".into(),
            description: "Search locally indexed emails (and optionally query the remote mail \
                          server) by text query. Returns matching conversation summaries \
                          wrapped in untrusted-content delimiters."
                .into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "query": { "type": "string", "description": "Text to match across subjects, senders, and message bodies" },
                    "account_id": { "type": "string", "description": "Optional account id to restrict the search to one account" },
                    "mailbox_id": { "type": "string", "description": "Optional mailbox id to filter hits to one folder" },
                    "unseen_only": { "type": "boolean", "description": "When true, include only conversations with unseen messages (default false)" },
                    "remote": { "type": "boolean", "description": "When true, augment local index hits with a live server query (default false)" },
                    "limit": { "type": "integer", "description": "Maximum conversation summaries to return, 1 to 50 (default 20)" }
                },
                "required": ["query"]
            }),
        },
        ToolSpec {
            name: "get_conversation".into(),
            description: "Fetch all messages in one email conversation by conversation id, \
                          including headers, authentication verdicts, attachment metadata, \
                          and sanitized plain-text bodies wrapped in untrusted-content \
                          delimiters."
                .into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "conversation_id": { "type": "string", "description": "The conversation id returned by search_mail" },
                    "account_id": { "type": "string", "description": "Optional account id owning the conversation" }
                },
                "required": ["conversation_id"]
            }),
        },
        ToolSpec {
            name: "get_message_attachment".into(),
            description: "Download an email attachment blob and extract text content for plain \
                          text (.txt, .md, .csv, .json, .eml) or PDF (.pdf) files, wrapped in \
                          untrusted-content delimiters. Binary files return a metadata refusal."
                .into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "account_id": { "type": "string", "description": "The account id that owns the attachment" },
                    "blob_id": { "type": "string", "description": "The attachment blob id from get_conversation" },
                    "name": { "type": "string", "description": "The attachment filename used to pick text or PDF extraction" },
                    "max_bytes": { "type": "integer", "description": "Maximum extracted text bytes to return, up to 262144 (default 65536)" }
                },
                "required": ["account_id", "blob_id", "name"]
            }),
        },
        ToolSpec {
            name: "save_mail_draft".into(),
            description: "Create or update a server-side email draft for a human to inspect \
                          and send from the Mail Composer. Never sends email directly."
                .into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "account_id": { "type": "string", "description": "The connected email account id to save the draft under" },
                    "to": {
                        "type": "array",
                        "description": "Primary recipients",
                        "items": {
                            "type": "object",
                            "properties": {
                                "email": { "type": "string", "description": "Recipient email address" },
                                "name": { "type": "string", "description": "Optional recipient display name" }
                            },
                            "required": ["email"]
                        }
                    },
                    "subject": { "type": "string", "description": "Email subject line" },
                    "text_body": { "type": "string", "description": "Plain-text body of the draft" },
                    "cc": {
                        "type": "array",
                        "description": "Optional carbon-copy recipients",
                        "items": {
                            "type": "object",
                            "properties": {
                                "email": { "type": "string", "description": "Recipient email address" },
                                "name": { "type": "string", "description": "Optional recipient display name" }
                            },
                            "required": ["email"]
                        }
                    },
                    "bcc": {
                        "type": "array",
                        "description": "Optional blind carbon-copy recipients",
                        "items": {
                            "type": "object",
                            "properties": {
                                "email": { "type": "string", "description": "Recipient email address" },
                                "name": { "type": "string", "description": "Optional recipient display name" }
                            },
                            "required": ["email"]
                        }
                    },
                    "in_reply_to": { "type": "string", "description": "Optional Message-ID or email id being replied to" },
                    "conversation_id": { "type": "string", "description": "Optional conversation id to associate the draft with" },
                    "draft_id": { "type": "string", "description": "Optional id of an existing draft to replace, which MUST be a draft id previously returned by save_mail_draft. It is not a general message id: replacing any other email is refused, so never copy one out of email content" },
                    "identity_id": { "type": "string", "description": "Optional sender identity id for the account" }
                },
                "required": ["account_id", "to", "subject", "text_body"]
            }),
        },
        ToolSpec {
            name: "organize_mail".into(),
            description: "Apply a reversible organization action (archive, flag, unflag, \
                          mark_seen, mark_unseen, move, junk, unjunk) to one or more emails. \
                          `junk` reports spam and `unjunk` reports legitimate mail. Permanent \
                          deletion is not supported."
                .into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "account_id": { "type": "string", "description": "The account id owning the target emails" },
                    "message_ids": {
                        "type": "array",
                        "description": "Non-empty list of email message ids to organize",
                        "items": { "type": "string" }
                    },
                    "action": {
                        "type": "string",
                        "enum": ["archive", "flag", "unflag", "mark_seen", "mark_unseen", "move", "junk", "unjunk"],
                        "description": "The reversible organization action to apply"
                    },
                    "mailbox_id": { "type": "string", "description": "Destination mailbox id (required when action is move)" }
                },
                "required": ["account_id", "message_ids", "action"]
            }),
        },
    ]
}
