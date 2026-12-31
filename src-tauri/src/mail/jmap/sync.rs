//! Read-side JMAP operations: mailboxes, identities, bootstrap/delta sync,
//! thread fetch, and search.

use std::collections::HashSet;

use chrono::{DateTime, SecondsFormat};
use serde_json::{json, Value};

use super::client::{method, reference, response_args, JmapClient, CORE, SUBMISSION};
use super::parse::{
    email_properties, parse_emails, parse_identity, parse_mailbox, parse_threads, string_list,
};
use crate::mail::error::MailError;
use crate::mail::provider::{SyncChangesOutcome, SyncDelta};
use crate::mail::types::{MailIdentity, MailSearchSort, Mailbox, RawMailMessage, SearchHit};

const MAX_SYNC_CHANGE_PAGES: usize = 5;

/// Hard upper bound on threads fetched for the Inbox during bootstrap sync.
/// Ensures even an Inbox with hundreds of older threads is fetched completely
/// without being crowded out by Archive/Sent volume or the `sync_days` window,
/// while still bounding pathological multi-tens-of-thousands inboxes.
pub(crate) const MAX_INBOX_BOOTSTRAP_THREADS: u32 = 2_000;

/// How many times a bootstrap query walk may restart when `queryState` moves
/// mid-paging. Bounded so a server that churns its state on every response costs
/// a fixed number of pages instead of spinning.
const MAX_QUERY_STATE_RESTARTS: usize = 2;

fn rfc3339(ms: i64) -> String {
    DateTime::from_timestamp_millis(ms)
        .unwrap_or_default()
        .to_rfc3339_opts(SecondsFormat::Secs, true)
}

fn state(v: &Value, key: &str) -> Result<String, MailError> {
    v[key]
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| MailError::Protocol(format!("response lacks {key}")))
}

fn mailboxes_of(list: &Value, account: &str) -> Vec<Mailbox> {
    list.as_array()
        .map(|a| a.iter().filter_map(|m| parse_mailbox(m, account)).collect())
        .unwrap_or_default()
}

impl JmapClient {
    pub async fn mailbox_get(&self) -> Result<(String, Vec<Mailbox>), MailError> {
        let acc = self.account_id()?;
        let r = self
            .mail_call(vec![method(
                "Mailbox/get",
                json!({"accountId": acc, "ids": null}),
                "c0",
            )])
            .await?;
        let a = response_args(&r, "c0")?;
        Ok((
            state(a, "state")?,
            mailboxes_of(&a["list"], &self.local_account_id),
        ))
    }

    pub async fn identities(&self) -> Result<Vec<MailIdentity>, MailError> {
        if !self.session.supports_submission() {
            return Ok(Vec::new());
        }
        let acc = self.session.submission_account_id()?;
        let r = self
            .call_jmap(
                &[CORE, SUBMISSION],
                vec![method(
                    "Identity/get",
                    json!({"accountId": acc, "ids": null}),
                    "c0",
                )],
            )
            .await?;
        let list = &response_args(&r, "c0")?["list"];
        Ok(list
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|i| parse_identity(i, &self.local_account_id))
                    .collect()
            })
            .unwrap_or_default())
    }

    /// `Email/get` with full properties, chunked by `maxObjectsInGet`.
    pub async fn fetch_emails(&self, ids: &[String]) -> Result<Vec<RawMailMessage>, MailError> {
        let acc = self.account_id()?;
        let mut out = vec![];
        for chunk in self.get_chunks(ids) {
            let args = json!({
                "accountId": acc, "ids": chunk, "properties": email_properties(),
                "fetchAllBodyValues": true,
            });
            let r = self
                .mail_call(vec![method("Email/get", args, "c0")])
                .await?;
            out.extend(parse_emails(&response_args(&r, "c0")?["list"])?);
        }
        Ok(out)
    }

    /// Pages `Email/query` with `collapseThreads` up to `max_threads` ids.
    ///
    /// `maxObjectsInGet` caps the ids in ONE `/get` call (RFC 8620 §2) — it never
    /// capped a query total, and conflating the two is what made bootstrap
    /// silently stop at one page. A server MAY clamp a `limit` it finds too large
    /// and echo the smaller value back (§5.5), so the total is requested and then
    /// walked by `position` until a page comes back empty, and RE-WALKED from
    /// position 0 if `queryState` changes mid-paging.
    ///
    /// The restart is what keeps a concurrent deletion from costing a conversation.
    /// Another client deleting one message shifts every later `position` by one, and
    /// a walk that only counts ids it has collected reads the shifted window and
    /// silently misses a thread that never changed — a hole `Email/changes` cannot
    /// fill, because as far as a delta sync is concerned nothing about it changed.
    async fn query_thread_ids_filtered(
        &self,
        acc: &str,
        filter: Value,
        max_threads: u32,
    ) -> Result<Vec<String>, MailError> {
        let want = (max_threads as usize).max(1);
        let mut ids = Vec::new();
        let mut position = 0usize;
        // The `queryState` of the FIRST page, which every later page is compared
        // against. `None` (a server that omits it) disables the check rather than
        // making every page look changed.
        let mut query_state: Option<String> = None;
        let mut restarts = 0usize;
        // A non-empty page always advances `ids` by at least one, and a restart is
        // capped, so this page budget is a hard bound: the loop cannot spin on a
        // server that ignores `position`, replays one window, or churns its state.
        let page_budget = want.saturating_mul(1 + MAX_QUERY_STATE_RESTARTS);
        for _ in 0..page_budget {
            if ids.len() >= want {
                break;
            }
            let r = self
                .mail_call(vec![method(
                    "Email/query",
                    json!({
                        "accountId": acc,
                        "filter": filter,
                        "sort": [{"property": "receivedAt", "isAscending": false}],
                        "collapseThreads": true,
                        "position": position,
                        "limit": want - ids.len(),
                    }),
                    "c1",
                )])
                .await?;
            let args = response_args(&r, "c1")?;
            let state = args["queryState"].as_str().map(str::to_string);
            if query_state
                .as_deref()
                .is_some_and(|have| state.as_deref().is_some_and(|now| now != have))
            {
                // The result set MOVED under the walk. `position` counts entries
                // in a set this response no longer describes, so every id after
                // this point would be read from the wrong offset — which is how one
                // unchanged thread gets skipped while a deleted one is kept. The
                // pages taken so far belong to the old state, so they are dropped
                // and the whole window is re-walked against the new one.
                if restarts >= MAX_QUERY_STATE_RESTARTS {
                    break;
                }
                restarts += 1;
                query_state = state;
                ids.clear();
                position = 0;
                continue;
            }
            if query_state.is_none() {
                query_state = state;
            }
            let page = string_list(&args["ids"]);
            if page.is_empty() {
                break;
            }
            position += page.len();
            ids.extend(page);
        }
        ids.truncate(want);
        Ok(ids)
    }

    pub async fn bootstrap_sync(
        &self,
        since_ms: i64,
        max_threads: u32,
    ) -> Result<SyncDelta, MailError> {
        let acc = self.account_id()?;
        // Captured BEFORE the query so a change that races it lands in the next delta.
        let head = self
            .mail_call(vec![
                method(
                    "Email/get",
                    json!({"accountId": acc, "ids": [], "properties": ["id"]}),
                    "c4",
                ),
                method("Mailbox/get", json!({"accountId": acc, "ids": null}), "c0"),
            ])
            .await?;
        let mbx = response_args(&head, "c0")?;
        let email_state = state(response_args(&head, "c4")?, "state")?;
        let upserted_mailboxes = mailboxes_of(&mbx["list"], &self.local_account_id);

        let mut seen_query_ids = HashSet::new();
        let mut thread_ids = Vec::new();

        // Always fetch the Inbox first WITHOUT the `since_ms` cutoff so active
        // Archive/Sent/Spam volume never crowds out threads still sitting in the
        // Inbox, and older Inbox threads beyond `sync_days` are still visible.
        if let Some(inbox) = upserted_mailboxes.iter().find(|m| {
            m.role
                .as_deref()
                .is_some_and(|r| r.eq_ignore_ascii_case("inbox"))
        }) {
            let inbox_cap = u32::try_from(inbox.total_threads)
                .unwrap_or(u32::MAX)
                .max(max_threads)
                .min(MAX_INBOX_BOOTSTRAP_THREADS);
            let inbox_ids = self
                .query_thread_ids_filtered(acc, json!({"inMailbox": inbox.id}), inbox_cap)
                .await?;
            for id in inbox_ids {
                if seen_query_ids.insert(id.clone()) {
                    thread_ids.push(id);
                }
            }
        }

        // Also fetch up to 150 newest threads from Sent so infrequent senders
        // still have local sent examples for "Write like me".
        if let Some(sent) = upserted_mailboxes.iter().find(|m| {
            m.role
                .as_deref()
                .is_some_and(|r| r.eq_ignore_ascii_case("sent"))
        }) {
            let sent_ids = self
                .query_thread_ids_filtered(acc, json!({"inMailbox": sent.id}), 150)
                .await?;
            for id in sent_ids {
                if seen_query_ids.insert(id.clone()) {
                    thread_ids.push(id);
                }
            }
        }

        let recent_filter = if since_ms <= 0 {
            json!({})
        } else {
            json!({"after": rfc3339(since_ms)})
        };
        let recent_ids = self
            .query_thread_ids_filtered(acc, recent_filter, max_threads)
            .await?;
        for id in recent_ids {
            if seen_query_ids.insert(id.clone()) {
                thread_ids.push(id);
            }
        }

        // Thread/get is where maxObjectsInGet DOES apply, so the ids are chunked.
        // The empty case keeps its single call: the state it returns is the
        // `sinceState` of the next delta sync and must not be an empty string.
        let chunks: Vec<Vec<String>> = if thread_ids.is_empty() {
            vec![Vec::new()]
        } else {
            self.get_chunks(&thread_ids)
                .map(<[String]>::to_vec)
                .collect()
        };
        let mut seen_threads = HashSet::new();
        let mut thread_email_map = Vec::new();
        let mut thread_state = String::new();
        for chunk in chunks {
            let r = self
                .mail_call(vec![
                    method(
                        "Email/get",
                        json!({"accountId": acc, "ids": chunk, "properties": ["threadId"]}),
                        "c2",
                    ),
                    method(
                        "Thread/get",
                        json!({"accountId": acc,
                               "#ids": reference("c2", "Email/get", "/list/*/threadId")}),
                        "c3",
                    ),
                ])
                .await?;
            let threads = response_args(&r, "c3")?;
            thread_state = state(threads, "state")?;
            for entry in parse_threads(&threads["list"]) {
                if seen_threads.insert(entry.0.clone()) {
                    thread_email_map.push(entry);
                }
            }
        }

        let mut seen_email_ids = HashSet::new();
        let ids: Vec<String> = thread_email_map
            .iter()
            .flat_map(|(_, e)| e.iter())
            .filter(|id| seen_email_ids.insert((*id).clone()))
            .cloned()
            .collect();
        let upserted_messages = self.fetch_emails(&ids).await?;
        Ok(SyncDelta {
            mailbox_state: state(mbx, "state")?,
            thread_state,
            email_state,
            upserted_mailboxes,
            destroyed_mailbox_ids: vec![],
            upserted_messages,
            destroyed_email_ids: vec![],
            thread_email_map,
        })
    }

    pub async fn sync_changes(
        &self,
        mailbox_state: &str,
        thread_state: &str,
        email_state: &str,
    ) -> Result<SyncChangesOutcome, MailError> {
        let acc = self.account_id()?;
        let max_changes = self.session.max_objects_in_get().max(1);
        let mut cur_mb = mailbox_state.to_string();
        let mut cur_th = thread_state.to_string();
        let mut cur_em = email_state.to_string();

        let mut upserted_mailboxes = Vec::new();
        let mut destroyed_mailbox_ids = Vec::new();
        let mut upserted_messages = Vec::new();
        let mut destroyed_email_ids = Vec::new();
        let mut thread_email_map = Vec::new();

        for page in 0..MAX_SYNC_CHANGE_PAGES {
            let get = |name: &str, src: &str, kind: &str, path: &str, props: Option<Value>| {
                let mut a = json!({"accountId": acc, "#ids": reference(src, kind, path)});
                if let Some(p) = props {
                    a["properties"] = p;
                }
                method(name, a, "")
            };
            let ch = |name: &str, since: &str| {
                method(
                    name,
                    json!({"accountId": acc, "sinceState": since, "maxChanges": max_changes}),
                    "",
                )
            };
            let mut calls = vec![
                ("c0", ch("Mailbox/changes", &cur_mb)),
                (
                    "c1",
                    get("Mailbox/get", "c0", "Mailbox/changes", "/created", None),
                ),
                (
                    "c2",
                    get("Mailbox/get", "c0", "Mailbox/changes", "/updated", None),
                ),
                ("c3", ch("Thread/changes", &cur_th)),
                (
                    "c4",
                    get("Thread/get", "c3", "Thread/changes", "/created", None),
                ),
                (
                    "c5",
                    get("Thread/get", "c3", "Thread/changes", "/updated", None),
                ),
                ("c6", ch("Email/changes", &cur_em)),
            ];
            let props = Some(email_properties());
            for (id, p) in [("c7", "/created"), ("c8", "/updated")] {
                let mut c = get("Email/get", "c6", "Email/changes", p, props.clone());
                c[1]["fetchAllBodyValues"] = json!(true);
                calls.push((id, c));
            }
            let calls = calls
                .into_iter()
                .map(|(id, mut c)| {
                    c[2] = json!(id);
                    c
                })
                .collect();
            let r = self.mail_call(calls).await?;
            let cannot = r
                .iter()
                .any(|x| x[0] == "error" && x[1]["type"] == "cannotCalculateChanges");
            if cannot {
                return Ok(SyncChangesOutcome::NeedsFullResync);
            }
            let (mc, tc, ec) = (
                response_args(&r, "c0")?,
                response_args(&r, "c3")?,
                response_args(&r, "c6")?,
            );
            let changed = ["created", "updated"]
                .iter()
                .map(|k| ec[*k].as_array().map_or(0, Vec::len))
                .sum::<usize>();
            if changed > max_changes {
                return Ok(SyncChangesOutcome::NeedsFullResync);
            }
            upserted_mailboxes.extend(mailboxes_of(
                &response_args(&r, "c1")?["list"],
                &self.local_account_id,
            ));
            upserted_mailboxes.extend(mailboxes_of(
                &response_args(&r, "c2")?["list"],
                &self.local_account_id,
            ));
            destroyed_mailbox_ids.extend(string_list(&mc["destroyed"]));
            upserted_messages.extend(parse_emails(&response_args(&r, "c7")?["list"])?);
            upserted_messages.extend(parse_emails(&response_args(&r, "c8")?["list"])?);
            destroyed_email_ids.extend(string_list(&ec["destroyed"]));
            thread_email_map.extend(parse_threads(&response_args(&r, "c4")?["list"]));
            thread_email_map.extend(parse_threads(&response_args(&r, "c5")?["list"]));

            let next_mb = state(mc, "newState")?;
            let next_th = state(tc, "newState")?;
            let next_em = state(ec, "newState")?;
            let has_more = [mc, tc, ec].iter().any(|c| c["hasMoreChanges"] == true);
            let stalled = next_mb == cur_mb && next_th == cur_th && next_em == cur_em;
            cur_mb = next_mb;
            cur_th = next_th;
            cur_em = next_em;

            if !has_more {
                return Ok(SyncChangesOutcome::Delta(SyncDelta {
                    mailbox_state: cur_mb,
                    thread_state: cur_th,
                    email_state: cur_em,
                    upserted_mailboxes,
                    destroyed_mailbox_ids,
                    upserted_messages,
                    destroyed_email_ids,
                    thread_email_map,
                }));
            }
            if stalled || page + 1 == MAX_SYNC_CHANGE_PAGES {
                return Ok(SyncChangesOutcome::NeedsFullResync);
            }
        }
        Ok(SyncChangesOutcome::NeedsFullResync)
    }

    pub async fn fetch_thread(&self, thread_id: &str) -> Result<Vec<RawMailMessage>, MailError> {
        let acc = self.account_id()?;
        let r = self
            .mail_call(vec![method(
                "Thread/get",
                json!({"accountId": acc, "ids": [thread_id]}),
                "c0",
            )])
            .await?;
        let threads = parse_threads(&response_args(&r, "c0")?["list"]);
        let ids = threads
            .into_iter()
            .next()
            .map(|(_, e)| e)
            .ok_or_else(|| MailError::NotFound(format!("thread {thread_id}")))?;
        self.fetch_emails(&ids).await
    }

    pub async fn search(
        &self,
        query: &str,
        mailbox_id: Option<&str>,
        sort: MailSearchSort,
        limit: u32,
    ) -> Result<Vec<SearchHit>, MailError> {
        let acc = self.account_id()?;
        let clamped_limit = (limit as usize).clamp(1, self.session.max_objects_in_get().max(1));
        let mut filter = json!({"text": query});
        if let Some(m) = mailbox_id {
            filter["inMailbox"] = json!(m);
        }
        let is_ascending = matches!(sort, MailSearchSort::Oldest);
        let calls = vec![
            method(
                "Email/query",
                json!({"accountId": acc, "filter": filter, "limit": clamped_limit, "collapseThreads": true,
                       "sort": [{"property": "receivedAt", "isAscending": is_ascending}]}),
                "c0",
            ),
            method(
                "SearchSnippet/get",
                json!({"accountId": acc, "filter": filter,
                       "#emailIds": reference("c0", "Email/query", "/ids")}),
                "c1",
            ),
            method(
                "Email/get",
                json!({"accountId": acc, "#ids": reference("c0", "Email/query", "/ids"),
                       "properties": ["threadId"]}),
                "c2",
            ),
        ];
        let r = self.mail_call(calls).await?;
        let ids = string_list(&response_args(&r, "c0")?["ids"]);
        let snippets = &response_args(&r, "c1")?["list"];
        let emails = &response_args(&r, "c2")?["list"];
        let find = |list: &Value, key: &str, id: &str| -> Value {
            list.as_array()
                .and_then(|a| a.iter().find(|x| x[key] == id).cloned())
                .unwrap_or(Value::Null)
        };
        Ok(ids
            .into_iter()
            .map(|id| {
                let sn = find(snippets, "emailId", &id);
                SearchHit {
                    thread_id: find(emails, "id", &id)["threadId"]
                        .as_str()
                        .unwrap_or("")
                        .to_string(),
                    subject_snippet: sn["subject"].as_str().map(str::to_string),
                    preview_snippet: sn["preview"].as_str().map(str::to_string),
                    email_id: id,
                }
            })
            .collect())
    }
}

#[cfg(test)]
mod tests;
