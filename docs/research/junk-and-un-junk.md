---
status: current
last-verified: 2026-12-17
verified-by: local code reading (worktree `feature/junk-mail` @ `c701366`) + RFC 8620/8621 full-text + IANA registry + 4 JMAP client implementations
task: tsk_8fe2699c-1915-475f-aa49-4e880199299a
---

# Junk and un-junk: what the protocol permits, what precedent does, and what this repo forces

**The settled question.** Can Fulcrum junk a message and un-junk it over JMAP, what exactly
has to be written on the wire for each half, and what does the existing code force about
shape, state, and tests?

Everything below was measured in `/home/daniel/Coding/Archimedes/fulcrum-junk-mail`
(`feature/junk-mail` @ `c701366`) or quoted from a cited primary source. Claims marked
**VERIFIED** were read directly; **INFERENCE** is reasoning from verified facts;
**UNVERIFIED** is a belief in circulation with no first-party source behind it.

---

## Executive summary

The card's diagnosis is right and its six scope items are real, but **four of its factual
claims are wrong** and one of them changes the design:

1. **The `$junk` spec text is in RFC 8621 §4.1.1, not §4.3.** §4.3 is `Email/changes` and
   contains no junk text at all. Cite §4.1.1. (§4.1.1, "Metadata", p. 25-26.)
2. **`j` is not a free keyboard shortcut.** It is next-thread navigation, pinned by a test.
   The free keys are `n` and `u`, measured.
3. **The card's "`$junk`/`$notjunk` pair must be atomic" premise is not a spec
   requirement** — it is a client convention that three implementations share. The only
   atomicity guarantee that exists is generic per-record atomicity in RFC 8620 §5.3, which
   a single `Email/set` gets for free.
4. **Fastmail does not document keyword-based spam training at all.** Its own help docs say
   there is "no way to use our spam reporting system directly from a mail client" and
   describe move-based learning. Any claim that Fastmail trains on a `$junk` write is
   **UNVERIFIED** and must not go into the card as fact.

Two findings the card did not have, both load-bearing:

- **The un-junk destination is undetermined by spec AND unrecoverable locally.** No spec
  constrains it, no server records it, and Fulcrum destroys the pre-move mailbox set at the
  moment of the move (`service.rs:796`). Every implementation in the ecosystem guesses
  INBOX. This is the one real design decision in the feature.
- **`keywords` is already fetched** (`parse.rs:31`) and read by a two-line helper
  (`parse.rs:102`). `is_junk` is a one-line parse addition — the protocol side is nearly
  free. The cost is in the 13 construction sites and the migration, not the wire.

**Recommendation in one line:** one `Junk { junk: bool }` variant, wire patch
`mailboxIds/<junk>: true` + `keywords/$junk: true` + `keywords/$notjunk: null` in a single
`Email/set` (flat), un-junk mirroring it with INBOX as an explicit and *stated* guess,
`is_junk` parsed from `keywords["$junk"]` only, and the new-mail watermark fixed in the
same change or every spam arrival chimes.

---

## Findings

### Q1. What does the protocol actually require of a junk action?

**Both keywords are SHOULD, framed as training, and neither mentions a mailbox.**
RFC 8621 §4.1.1 (VERIFIED, `rfc8621.txt:1407-1413`):

> `"$junk"`: The Email is definitely spam. Clients SHOULD set this flag when users report
> spam to help train automated spam-detection systems.
>
> `"$notjunk"`: The Email is definitely not spam. Clients SHOULD set this flag when users
> indicate an Email is legitimate, to help train automated spam-detection systems.

RFC 8621 has **no errata** (VERIFIED via rfc-editor errata search). There is **zero** text
in the RFC linking `$junk` to the junk mailbox, instructing a client to clear `$junk` on
leaving it, or saying when to write `$notjunk`. The card's "why this is two capabilities"
argument — that a move alone leaves the filter untrained — is a **client-side belief, not a
spec position**. It is a defensible one (see Q4) but it should be argued as engineering,
not cited as RFC.

**Both keywords are IANA-registered, and the registry adds the one hard rule.** VERIFIED
against `iana.org/assignments/imap-jmap-keywords`: `$Junk` and `$NotJunk`, Type=BOTH,
Usage=COMMON, Scope=BOTH, reference "Alexey Melnikov", registered 2010-08-26. Note:

- They were registered in the **IMAP** registry, pre-JMAP. RFC 8621 §10.4 registers only
  `$draft`/`$seen`/`$flagged`/`$answered`/`$recent`.
- The registry names are **capitalised** (`$Junk`), while the RFC requires servers to
  return keywords lowercase. **VERIFIED**, `rfc8621.txt:1385-1386`: *"Because JSON is case
  sensitive, servers MUST return keywords in lowercase."* So a literal lowercase
  `$junk`/`$notjunk` write is correct and matches the RFC; the IANA capitalisation is a
  registry artifact. (INFERENCE on the write direction — the RFC sentence governs what
  servers *return*, not what clients *send*; every implementation found sends lowercase.)
- The registration template's normative note (VERIFIED, quoted by the researcher from both
  templates): *"$Junk and $NotJunk are mutually exclusive. If more than one of them is set
  for a message, the mail client MUST treat this as if neither of them is set and SHOULD
  remove both of them."* **This is the one MUST-grade rule the feature has**, and it is
  what makes the `keywords/$notjunk: null` in the junk patch and `keywords/$junk: null` in
  the un-junk patch load-bearing rather than decorative. Both templates also say the
  keyword is **advisory** and that systems "SHOULD NOT" take destructive action on it.

**`Mailbox.role` is a single string — Fulcrum's parsing is correct.** VERIFIED,
`rfc8621.txt:518-527`: `role: "String|null"`, and *"a Mailbox MUST only have a single role,
and there MUST NOT be two Mailboxes in the same account with the same role."* Two
consequences: at most one junk mailbox per account, and a mailbox can never be both Junk
and Inbox. But an **Email** can be in both (`mailboxIds` is a set), so "junk but still in
Inbox" is representable — which is exactly the state the Archive bug produced.

**The set floor matters for un-junk.** VERIFIED, `rfc8621.txt:1333-1334`: *"An Email in the
mail store MUST belong to one or more Mailboxes at all times (until it is destroyed)."* So
an un-junk that nulls the junk mailbox **must** join something, or it produces an invalid
state. This is why "un-junk = keyword only" is not viable as a full answer, and it is a
spec constraint the ecosystem's keyword-only clients (Q4) are quietly violating.

### Q2. What does precedent do?

Four real JMAP junk implementations were read at pinned SHAs, plus IMAP precedent. VERIFIED
unless marked.

| Client | Junk writes | Un-junk writes | Destination | Atomic? |
|---|---|---|---|---|
| `fastmail-cli` | move + `$junk` + clear `$notjunk` | move + `$notjunk` + clear `$junk` | role/name lookup "inbox" | one `Email/set` |
| `fastmail-mcp` | move + `$junk` + `$seen` | move + `$notjunk` + clear `$junk`, `$phishing` | param override, else role "inbox" | one `Email/set` |
| `stalwart-mcp` (single) | keyword, **then** move (2 reqs) | clear `$junk` only, then move | role "Inbox" | **no** |
| `stalwart-mcp` (bulk) | keyword + move | keyword + move | role Junk/Inbox | one `Email/set` |
| `thunderbird-jmap` (exp.) | `$junk`/`$notjunk` only | keyword only | n/a | one `Email/set` |
| TB-android JMAP | **nothing** | **nothing** | n/a | n/a |

The consensus patch shape, verbatim from `radiosilence/fastmail-cli`
(`d8dba42`, `src/jmap/lists.rs:413-428`, VERIFIED by direct fetch):

```rust
/// Junk, with the keywords mail clients use to tell the filter.
pub fn spam_patch(junk_id: &str) -> Value {
    json!({
        "mailboxIds": { (junk_id): true },
        "keywords/$junk": true,
        "keywords/$notjunk": null,
    })
}
```

**Three independent implementations converge on the triple** (move, set one keyword, clear
the other) in one `Email/set`. That is strong evidence for the *shape*. It is not evidence
for the *effect* — see Q3.

**Nobody records the pre-junk mailbox.** VERIFIED across all six. Un-junk destination is a
guess at INBOX in every case (fastmail-cli and stalwart-mcp hard-code a role lookup;
fastmail-mcp allows a caller override; Roundcube's is a config default of `'INBOX'`;
Thunderbird desktop's is the account root's Inbox-flagged folder, `nsMsgDBFolder.cpp`
`DetermineActionsForJunkChange`). The card's worry — "does un-junking move the message
back to Inbox, or back to wherever it was?" — has an answer the ecosystem already chose by
default, and the reason is that **nobody can do better** without persisting state Fulcrum
does not persist.

**A contradiction worth knowing.** Thunderbird's official blog claims un-junk "will return
to its original folder"; the code says root INBOX. The researcher found no code anywhere
implementing the blog's claim. Treat the blog as wrong rather than as an aspiration.

**Ecosystem absence is itself a finding.** Thunderbird mainline has no JMAP (roadmap says
2027); KMail has no JMAP; GNOME GOA is IMAP-only; `thunderbird-android`'s JMAP backend
maps only `$seen`/`$flagged`/`$draft`/`$answered`/`$forwarded` and `error()`s on anything
else — the largest JMAP-adjacent client writes **no** junk keyword. Neither of the two
public JMAP test suites tests `$junk` semantics. Fulcrum would not be following a crowd
here; it would be one of five.

### Q3. Does Fastmail actually train on the keyword? — the honest answer is: unknown

This is the finding most likely to be wrong in the card, so it is stated as absence.

**Fastmail's developer docs are entirely silent on junk.** VERIFIED: `fastmail.com/dev`
contains zero occurrences of junk, notjunk, spam-training, or any X-extension except
MaskedEmail. There is no documented JMAP method or property for spam training.

**Fastmail's help docs describe move-based learning and explicitly disclaim client
reporting.** VERIFIED quotes from `fastmail.com/help/receive/stopspam.html`:

> "When you archive a message or move it out of the Spam folder, the message will be learned
> as non-spam. When you move a message into the Spam folder, or delete it from the Spam
> folder, the message will be learned as spam."
>
> "(Please note that the above only applies to messages in the Fastmail web interface and/or
> Fastmail mobile app. If you're using a third-party app or client, please see the 'Report
> spam/non-spam on email clients' section below.)"
>
> "There's no way to use our spam reporting system directly from a mail client."

That last sentence is IMAP-era framing, and whether a JMAP `Email/set` keyword write is
consumed is **not addressed anywhere first-party**. The comments in the Fastmail-facing
clients ("so the filter learns it was wrong") are **author assertions, not documented
behaviour** — INFERENCE at best, and UNVERIFIED as to effect.

**What Fastmail does document about un-junk destination** (VERIFIED, same page and
`help/receive/rules.html`): the web UI's "Not spam" applies the user's rules if any match,
and *"If the message does not match any rules, it will be moved to your Inbox."* So
**INBOX is Fastmail's own default destination** — the ecosystem's guess agrees with the
provider's documented UI behaviour. That is the strongest available justification for
un-junk → INBOX, and it is about Fastmail's UI, not its JMAP surface.

**Practical consequence for the plan:** the *move* is the half with documented provider
effect; the *keywords* are the half that trains "in principle" per RFC 8621 and per the IANA
templates but has **no first-party confirmation for Fastmail**. Write both (the RFC SHOULD
and the mutual-exclusivity rule both point there, and it costs nothing extra inside one
patch), but do not let the card claim Fastmail trains on the keyword. If that claim matters
to the decision, it needs an empirical test against a real Fastmail account.

One server difference worth recording: **Stalwart** documents that *either* half alone
trains ("setting `$notjunk`, removing `$junk` or moving a message out of the Junk folder
trains it as ham", `stalw.art/docs/email/mail-model` — VERIFIED). So the triple is
defensive across servers, not specifically a Fastmail requirement.

### Q4. What does this repo force?

**The wire patch has exact precedent, including the keyword-unset idiom.** VERIFIED.
`mutate.rs:57-59` already emits `{"keywords/$seen": seen.then_some(true)}` and
`{"keywords/$flagged": …}` — the same flat keyword patch shape. `mutate.rs:407` already uses
`"keywords/$draft": null` inside `onSuccessUpdateEmail` to *remove* a keyword. So
`keywords/$junk: true` / `keywords/$junk: null` is settled syntax in this codebase.

**The flat-vs-nested rule is not optional and a mock cannot catch it.** VERIFIED, the
comment block at `mutate.rs:77-95`: the nested `{"mailboxIds": {…}}` form takes the set as
its COMPLETE value, a `null` member inside it "is not patch syntax and is rejected", and
Fastmail refused the previous revision with `invalidProperties`. A junk patch that adds
`keywords/` entries must stay flat for the same reason, and the existing test asserts the
absence of nesting precisely because *"the server, not the client, refuses"*.

**`keywords` is already on the wire — the parse side is one line.** VERIFIED:
`parse.rs:31` lists `"keywords"` in `email_properties()`, and `parse.rs:102-104` is

```rust
fn keyword(v: &Value, k: &str) -> bool {
    v["keywords"][k].as_bool().unwrap_or(false)
}
```

with `is_seen`/`is_flagged`/`is_draft` read from it at `parse.rs:210-212`. So
`is_junk: keyword(v, "$junk")` is the whole protocol-side change. `$notjunk` appears
**nowhere** in the repo (VERIFIED: `grep -rni notjunk src-tauri/ src/` → 0 hits) and is not
needed for `is_junk` at all — it is a write-side training signal, not local state.

**The local mirror is not authoritative, and that is the bug class.** VERIFIED,
`mutate.rs:63-71`: the server's copy won on the next delta because the mirror disagreed.
`apply_mutation_locally` (`service.rs:786`) runs *after* `provider.apply_mutations` and
`?`-propagates, so a failed remote write leaves the mirror untouched — that direction is
already safe. The unsafe direction is a wire patch the mirror does not mirror: the next
delta overwrites it. `upsert_message_tx` ends in `ON CONFLICT … DO UPDATE SET …
mailbox_ids_json = excluded.mailbox_ids_json` with no merge and no COALESCE (VERIFIED,
`db/messages.rs:470,484-486`), and the delta path re-fetches full properties for every
created/updated change (`jmap/sync.rs:337-342`). **A local-only junk write does not
survive.** Confirmed against a test that pins later-write-wins (`db/tests/mod.rs:602-627`).

**`is_junk` migration has a pattern, and the bool case is new ground.** VERIFIED: three
`ensure_*_column` helpers exist (`db/mod.rs:277,297,326`), all idempotent via a
`PRAGMA table_info` guard, all relying on a column `DEFAULT` rather than backfilling.
`is_junk INTEGER NOT NULL DEFAULT 0` has no precedent among the three (they add nullable
TEXT or `TEXT NOT NULL DEFAULT '[]'`), but the reason a `NOT NULL DEFAULT 0` was *rejected*
for the watermark column — 0 is a meaningful value there (`db/mod.rs:265-276`) — does not
apply here, since 0 = "not junk" is exactly right. The legacy-database test pattern to copy
is `db/tests/mod.rs:832-877`.

**The compile-break surface is 13 sites plus 2 runtime breaks.** VERIFIED: `MailMessage`
literals at 7 sites (2 production: `db/rows.rs:120`, `sync.rs:683`), `RawMailMessage` at 8
(1 production: `jmap/parse.rs:187`), and **two JSON string literals** that deserialize into
`MailMessage` with no `#[serde(default)]` on any state field — `ai_actions.rs:581` and
`:717`. Those two fail at **runtime**, not compile time. On the TS side, `mailTypes.ts:87`
mirrors `MailMessage` with no compile-time pin, and ~10 test files hand-write full
object literals.

**`apply_mutation_locally` is the function; the comment names a function that does not
exist.** VERIFIED: `mutate.rs:69` refers to "`service.rs`'s `apply_local_mutation`"; the
real name is `apply_mutation_locally` (`service.rs:786`). A stale name inside the very
comment that explains the drift — worth fixing while touching it.

**A real behavioural hole the card did not name: every spam arrival will chime.** VERIFIED
in two layers. The Rust desktop notification already excludes junk correctly —
`notify_new_inbox_messages` (`sync.rs:575-583`) requires membership in the inbox set, and a
message in Junk is not in Inbox. But the **watermark count is mailbox-agnostic**
(`db/accounts.rs:372-374`): `SELECT COUNT(*) FROM mail_messages WHERE account_id = ?1 AND
received_at > ?2`, with no mailbox, role or keyword predicate. That count drives the
`mail:new-mail` event the renderer chimes on. Bootstrap also does not exclude the junk
mailbox (`jmap/sync.rs:240-247` walks all mailboxes inside `sync_days`). So: **junk-sync
without a watermark fix means the alert sound fires on spam.** This belongs in scope.

**The role column has three case conventions.** VERIFIED: `lower(COALESCE(role,'')) =
'inbox'` (`db/messages.rs:388`), `eq_ignore_ascii_case("inbox")` (`sync.rs:298`), and
`mb.role.as_deref() == Some(role)` (`service.rs:791`) — the last case-**sensitive**. A junk
role lookup should reuse the `inbox_mailbox_ids` shape rather than become a fourth.

**The sidebar already renders junk, and nothing filters it.** VERIFIED: `ROLE_ORDER.junk =
4` and the `junk`/`spam` → `ShieldAlert` arm exist (`MailSidebar.tsx:59-66,78-80`), there is
no `.filter()` over mailboxes, and `selectMailbox` fetches with no junk exclusion. Minor
inconsistency: `ROLE_ORDER` omits `spam` while the icon map handles it, so a `spam`-role
mailbox sorts after Trash via `?? 50`.

---

## Answers to the card's open questions

**One `Junk { junk: bool }` or two variants?** → **One, `Junk { junk: bool }`.** The bool
form matches `MarkSeen`/`SetFlagged` (`types.rs:252-257`), and — decisively — the wire patch
is a *mirror* of itself: junk sets `$junk` and nulls `$notjunk`; un-junk nulls `$junk` and
sets `$notjunk`. One variant with a bool expresses that as one match arm with a symmetric
patch, which is where the mutual-exclusivity rule can be kept in one place. Two variants
invite two patches that drift. `organize_mail` then maps `junk`/`unjunk` onto the same
variant the way `mark_seen`/`mark_unseen` already do.

**Does un-junk move back to Inbox or wherever it was?** → **INBOX, explicitly, as a stated
guess.** This is forced three ways: RFC 8621 §4.1.1 requires ≥1 mailbox membership so the
junk member cannot simply be nulled; no server mechanism records the prior mailbox; and
Fulcrum destroys the pre-move set locally at `service.rs:796`. Every implementation in the
ecosystem guesses INBOX, and Fastmail's own documented UI behaviour puts un-spammed mail in
Inbox. **The code must say it is a guess** — that is the difference between a documented
convention and a bug report. Persisting the pre-junk mailbox is a separate feature (a new
column or table) and should not be smuggled in here.

**Should the junk mailbox be excluded from bootstrap / the new-mail path?** → **The Rust
notification already excludes it for free; the watermark does not and must be fixed.** See
Q4. Treat this as in-scope, not optional: shipping a junk-syncing UI without it turns every
spam arrival into a notification.

**Keyboard shortcut?** → **`n` (junk) and optionally `u` (un-junk).** The card's implied `j`
is taken — `MailThreadList.tsx:129` binds `j`/`k` to next/previous thread, and
`MailWorkspace.test.tsx:577,587` pins it. Measured free bare keys across all of `src/`:
`a b d f* g h i l m n o p q t u v w x y z` where `*` is only bound with a modifier. `n` and
`u` are the only pair that reads as a natural toggle.

**Fallback with no junk-role mailbox?** → **Refuse, matching Archive.** `role_id` already
returns `MailError::NotFound("{role} mailbox")` (`mutate.rs:41-46`), and the existing
Archive test's doc comment states "A provider with NO archive mailbox is a refusal". A
keyword-only write is *not* a sufficient fallback: RFC 8621's ≥1-mailbox rule means un-junk
without a destination is invalid, and the documented-effect half (Q3) is the move.

---

## Corrections to the card

| Card claim | Verdict | Evidence |
|---|---|---|
| "`$junk`/`$notjunk` are registered in RFC 8621 §4.3" | **WRONG SECTION** | §4.3 is `Email/changes` (`rfc8621.txt:2494`). The text is §4.1.1 (`:1407-1413`). |
| "`MailMutation` has five variants" | ✅ confirmed | `types.rs:251-264` |
| "`grep -rn '\$junk\|\$notjunk'` returns nothing" | ✅ confirmed | 0 hits in `src-tauri/` + `src/` |
| "`mail_messages` has is_seen/is_flagged/is_draft, no junk column" | ✅ confirmed | `db/mod.rs:108-110` |
| "`mailbox_ids` stored as a set, so pre-move is unrecoverable" | ✅ confirmed, imprecise wording | Stored as a JSON **array** (`mailbox_ids_json`, `db/mod.rs:95`), read as a set via `json_each`; pre-move value retained nowhere |
| "`roles()` resolves role → mailboxId" | ✅ confirmed | `mutate.rs:20-39` |
| "Archive/Trash use a flat patch" | ✅ confirmed | `mutate.rs:96-126` |
| Keyboard: what key? (implying `j` free) | **`j` IS TAKEN** | `MailThreadList.tsx:129`; test at `MailWorkspace.test.tsx:587` |
| "the pair has to be atomic" | **NOT A SPEC RULE** | Only generic per-record atomicity exists (RFC 8620 §5.3, `:1947-1952`); coupling of keyword + move is unspecced |
| "the keyword is what trains the filter" | **UNVERIFIED for Fastmail** | Fastmail docs silent; help docs describe move-based learning only |
| `apply_local_mutation` (name) | **STALE** | Real name `apply_mutation_locally` (`service.rs:786`); the stale name lives in `mutate.rs:69` |

A further correction to the *test* lore, since the plan will cite it. The comment at
`mutate/tests/mod.rs:714` says `.expect()` "is never verified anywhere in this tree (there
is no `verify()` call)". **The stated cause is false**: wiremock 0.6.5 verifies at
`MockServer` drop — VERIFIED directly against the vendored crate at
`~/.cargo/registry/src/*/wiremock-0.6.5/src/mock_server/exposed_server.rs:489-495`
(`fn drop(&mut self) { futures::executor::block_on(self.verify()); }`). The *conclusion*
still holds, but for a different reason, and the plan should restate it as: **`.expect(N)`
does fire at drop, but it only proves a request matched some pattern — it cannot
distinguish "joined junk" from "joined junk and left Inbox alone", so the payload must be
read.** Restating the wrong cause will send the next engineer looking for a missing
`verify()`.

Also worth knowing before copying it: `archive_without_an_inbox_role_still_joins_the_archive_mailbox`
(`mutate/tests/mod.rs:766-787`) **asserts nothing about the payload** — no `assert!`, no
`received_requests()`, and its only live assertion is the trailing `.unwrap()`. It pins
"does not error", not "joins archive alone". The card proposes mirroring it for the
no-junk-mailbox case; **mirror the other test instead** (`:687-761`), which reads
`received_requests()` and asserts on the body.

---

## Evidence

**Local, verified by direct reading** in `feature/junk-mail` @ `c701366`:
`src-tauri/src/mail/types.rs` · `jmap/mutate.rs` · `jmap/mutate/tests/mod.rs` ·
`jmap/parse.rs` · `jmap/sync.rs` · `jmap/mock_server.rs` · `mail/service.rs` ·
`mail/db/mod.rs` · `mail/db/rows.rs` · `mail/db/messages.rs` · `mail/db/accounts.rs` ·
`mail/db/threads.rs` · `mail/ai_actions.rs` · `agent/host_tools/specs.rs` ·
`agent/host_tools/exec/mail.rs` · `agent/host_tools/tests/{surface,mail}.rs` ·
`agent/session/mail_session.rs` · `src/components/mail/{MailSidebar,MailThreadList,MailReadingPane}.tsx` ·
`src/components/settings/EmailSection.tsx` · `src/store/mailOptimistic.ts` ·
`src/lib/tauri/mailTypes.ts`

**Primary sources:** RFC 8621 full text (`rfc-editor.org/rfc/rfc8621.txt`, cited by line) ·
RFC 8620 full text (`rfc8620.txt:1947-1952`) · IANA "IMAP and JMAP Keywords" registry ·
`fastmail.com/dev` · `fastmail.com/help/receive/stopspam.html` ·
`fastmail.com/help/receive/rules.html`

**Precedent, read at pinned SHAs:** `radiosilence/fastmail-cli@d8dba42` (`src/jmap/lists.rs`,
re-fetched directly for this report) · `shellguard/fastmail-mcp@a3086c5` (`tools_workflow.go`) ·
`webpatser/stalwart-mcp@abd76fc` · `Kaan88/thunderbird-jmap@9a64b21` (experimental,
self-described "not yet compiled") · `thunderbird/thunderbird-android@e1daa8dc` ·
Thunderbird `nsMsgDBFolder.cpp` · `roundcube/roundcubemail` `plugins/markasjunk`

**Credibility notes.** The strongest evidence in this report is the RFC/IANA text and the
`fastmail-cli` patch, both quoted verbatim from a primary source. The weakest link is Q3:
every claim that Fastmail's server *acts* on a keyword write rests on client author comments,
and is marked UNVERIFIED throughout.

---

## Unresolved contradictions

1. **Thunderbird's blog vs its code.** The blog says un-junk returns mail "to its original
   folder"; `DetermineActionsForJunkChange` moves to root INBOX. No implementation of the
   blog's claim was found. Resolution: trust the code. The blog may describe a path not
   located, or be simply wrong.
2. **The `mutate/tests/mod.rs:714` comment's stated cause** (no `verify()` call) contradicts
   the wiremock crate source (drop-time `verify()`). The conclusion survives; the reason
   does not. Restate rather than propagate.
3. **`AGENTS.md` and `specs.rs:51-52` list `odd` as a measured substring trap. It is not** —
   `odd` does not contain `read`. VERIFIED by inspection, and the same file already
   self-corrects the record for `threshold` (`specs.rs:53-56`). The real traps are
   `thread`, `already`, `spread`, `ready`, `reads`, `unread` — all containing `read`.

---

## Gaps

- **Whether Fastmail trains on a JMAP keyword write is untested.** The single highest-value
  remaining investigation, and it needs a live Fastmail account: write `keywords/$junk` via
  `Email/set` with no mailbox move, wait, and see whether the message is reclassified. Until
  then the keyword half of the patch is justified by RFC 8621's SHOULD and the IANA
  mutual-exclusivity rule — not by measured provider behaviour.
- **Fastmail's `maxMailboxesPerEmail`** is unknown (no documented value). It does not block
  the design — un-junk joins INBOX while leaving nothing else — but it bounds how many
  mailboxes a junked message may accumulate.
- **The `is_junk` field's interaction with `MailThreadSummary` is undecided.** A thread-level
  junk badge needs a new column on `mail_threads` and a new line in
  `rebuild_thread_summary_tx` (`db/threads.rs:203`); a message-level flag does not. The card
  does not say which it wants, and the two have different migration costs.
- **Whether `MailPreviewAction::Junk` should be user-configurable at all.** `previewActions`
  is consumed by **`MailThreadList` only** — `MailReadingPane` has zero references
  (VERIFIED), and its four buttons are unconditional. So a preview action yields a
  hover-bar icon in the list and nothing in the reading pane. If a visible junk button in
  the reading pane is wanted, that is a separate unconditional edit.
- **A fallthrough footgun exists today.** `MailThreadList.tsx:489-505` renders **unconditionally
  Trash** for any action it does not recognise, so a partially-rolled-out `junk` value would
  silently render a destructive Trash button. Any plan touching that block must convert the
  fallthrough to an explicit match.

**Next step.** Plan this from the report — start with the three decisions the card left open
and this report settles (`Junk { junk: bool }`, un-junk → INBOX as a stated guess, shortcut
`n`), then the scope addition the card is missing (the new-mail watermark), then the
corrections (RFC §4.1.1, the test to copy, the stale function name). Specify owns the
numbered task order.