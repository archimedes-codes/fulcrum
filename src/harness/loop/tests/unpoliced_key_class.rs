//! THE KEY-CLASS PIN (card #75, item 3; source: #62 review round 1).
//!
//! WHAT THIS FILE ACTUALLY PINS, AND WHAT IT DOES NOT. An earlier revision
//! claimed this file "exists so that a FIFTH recognised-but-unpoliced key is a
//! RED test rather than a silent drift". That claim was FALSE as written, and
//! the reason is worth keeping because it is the repo's own lesson: the
//! assertion it rested on was `named.len() == 11`, where `named` is a `Vec`
//! built by `.map()` over a HARDCODED ELEVEN-element array. Its length was
//! ELEVEN by construction whatever `ToolKey` contained, so it could not fail
//! for any reason. It is gone; the doc no longer claims a drift guard it did
//! not have.
//!
//! WHAT IS REALLY BEHIND A NEW VARIANT — and it is the COMPILER, not this
//! file. `ToolKey` carries ELEVEN concrete variants plus `Unrecognized(String)`
//! (twelve total). Adding a twelfth CONCRETE variant compile-breaks this crate,
//! `E0004: non-exhaustive patterns`, at the ONE exhaustive `match` over
//! `&ToolKey` that has no catch-all:
//!
//! * `harness/loop/gate.rs:130` — `gate::tool_key_matches`, the key→name match.
//!
//! MEASURED, not reasoned about: planting a twelfth variant (`Glob`), naming it
//! in `tool_key_name` and giving it a reason in the parser's table, the very
//! first `cargo check` reports exactly one `E0004` —
//! `non-exhaustive patterns: &ToolKey::Glob not covered` at
//! `harness/loop/gate.rs:130:11` — and rustc then stops, so it takes a further
//! `cargo check` per site to walk the list.
//!
//! The other two candidates are NOT exhaustive and do NOT fire, which is the
//! part worth writing down because both are `match`es over a `ToolKey`:
//!
//! * `definition_permission.rs:495` (the `permission:` reason table that
//!   chooses among the THREE `UnsupportedReason` classes) ends in
//!   `ToolKey::Unrecognized(_) => None`, so a new variant falls into that arm
//!   and compiles;
//! * `harness/launch.rs:568` (`tool_key_name`) likewise ends in
//!   `ToolKey::Unrecognized(_) => None`.
//!
//! A catch-all is not always wrong there — `Unrecognized` genuinely has no
//! advertised name and no announcement class — but it does mean those two
//! tables SILENTLY absorb a new variant rather than refusing it. So the
//! compiler's backstop is ONE site, and `gate.rs:130` is the only one that
//! cannot be satisfied by accident.
//!
//! `from_frontmatter_key` (`definition_permission.rs:210`) is a `match` on a
//! `&str`, not over the enum, so it is not in this story at all: a new variant
//! with no key spelling simply cannot be constructed, because that match is its
//! only constructor and nothing outside its own module builds a concrete
//! variant (measured over `src/` and `fulcrum/src/`).
//!
//! That is a real backstop, and it is the one that answers "someone widened
//! `ToolKey`". It is NOT this test's, and this file no longer pretends
//! otherwise. (Line numbers as of this commit; they move when those files
//! move.)
//!
//! WHAT THIS FILE DOES PIN — facts about the CURRENT shape of the class, each
//! one falsifiable (see the mutation notes at each assertion):
//!
//! * the SEVEN names `gate::POLICIED_TOOLS` answers a gate verdict for;
//! * the ELEVEN advertised names are DISTINCT (two variants sharing a name
//!   would collapse the difference below and misreport the class);
//! * every policed name has an advertised twin, so the named class really is a
//!   SUPERSET of the policed one;
//! * `ToolKey::Unrecognized` is the DISCLOSURE-ONLY case ADR 0136 turns on:
//!   `tool_key_name` answers `None` for it, so it has no advertised twin and no
//!   name a whole-tool `deny` could drop;
//! * the ELEVEN names round-trip through the parser, and six spellings outside
//!   the class do not;
//! * the FOUR names in the set difference are EXACTLY
//!   `ask` / `read_skill` / `web_search` / `fetch_content` — which reddens when
//!   a policed entry is renamed, since a name then leaves the named class while
//!   the count stays seven.
//!
//! The last of those is the one with real teeth against DRIFT: it does not see
//! a new enum variant (that is `gate.rs:130`'s `E0004`), but it does see a name
//! move between the two tables, which is the failure this file was written for.
//!
//! WHY THE HARDCODED LIST IS NOT A DEFECT. `ToolKey` derives neither `strum`
//! nor `EnumIter` and carries no reflection, so no test can enumerate its
//! variants; the list is a transcription and always will be. It also cannot go
//! stale SILENTLY: `from_frontmatter_key` is the only constructor, its eleven
//! arms are the whole recognised set, and the round-trip pins below are the
//! runtime-facing witness that the recognised set is still exactly those eleven
//! spellings.
//!
//! The decision this protects is ADR 0136 (in the ARCHIMEDES repo — fulcrum
//! carries no `docs/decisions/`, so the ADR is not resolvable from here by
//! path): it states the recognised-unpoliced key class and rules that a dropped
//! name in it is a CAPABILITY-ONLY drop with no gate verdict.

use super::super::*;
use crate::definition_permission::ToolKey;
use crate::harness::launch::tool_key_name;

/// The class, from three angles, because they are three facts about ONE class
/// and each of them going stale is the same failure seen from a different side.
///
/// * SEVEN — the keys `gate::POLICIED_TOOLS` answers a gate verdict for.
/// * ELEVEN — the advertised names the CONCRETE variants carry (a strict
///   superset of the seven: a key in this function is not thereby a policed key).
/// * FOUR — the set difference, which is the class ADR 0136 describes.
///
/// READ THE MODULE DOC FIRST for what is and is NOT behind these numbers: the
/// compiler's `E0004` at `gate.rs:130` is what answers a new `ToolKey` variant,
/// not this test. Every assertion below was proven by mutation, and the
/// mutation that reddens it is named at each one.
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
    //
    // A TRANSCRIPTION, and unavoidably so: `ToolKey` derives neither `strum`
    // nor `EnumIter` and has no reflection, so nothing in a test can enumerate
    // its variants. See the module doc for the two real backstops (the
    // `E0004` at `gate.rs:130`, and the parser pins below).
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
                    "every CONCRETE variant in the list above has an advertised \
                     name; `tool_key_name` answered `None` for one, so it is no \
                     longer total over the concrete variants (`Unrecognized` is \
                     the one variant meant to answer `None`, pinned below)"
                )
            })
        })
        .map(str::to_string)
        .collect();

    // DISTINCTNESS — the replacement for the old `named.len() == 11`, which was
    // a length of a `Vec` mapped over a hardcoded eleven-element array: ELEVEN
    // by construction, unfalsifiable, and therefore deleted.
    //
    // MUTATION PROOF: point `ToolKey::Ls` at `"read"` in `tool_key_name`
    // (`harness/launch.rs`). `named` still holds eleven entries, so the old
    // assertion stayed green; the distinct set falls to TEN and this reddens.
    // A shared name also silently collapses the FOUR-name difference below — two
    // variants in one name is a real regression no other assertion here sees.
    let mut distinct = named.clone();
    distinct.sort();
    distinct.dedup();
    assert_eq!(
        distinct.len(),
        11,
        "the ELEVEN advertised names are DISTINCT. Fewer means two concrete \
         variants of `ToolKey` now map onto one advertised name in \
         `tool_key_name`, which collapses the class: the set difference below \
         can then report FOUR unpoliced keys while one of the two variants that \
         shares a name is actually policed, and the advertised `tool_specs()` \
         twin the drop operates on stops being identifiable per key."
    );

    // THE SUPERSET DIRECTION — every policed name has an advertised twin, so the
    // named class really contains the policed one (the doc's "a key IN this
    // function is not thereby a policed key" only means something if the
    // converse holds).
    //
    // MUTATION PROOF: rename the `Ls` arm to `"listing"` in `tool_key_name`.
    // `"ls"` stays in `POLICIED_TOOLS` but leaves the named class, so the
    // policed set is no longer a subset. The message formats the names that
    // went missing, so a reader is told WHICH policed key lost its twin.
    let missing_twin: Vec<&str> = gate::POLICIED_TOOLS
        .iter()
        .map(|(name, _)| *name)
        .filter(|name| !named.iter().any(|named_name| named_name == name))
        .collect();
    assert!(
        missing_twin.is_empty(),
        "every `POLICIED_TOOLS` name has an advertised `tool_key_name` twin; {} \
         have(sic) none, so the named class is no longer a SUPERSET of the \
         policed one and the set difference below stops meaning what it says",
        missing_twin
            .iter()
            .map(|n| format!("`{n}`"))
            .collect::<Vec<_>>()
            .join(", ")
    );

    // THE DISCLOSURE-ONLY CASE — the arm ADR 0136's rule turns on and nothing
    // else in the tree pinned: `Unrecognized` is the one variant `tool_key_name`
    // answers `None` for. A recognised-but-unnamed key is precisely what makes a
    // whole-tool `deny` on it a no-op at BOTH layers (no advertised name to
    // drop, no policed direction to reach), so the `None` is load-bearing.
    //
    // MUTATION PROOF: give the `Unrecognized(_)` arm a name
    // (`Some("unrecognized")` in `harness/launch.rs`). This reddens; the other
    // assertions do not, because the arm's payload never reaches them.
    assert_eq!(
        tool_key_name(&ToolKey::Unrecognized("glob".to_string())),
        None,
        "`ToolKey::Unrecognized` has NO advertised name. It is the \
         disclosure-only case: kept verbatim so a ruleset over an unknown key \
         (`glob:`, `task:`, `lsp:`) stays REPRESENTABLE and is announced via \
         `FrontmatterNote::UnrecognizedToolKey`, but with no advertised twin \
         there is no name for a whole-tool `deny` to drop and no \
         `policed_direction` for the gate to reach. Naming it here would make \
         that key look policed-adjacent and would put it in the class below."
    );

    // THE PARSER HALF — each of the ELEVEN names round-trips: it parses back to
    // a RECOGNISED variant (not `Unrecognized`) whose advertised name is the
    // same string. This is what makes "recognised" mean the eleven spellings
    // rather than "whatever the enum happens to hold".
    //
    // MUTATION PROOF: repoint the parser's `"fetch_content"` arm at
    // `ToolKey::WebSearch` in `definition_permission.rs`. The round trip then
    // answers `web_search` for `fetch_content` and this reddens.
    for name in &named {
        let reparsed = ToolKey::from_frontmatter_key(name);
        assert!(
            !matches!(reparsed, ToolKey::Unrecognized(_)),
            "the advertised name `{name}` parses back to a RECOGNISED variant; \
             `ToolKey::from_frontmatter_key` stopped knowing it, so a \
             `permission:` block written with that key would be announced as an \
             unrecognised tool key instead of narrowing the tool"
        );
        assert_eq!(
            tool_key_name(&reparsed),
            Some(name.as_str()),
            "`{name}` round-trips: parse → `tool_key_name` must answer the same \
             spelling, or the name the advertisement layer drops by is not the \
             name the `permission:` block was written with"
        );
    }

    // AND THE NEGATIVE HALF of the same boundary — the complement of the
    // recognised spellings, as far as it can be witnessed. `from_frontmatter_key`
    // is a CLOSED `match` over the eleven names above with a single
    // `other => Unrecognized` catch-all, so the only way one of these could ever
    // parse as recognised is a new arm in that match — which is exactly the
    // drift, caught at runtime instead of by the compiler's `E0004`.
    //
    // MUTATION PROOF: add `"glob" => ToolKey::Grep` to `from_frontmatter_key`.
    // The named class silently widens from eleven spellings to twelve.
    for outside in ["glob", "task", "lsp", "subagent", "list", "mark_ready"] {
        assert!(
            matches!(
                ToolKey::from_frontmatter_key(outside),
                ToolKey::Unrecognized(_)
            ),
            "`{outside}` is NOT one of the ELEVEN recognised frontmatter keys, \
             so it must stay `ToolKey::Unrecognized` and be announced via \
             `FrontmatterNote::UnrecognizedToolKey`. Recognising it here would \
             widen the named class past the eleven this file documents — and \
             give a whole-tool `deny` on it an advertised twin to drop without \
             any of the decisions that would take."
        );
    }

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
         means a name joined the class this file transcribes without a policed \
         direction: it belongs either in `POLICIED_TOOLS` (and this list, the \
         counts above, and ADR 0136's class all change) or the advertised twin \
         should not exist. NOTE what this does NOT catch: a new CONCRETE \
         `ToolKey` VARIANT does not appear here unless someone also adds it to \
         `declared` above — that is the compiler's job, and the ONE site that \
         cannot be satisfied by accident is the `E0004` at \
         `harness/loop/gate.rs:130` (see the module doc, which records the \
         measurement: the other two `ToolKey` matches end in a catch-all and \
         absorb a new variant silently). What reddens THIS assertion is a NAME \
         moving — a renamed `POLICIED_TOOLS` entry, or a renamed arm in \
         `tool_key_name`, leaves seven policed and a different remainder."
    );
}
