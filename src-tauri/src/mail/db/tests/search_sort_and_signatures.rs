use super::{sample_msg, seed_account};
use crate::mail::db::MailDb;
use crate::mail::types::{MailSearchSort, MailSettings, MailSignature};

#[test]
fn search_fts_sorted_orders_by_newest_oldest_and_relevance() {
    let db = MailDb::open_in_memory().unwrap();
    seed_account(&db, "acc_1");

    // Older thread repeats the query term heavily so BM25 ranks it first under Relevance.
    let older_high_rel = sample_msg(
        "m_old",
        "t_old",
        1_000,
        "Quarterly roadmap roadmap roadmap",
        "roadmap roadmap roadmap roadmap",
    );
    let middle = sample_msg(
        "m_mid",
        "t_mid",
        2_000,
        "Weekly sync",
        "Brief mention of roadmap in notes",
    );
    let newest = sample_msg(
        "m_new",
        "t_new",
        3_000,
        "Quick question",
        "Please check the roadmap when you have a minute",
    );

    db.upsert_messages_and_rebuild_threads("acc_1", &[older_high_rel, middle, newest])
        .unwrap();

    // Default search_fts is newest-first.
    let default_hits = db.search_fts("acc_1", "roadmap", None, false, 10).unwrap();
    let default_ids: Vec<&str> = default_hits.iter().map(|t| t.id.as_str()).collect();
    assert_eq!(default_ids, vec!["t_new", "t_mid", "t_old"]);

    // Explicit Newest.
    let newest_hits = db
        .search_fts_sorted(
            "acc_1",
            "roadmap",
            None,
            false,
            true,
            MailSearchSort::Newest,
            10,
        )
        .unwrap();
    let newest_ids: Vec<&str> = newest_hits.iter().map(|t| t.id.as_str()).collect();
    assert_eq!(newest_ids, vec!["t_new", "t_mid", "t_old"]);

    // Explicit Oldest.
    let oldest_hits = db
        .search_fts_sorted(
            "acc_1",
            "roadmap",
            None,
            false,
            true,
            MailSearchSort::Oldest,
            10,
        )
        .unwrap();
    let oldest_ids: Vec<&str> = oldest_hits.iter().map(|t| t.id.as_str()).collect();
    assert_eq!(oldest_ids, vec!["t_old", "t_mid", "t_new"]);

    // Explicit Relevance puts the heavily-matching older thread first.
    let rel_hits = db
        .search_fts_sorted(
            "acc_1",
            "roadmap",
            None,
            false,
            true,
            MailSearchSort::Relevance,
            10,
        )
        .unwrap();
    let rel_ids: Vec<&str> = rel_hits.iter().map(|t| t.id.as_str()).collect();
    assert_eq!(rel_ids[0], "t_old");
    assert_eq!(rel_ids.len(), 3);
}

#[test]
fn settings_roundtrip_persists_signatures_and_identity_defaults() {
    let db = MailDb::open_in_memory().unwrap();
    let mut settings = MailSettings::default();
    settings.signatures.push(MailSignature {
        id: "sig_work".into(),
        name: "Work".into(),
        body: "Best,\nAlice\nStaff Engineer".into(),
    });
    settings
        .identity_signature_ids
        .insert("id_1".into(), "sig_work".into());
    settings
        .identity_signature_ids
        .insert("id_2".into(), String::new());

    db.save_settings(&settings).unwrap();
    let loaded = db.get_settings().unwrap();
    assert_eq!(loaded, settings);
    assert_eq!(loaded.signatures.len(), 1);
    assert_eq!(
        loaded
            .identity_signature_ids
            .get("id_1")
            .map(String::as_str),
        Some("sig_work")
    );
    assert_eq!(
        loaded
            .identity_signature_ids
            .get("id_2")
            .map(String::as_str),
        Some("")
    );
}
