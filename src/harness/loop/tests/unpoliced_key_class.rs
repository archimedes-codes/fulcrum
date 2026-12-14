//! THE KEY-CLASS PIN (card #75, item 3; source: #62 review round 1).
//!
//! This file exists so that a FIFTH recognised-but-unpoliced key is a RED test
//! rather than a silent drift. Before it, the three counts below were asserted
//! NOWHERE in the tree (`POLICIED_TOOLS.len()` had zero `src/` hits and
//! `tool_key_name` was never called from a test): the four names were
//! hand-enumerated in three separate test bodies and the counts lived in ~7 doc
//! comments, so adding a key to `ToolKey` + `tool_key_name` without adding it to
//! `POLICIED_TOOLS` moved the real class to five while every count still read
//! four and all three hand-written enumerations still passed. That is the exact
//! drift class #62 exists to prevent.
//!
//! The decision this protects is ADR 0136 (in the ARCHIMEDES repo — fulcrum
//! carries no `docs/decisions/`, so the ADR is not resolvable from here by
//! path): it states the recognised-unpoliced key class and rules that a dropped
//! name in it is a CAPABILITY-ONLY drop with no gate verdict.

use super::super::*;
use crate::definition_permission::ToolKey;
use crate::harness::launch::tool_key_name;

/// The three counts, in one test, because they are three facts about ONE class
/// and each of them going stale is the same failure seen from a different side.
///
/// * SEVEN — the keys `gate::POLICIED_TOOLS` answers a gate verdict for.
/// * ELEVEN — the keys `tool_key_name` gives an advertised name to (a strict
///   superset of the seven: a key in this function is not thereby a policed key).
/// * FOUR — the set difference, which is the class ADR 0136 describes.
#[test]
fn the_unpoliced_key_class_is_seven_policed_eleven_named_and_four_unpoliced() {
    // ── SEVEN policed ───────────────────────────────────────────────
    assert_eq!(
        gate::POLICIED_TOOLS.len(),
        7,
        "POLICIED_TOOLS answers a gate verdict for SEVEN keys (bash / read / \
         find / grep / ls / write / edit). A new entry is a NEW policed tool: it \
         changes which names carry a verdict, so it needs a deliberate decision \
         and an updated count in the docs — not a silent widening of the class \
         this test pins."
    );

    // ── ELEVEN named, in declaration order per `definition_permission` ──
    let declared = [
        ToolKey::Edit,
        ToolKey::Read,
        ToolKey::Bash,
        ToolKey::Write,
        ToolKey::Find,
        ToolKey::Grep,
        ToolKey::Ls,
        ToolKey::ReadSkill,
        ToolKey::Ask,
        ToolKey::WebSearch,
        ToolKey::FetchContent,
    ];
    let named: Vec<String> = declared
        .iter()
        .map(|key| {
            tool_key_name(key).unwrap_or_else(|| {
                panic!(
                    "every recognised ToolKey variant has an advertised name; \
                     `tool_key_name` answered `None`, so the ELEVEN-name class is \
                     no longer a total function over the declared variants"
                )
            })
        })
        .map(str::to_string)
        .collect();
    assert_eq!(
        named.len(),
        11,
        "the recognised key class `tool_key_name` names has ELEVEN members"
    );

    // ── FOUR unpoliced: the ELEVEN MINUS the SEVEN ──────────────────
    //
    // Sorted before comparing: `ToolKey`'s declaration order is not source
    // order (`ReadSkill` precedes `Ask` / `WebSearch` / `FetchContent`, but
    // `POLICIED_TOOLS` lists `find` / `grep` / `ls` before `write` / `edit`), so
    // an ordered compare would be fragile for no gain.
    let mut unpoliced: Vec<String> = named
        .iter()
        .filter(|name| {
            !gate::POLICIED_TOOLS
                .iter()
                .any(|(policed, _)| policed == name)
        })
        .cloned()
        .collect();
    unpoliced.sort();
    assert_eq!(
        unpoliced,
        vec![
            "ask".to_string(),
            "fetch_content".to_string(),
            "read_skill".to_string(),
            "web_search".to_string(),
        ],
        "the recognised-but-unpoliced key class is EXACTLY ask / read_skill / \
         web_search / fetch_content — a whole-tool `deny` on any of them is a \
         capability drop with no gate verdict (ADR 0136). A fifth name here \
         means a new key was added to `tool_key_name` without a policed \
         direction; either it belongs in `POLICIED_TOOLS` (and this list, the \
         count above, and ADR 0136's class all change) or the advertised twin \
         should not exist."
    );
}
