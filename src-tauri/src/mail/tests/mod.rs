//! The `mail` test tree: one child per production subject under `mail/` — the
//! mail database, its sync path, the JMAP client, auth, and resilience.
//!
//! Its own header states which of them meet the two-consumer admission rule and
//! which do not; it is not a claim that all of them do.
mod auth;
mod compose_ai;
mod new_mail_alert;
mod resilience;
mod service;
mod smart_views_ai;
mod snooze;
mod sync;
