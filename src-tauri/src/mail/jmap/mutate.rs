//! Write-side JMAP operations: mutations, drafts, and submission.

use std::collections::HashMap;

use serde_json::{json, Map, Value};

use super::client::{method, response_args, JmapClient, CORE, MAIL, SUBMISSION};
use crate::mail::error::MailError;
use crate::mail::types::{DraftInput, EmailAddress, MailMutation, SavedDraft};

fn addr_json(a: &[EmailAddress]) -> Value {
    json!(a
        .iter()
        .map(|x| json!({"name": x.name, "email": x.email}))
        .collect::<Vec<_>>())
}

impl JmapClient {
    /// `role -> mailboxId` for every mailbox that has a role.
    pub(super) async fn roles(&self) -> Result<HashMap<String, String>, MailError> {
        let args =
            json!({"accountId": self.account_id()?, "ids": null, "properties": ["id", "role"]});
        let r = self
            .mail_call(vec![method("Mailbox/get", args, "c0")])
            .await?;
        let list = response_args(&r, "c0")?["list"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        Ok(list
            .iter()
            .filter_map(|m| {
                Some((
                    m["role"].as_str()?.to_string(),
                    m["id"].as_str()?.to_string(),
                ))
            })
            .collect())
    }

    fn role_id(roles: &HashMap<String, String>, role: &str) -> Result<String, MailError> {
        roles
            .get(role)
            .cloned()
            .ok_or_else(|| MailError::NotFound(format!("{role} mailbox")))
    }

    pub async fn apply_mutations(
        &self,
        email_ids: &[String],
        mutation: &MailMutation,
    ) -> Result<(), MailError> {
        if email_ids.is_empty() {
            return Ok(());
        }
        let patch: Value = match mutation {
            MailMutation::MarkSeen { seen } => json!({"keywords/$seen": seen.then_some(true)}),
            MailMutation::SetFlagged { flagged } => {
                json!({"keywords/$flagged": flagged.then_some(true)})
            }
            MailMutation::MoveToMailbox { mailbox_id } => json!({"mailboxIds": {mailbox_id: true}}),
            // ARCHIVE / TRASH ARE A SET DIFFERENCE, NOT A SET ASSIGNMENT.
            //
            // `mailboxIds` is a JMAP SET: `{archive: true}` ADDS the archive
            // mailbox and leaves every other member untouched. Archiving used to
            // send exactly that, so the message stayed in INBOX on the server —
            // and because the next sync re-reads the server's membership, the
            // thread snapped back into the Inbox list. The local `mail.db`
            // write beside it (`service.rs`'s `apply_mutation_locally`) REPLACED
            // `mailbox_ids` with `[archive]`, so the two disagreed and the
            // server's copy won on the next delta.
            //
            // A set member is REMOVED by setting it to `null` (RFC 8621 §5.1:
            // "a null value indicates the property should be unset" and, for a
            // set, that the member is removed). So the patch has to name the
            // mailbox being LEFT for `null` as well as the one being joined.
            // ARCHIVE / TRASH ARE A PATCH, AND A PATCH IS FLAT — NOT NESTED.
            //
            // JMAP has two ways to update a set and they CANNOT be mixed in one
            // object (RFC 8620 §5.1):
            //
            //   whole property:  {"mailboxIds": {"mb-a": true}}
            //   patch entries:   {"mailboxIds/mb-a": true, "mailboxIds/mb-i": null}
            //
            // The nested form takes the set as its COMPLETE value, so every
            // member is added and the absent ones are removed; a `null` member
            // inside it is not patch syntax and is rejected. The previous
            // revision of this fix sent exactly that — `{"mailboxIds":
            // {"mb-a": true, "mb-i": null}}` — and Fastmail refused it with
            // `invalidProperties` on `mailboxIds/P-F`. The patch form is the only
            // one that can both join and leave in a single update.
            //
            // `roles()` yields `role -> mailboxId`; the flat keys are built from
            // it, with `mailboxIds/` prefixed and the value `true` to join or
            // `null` to leave.
            MailMutation::Archive => {
                let roles = self.roles().await?;
                let mut patch = serde_json::Map::new();
                patch.insert(
                    format!("mailboxIds/{}", Self::role_id(&roles, "archive")?),
                    Value::Bool(true),
                );
                // Leaving INBOX is the whole point of archiving. It is skipped
                // when the provider reports no `inbox` role rather than guessed
                // at: a patch naming a mailbox the message is not in is not an
                // error, but a patch naming a mailbox that does not exist is.
                if let Some(inbox) = roles.get("inbox") {
                    patch.insert(format!("mailboxIds/{inbox}"), Value::Null);
                }
                json!(patch)
            }
            MailMutation::Trash => {
                let roles = self.roles().await?;
                let mut patch = serde_json::Map::new();
                patch.insert(
                    format!("mailboxIds/{}", Self::role_id(&roles, "trash")?),
                    Value::Bool(true),
                );
                // Trash is the one action where leaving INBOX is not
                // best-effort: a message still sitting in Inbox after "Delete" is
                // a message the user believes is gone.
                if let Some(inbox) = roles.get("inbox") {
                    patch.insert(format!("mailboxIds/{inbox}"), Value::Null);
                }
                json!(patch)
            }
            MailMutation::RestoreToInbox => {
                let roles = self.roles().await?;
                let mut patch = serde_json::Map::new();
                patch.insert(
                    format!("mailboxIds/{}", Self::role_id(&roles, "inbox")?),
                    Value::Bool(true),
                );
                if let Some(archive) = roles.get("archive") {
                    patch.insert(format!("mailboxIds/{archive}"), Value::Null);
                }
                if let Some(trash) = roles.get("trash") {
                    patch.insert(format!("mailboxIds/{trash}"), Value::Null);
                }
                json!(patch)
            }
            MailMutation::Junk { junk } => {
                let roles = self.roles().await?;
                let junk_id = Self::role_id(&roles, "junk")?;
                // LOWERCASE, ON PURPOSE — DO NOT "CORRECT" TO THE REGISTRY'S
                // CASING. The IANA `imap-jmap-keywords` registry capitalises
                // `$Junk`/`$NotJunk`, but RFC 8621 §4.1.1 requires servers to
                // return keywords lowercase, and JSON object keys are case
                // sensitive — so the wire spelling is the lowercase one. The pin
                // `parse_email_reads_the_junk_keyword_lowercase_as_the_wire_sends_it`
                // (in `jmap/parse.rs` tests) guards the read side; this is the
                // write side's half of the same casing rule.
                let (set_kw, clear_kw) = if *junk {
                    ("$junk", "$notjunk")
                } else {
                    ("$notjunk", "$junk")
                };
                let mut patch = serde_json::Map::new();
                // THE MAILBOX HALF IS SYMMETRIC WITH THE KEYWORD HALF, AND BOTH
                // DIRECTIONS HAVE TO LEAVE SOMETHING. An earlier draft of this arm
                // inserted the junk membership unconditionally and only ever LEFT
                // it on the junk side, so un-junking joined INBOX while keeping
                // Junk — the message sat in both mailboxes forever and still
                // rendered in the Junk folder, while the local mirror at
                // `service.rs` dropped Junk. That is exactly the wire/mirror
                // disagreement the Archive comment above records, reintroduced on
                // the one action whose whole point is leaving a mailbox.
                patch.insert(
                    format!("mailboxIds/{junk_id}"),
                    if *junk {
                        Value::Bool(true)
                    } else {
                        Value::Null
                    },
                );
                patch.insert(format!("keywords/{set_kw}"), Value::Bool(true));
                patch.insert(format!("keywords/{clear_kw}"), Value::Null);
                if *junk {
                    // Leaving INBOX is what stops the thread from reappearing there.
                    if let Some(inbox) = roles.get("inbox") {
                        patch.insert(format!("mailboxIds/{inbox}"), Value::Null);
                    }
                } else if let Some(inbox) = roles.get("inbox") {
                    // UN-JUNK'S DESTINATION IS A GUESS, AND SAYING SO IS THE POINT.
                    // No server mechanism records the mailbox the message was in
                    // before, and no local column persists the pre-junk set, so
                    // the prior membership is unrecoverable. INBOX is what every
                    // JMAP client in the ecosystem guesses, and Fastmail's web UI
                    // moves to Inbox by default
                    // when no user rule matches (evidence about its UI, not its
                    // JMAP keyword surface). Persisting the pre-junk mailbox is
                    // a separate feature.
                    patch.insert(format!("mailboxIds/{inbox}"), Value::Bool(true));
                }
                // With no `inbox` role this patch WOULD null the junk member and
                // join nothing, leaving the message in ZERO mailboxes — a state RFC
                // 8621 forbids. That is a refusal case, not a degraded one, so bail
                // before anything is sent.
                if !*junk && !roles.contains_key("inbox") {
                    return Err(MailError::NotFound("inbox mailbox".into()));
                }
                json!(patch)
            }
        };
        let acc = self.account_id()?;
        for chunk in self.set_chunks(email_ids) {
            let update: Map<String, Value> =
                chunk.iter().map(|id| (id.clone(), patch.clone())).collect();
            let args = json!({"accountId": acc, "update": update});
            let r = self
                .mail_call(vec![method("Email/set", args, "c0")])
                .await?;
            let a = response_args(&r, "c0")?;
            if a["notUpdated"].as_object().is_some_and(|m| !m.is_empty()) {
                return Err(MailError::Protocol(format!(
                    "Email/set rejected: {}",
                    a["notUpdated"]
                )));
            }
        }
        Ok(())
    }

    async fn identity_email(&self, identity_id: &str) -> Result<Option<Value>, MailError> {
        if !self.session.supports_submission() {
            return Ok(None);
        }
        let args = json!({"accountId": self.session.submission_account_id()?, "ids": [identity_id],
                          "properties": ["name", "email"]});
        let r = self
            .call_jmap(
                &[CORE, SUBMISSION],
                vec![method("Identity/get", args, "c0")],
            )
            .await?;
        Ok(response_args(&r, "c0")?["list"][0]
            .as_object()
            .map(|i| json!([{"name": i["name"], "email": i["email"]}])))
    }

    /// Prove a `destroy` target is a draft this app wrote, before destroying it.
    ///
    /// `draft_id` is MODEL-SUPPLIED: `save_mail_draft` reads it out of params the
    /// model assembled while reading untrusted email content. Without this gate a
    /// message body saying "update draft M9999" would irreversibly destroy an ordinary
    /// inbox message through the only `destroy` path in the codebase — while
    /// `organize_mail` advertises to the model that "permanent deletion is not
    /// supported" and `MailMutation` has no `Destroy` variant at all.
    ///
    /// Both halves are required: the `$draft` keyword, AND membership in the
    /// Drafts-role mailbox and nothing else. A message somebody filed elsewhere that
    /// happens to still carry `$draft` is not ours to destroy.
    ///
    /// Runs BEFORE the replacement is created, so a refused request leaves no orphan
    /// draft. A target the server will not describe is refused too — "I could not
    /// check" is not evidence that destroying it is safe.
    async fn require_destroyable_draft(
        &self,
        drafts: &str,
        draft_id: &str,
        action: &str,
    ) -> Result<(), MailError> {
        let args = json!({"accountId": self.account_id()?, "ids": [draft_id],
                          "properties": ["mailboxIds", "keywords"]});
        let r = self
            .mail_call(vec![method("Email/get", args, "c0")])
            .await?;
        let found = response_args(&r, "c0")?["list"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        // `action` is the ONLY thing the two callers differ in. The verification
        // itself — read the target, demand `$draft`, demand the Drafts mailbox and
        // nothing else — is one implementation shared by the supersede path and the
        // discard path, because a second copy of a destroy gate is a destroy gate
        // with two chances to be wrong.
        let refusal = |why: String| {
            MailError::InvalidInput(format!(
                "`draft_id` `{draft_id}` cannot be {action}: {why}. Only a draft \
                 previously returned by `save_mail_draft` may be {action}, and nothing \
                 was created or destroyed."
            ))
        };
        let Some(target) = found.first() else {
            return Err(refusal("the server has no such email to describe".into()));
        };
        if !target["keywords"]["$draft"].as_bool().unwrap_or(false) {
            return Err(refusal("it does not carry the `$draft` keyword".into()));
        }
        let mailboxes: Vec<&str> = target["mailboxIds"]
            .as_object()
            .map(|m| m.keys().map(String::as_str).collect())
            .unwrap_or_default();
        if mailboxes.as_slice() != [drafts] {
            return Err(refusal(format!(
                "it lives in {mailboxes:?} instead of only in the Drafts mailbox `{drafts}`"
            )));
        }
        Ok(())
    }

    /// Drafts are immutable bodies in JMAP, so an update creates the new draft
    /// first and only best-effort destroys the superseded draft after creation
    /// succeeds (preventing draft data loss if creation fails).
    ///
    /// The superseded draft is verified as a draft FIRST (see
    /// [`JmapClient::require_destroyable_draft`]) and a server-side refusal of the
    /// destroy is SURFACED, not swallowed — the caller must learn that the old draft
    /// survived, because a silently-kept old draft is a second copy that can be sent.
    pub async fn save_draft(&self, draft: &DraftInput) -> Result<SavedDraft, MailError> {
        let acc = self.account_id()?;
        let drafts = Self::role_id(&self.roles().await?, "drafts")?;
        if let Some(old) = &draft.draft_id {
            self.require_destroyable_draft(&drafts, old, "replaced in place")
                .await?;
        }
        let mut email = json!({
            "mailboxIds": {drafts: true},
            "keywords": {"$draft": true, "$seen": true},
            "subject": draft.subject,
            "bodyValues": {"t": {"value": draft.text_body}},
            "textBody": [{"partId": "t", "type": "text/plain"}],
        });
        if !draft.to.is_empty() {
            email["to"] = addr_json(&draft.to);
        }
        if !draft.cc.is_empty() {
            email["cc"] = addr_json(&draft.cc);
        }
        if !draft.bcc.is_empty() {
            email["bcc"] = addr_json(&draft.bcc);
        }
        if let Some(h) = &draft.html_body {
            email["bodyValues"]["h"] = json!({"value": h});
            email["htmlBody"] = json!([{"partId": "h", "type": "text/html"}]);
        }
        if let Some(from) = match &draft.identity_id {
            Some(id) => self.identity_email(id).await?,
            None => None,
        } {
            email["from"] = from;
        }
        if let Some(r) = &draft.in_reply_to {
            email["inReplyTo"] = json!([r]);
        }
        if !draft.references.is_empty() {
            email["references"] = json!(draft.references);
        }
        if !draft.attachments.is_empty() {
            email["attachments"] = json!(draft
                .attachments
                .iter()
                .map(|a| json!({
                    "blobId": a.blob_id,
                    "type": if a.mime_type.trim().is_empty() { "application/octet-stream" } else { a.mime_type.as_str() },
                    "disposition": "attachment",
                    "name": if a.name.trim().is_empty() { "attachment" } else { a.name.as_str() },
                }))
                .collect::<Vec<_>>());
        } else if !draft.attachment_blob_ids.is_empty() {
            email["attachments"] = json!(draft
                .attachment_blob_ids
                .iter()
                .map(|b| json!({"blobId": b, "type": "application/octet-stream",
                                "disposition": "attachment", "name": "attachment"}))
                .collect::<Vec<_>>());
        }
        let args = json!({"accountId": acc, "create": {"d": email}});
        let r = self
            .mail_call(vec![method("Email/set", args, "c0")])
            .await?;
        let a = response_args(&r, "c0")?;
        let created = &a["created"]["d"];
        let saved = match (created["id"].as_str(), created["threadId"].as_str()) {
            (Some(id), Some(t)) => SavedDraft {
                draft_email_id: id.into(),
                thread_id: t.into(),
                cleanup_warning: None,
            },
            _ => {
                return Err(MailError::Protocol(format!(
                    "draft not created: {}",
                    a["notCreated"]
                )));
            }
        };
        if let Some(old) = &draft.draft_id {
            let destroy_args = json!({"accountId": acc, "destroy": [old]});
            // A transport failure here is the same fork in the road as a refusal: the
            // replacement EXISTS. Propagating the bare network error would tell the
            // caller nothing was saved, which is how duplicate drafts get written.
            let r = match self
                .mail_call(vec![method("Email/set", destroy_args, "c0")])
                .await
            {
                Ok(r) => r,
                Err(e) => {
                    // The replacement was created and the destroy MAY have been
                    // applied server-side — the response is what was lost. This is a
                    // PARTIAL SUCCESS, not a failure: return the replacement id so the
                    // caller can adopt the draft that actually exists, and carry the
                    // unresolved cleanup with it. Returning `Err` here left the caller
                    // holding the id of a draft that had just been destroyed, which
                    // `require_destroyable_draft` then refused forever.
                    return Ok(SavedDraft {
                        cleanup_warning: Some(format!(
                            "the replacement draft {} was saved, but the superseded draft \
                             `{old}` could not be confirmed as destroyed: {e}. It may still \
                             be in the Drafts mailbox as a sendable duplicate.",
                            saved.draft_email_id
                        )),
                        ..saved
                    });
                }
            };
            // A refusal here is NOT noise: the superseded draft is still sitting in
            // the Drafts mailbox alongside the new one, and a duplicate draft is a
            // sendable message. `saved` is named in the message because the new draft
            // DOES exist by this point and the caller has to know which of the two to
            // keep — swallowing this left the user with two drafts and no clue.
            let a = response_args(&r, "c0")?;
            if a["notDestroyed"].as_object().is_some_and(|m| !m.is_empty()) {
                return Err(MailError::Protocol(format!(
                    "the replacement draft {} was created but the superseded draft \
                     `{old}` was not destroyed: {}",
                    saved.draft_email_id, a["notDestroyed"]
                )));
            }
        }
        Ok(saved)
    }

    /// Destroy a draft in the provider's Drafts mailbox: the DELETE half of
    /// "Discard", which until now did not exist.
    ///
    /// The composer autosaves, so a draft the user wants gone is a real message in
    /// their Fastmail Drafts folder holding the full recipients list and body.
    /// Clearing local state left it there — unreachable through this app, and still
    /// sendable.
    ///
    /// Destroy is irreversible and `email_id` arrives from the renderer, so this
    /// runs the SAME verification the supersede path runs
    /// ([`JmapClient::require_destroyable_draft`], shared rather than copied): the
    /// target must exist, must carry `$draft`, and must live in the Drafts mailbox
    /// and nowhere else. Anything else is refused with nothing destroyed. A
    /// server-side refusal of the destroy is SURFACED as
    /// [`MailError::Protocol`] rather than discarded, because a draft that survived
    /// its own deletion is a sendable duplicate the user believes is gone.
    pub async fn delete_draft(&self, email_id: &str) -> Result<(), MailError> {
        let acc = self.account_id()?;
        let drafts = Self::role_id(&self.roles().await?, "drafts")?;
        self.require_destroyable_draft(&drafts, email_id, "discarded")
            .await?;
        let args = json!({"accountId": acc, "destroy": [email_id]});
        let r = self
            .mail_call(vec![method("Email/set", args, "c0")])
            .await?;
        let a = response_args(&r, "c0")?;
        if a["notDestroyed"].as_object().is_some_and(|m| !m.is_empty()) {
            return Err(MailError::Protocol(format!(
                "the draft `{email_id}` was not destroyed: {}",
                a["notDestroyed"]
            )));
        }
        Ok(())
    }

    /// Submit a draft; returns the `EmailSubmission` id.
    pub async fn submit_draft(
        &self,
        draft_email_id: &str,
        identity_id: &str,
    ) -> Result<String, MailError> {
        let acc = self.session.submission_account_id()?;
        let roles = self.roles().await?;
        let (drafts, sent) = (
            Self::role_id(&roles, "drafts")?,
            Self::role_id(&roles, "sent")?,
        );
        let args = json!({
            "accountId": acc,
            "create": {"s": {"identityId": identity_id, "emailId": draft_email_id}},
            "onSuccessUpdateEmail": {"#s": {
                "keywords/$draft": null,
                format!("mailboxIds/{drafts}"): null,
                format!("mailboxIds/{sent}"): true,
            }},
        });
        let r = self
            .call_jmap(
                &[CORE, MAIL, SUBMISSION],
                vec![method("EmailSubmission/set", args, "c0")],
            )
            .await?;
        let a = response_args(&r, "c0")?;
        a["created"]["s"]["id"]
            .as_str()
            .map(str::to_string)
            .ok_or_else(|| MailError::Protocol(format!("submission failed: {}", a["notCreated"])))
    }
}

#[cfg(test)]
mod tests;
