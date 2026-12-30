use std::collections::BTreeMap;

use serde_json::json;
use tempfile::tempdir;

use dailypaper_collector::{
    USER_CONFIG_PATH, ensure_user_config, load_config, save_collector_preferences_config,
    save_schedule_config,
};
use dailypaper_storage::Storage;

const DEFAULT_BIORXIV_CATEGORIES: [&str; 5] = [
    "Bioinformatics",
    "Genomics",
    "Genetics",
    "Molecular Biology",
    "Cell Biology",
];

async fn new_storage() -> (tempfile::TempDir, Storage) {
    let temp = tempdir().unwrap();
    let storage = Storage::open(temp.path().join("radar.db")).await.unwrap();
    (temp, storage)
}

#[tokio::test]
async fn loads_bundled_defaults_and_ensures_user_config_once() {
    let (temp, storage) = new_storage().await;
    let config = load_config(&storage).await.unwrap();
    assert!(!config.keywords.is_empty());
    assert!(config.source_enabled("europepmc"));
    assert!(config.source_enabled("pubmed"));
    assert!(config.source_enabled("biorxiv"));
    assert!(config.source_enabled("arxiv"));
    assert_eq!(config.schedule.times, vec!["06:00"]);
    assert!(config.schedule.enabled);
    assert!(config.schedule.hour == 6);

    assert!(!temp.path().join(USER_CONFIG_PATH).exists());
    ensure_user_config(&storage).await.unwrap();
    let path = temp.path().join(USER_CONFIG_PATH);
    assert!(path.is_file());
    let written: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert!(written["keywords"].is_array());

    storage
        .write_private_json(
            USER_CONFIG_PATH,
            &json!({
                "keywords": ["custom"],
                "sources": {"pubmed": {"enabled": true}},
                "schedule": {"enabled": true, "times": ["05:30"], "hour": 5}
            }),
        )
        .await
        .unwrap();
    ensure_user_config(&storage).await.unwrap();
    let config = load_config(&storage).await.unwrap();
    assert_eq!(config.keywords, vec!["custom"]);
    assert_eq!(config.schedule_times(), vec!["05:30"]);
}

#[tokio::test]
async fn saves_schedule_times_into_existing_or_default_user_config() {
    let (_temp, storage) = new_storage().await;
    let saved = save_schedule_config(
        &storage,
        &["21:00".to_owned(), "6:30".to_owned(), "06:30".to_owned()],
        Some(false),
    )
    .await
    .unwrap();
    assert_eq!(saved.times, vec!["06:30", "21:00"]);
    assert_eq!(saved.hour, 6);
    assert!(!saved.enabled);

    let raw = storage
        .read_private_json(USER_CONFIG_PATH)
        .await
        .unwrap()
        .unwrap();
    assert!(raw["keywords"].is_array(), "defaults are preserved");
    assert_eq!(
        raw["schedule"],
        json!({"enabled": false, "times": ["06:30", "21:00"], "hour": 6})
    );
    let loaded = load_config(&storage).await.unwrap();
    assert_eq!(loaded.schedule_times(), vec!["06:30", "21:00"]);
    assert!(!loaded.schedule_enabled());

    let kept = save_schedule_config(&storage, &["07:15".to_owned()], None)
        .await
        .unwrap();
    assert!(!kept.enabled, "existing enabled flag is kept when omitted");

    storage
        .write_private_json(
            USER_CONFIG_PATH,
            &json!({
                "keywords": ["custom"],
                "sources": {"pubmed": {"enabled": true}},
                "schedule": {"enabled": true, "times": ["05:30"], "hour": 5},
                "extraField": "keep-me"
            }),
        )
        .await
        .unwrap();
    let updated = save_schedule_config(&storage, &["08:00".to_owned()], Some(true))
        .await
        .unwrap();
    assert_eq!(updated.times, vec!["08:00"]);
    assert_eq!(updated.hour, 8);
    let raw = storage
        .read_private_json(USER_CONFIG_PATH)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(raw["keywords"], json!(["custom"]));
    assert_eq!(raw["extraField"], json!("keep-me"));
    assert_eq!(
        raw["schedule"],
        json!({"enabled": true, "times": ["08:00"], "hour": 8})
    );
}

#[tokio::test]
async fn rejects_invalid_schedule_and_corrupt_config_without_overwriting() {
    let (_temp, storage) = new_storage().await;
    save_schedule_config(&storage, &["06:00".to_owned()], Some(true))
        .await
        .unwrap();
    let before = storage
        .read_private_text(USER_CONFIG_PATH)
        .await
        .unwrap()
        .unwrap();

    assert!(
        save_schedule_config(&storage, &[], Some(true))
            .await
            .is_err()
    );
    assert!(
        save_schedule_config(&storage, &["25:00".to_owned()], Some(true))
            .await
            .is_err()
    );
    assert_eq!(
        storage
            .read_private_text(USER_CONFIG_PATH)
            .await
            .unwrap()
            .unwrap(),
        before
    );

    std::fs::write(storage.data_dir().join(USER_CONFIG_PATH), "{broken").unwrap();
    assert!(load_config(&storage).await.is_err());
    assert!(
        save_schedule_config(&storage, &["06:00".to_owned()], None)
            .await
            .is_err()
    );
    assert_eq!(
        storage
            .read_private_text(USER_CONFIG_PATH)
            .await
            .unwrap()
            .unwrap(),
        "{broken"
    );

    storage
        .write_private_json(USER_CONFIG_PATH, &json!([]))
        .await
        .unwrap();
    assert!(load_config(&storage).await.is_err());
    assert!(
        save_schedule_config(&storage, &["06:00".to_owned()], None)
            .await
            .is_err()
    );
}

#[tokio::test]
async fn upgrades_v1_user_config_with_new_default_sources() {
    let (_temp, storage) = new_storage().await;
    storage
        .write_private_json(
            USER_CONFIG_PATH,
            &json!({
                "version": 1,
                "keywords": ["custom"],
                "sources": {
                    "pubmed": {"enabled": false, "baseUrl": "https://pubmed.example"}
                },
                "schedule": {"enabled": true, "times": ["05:30"], "hour": 5}
            }),
        )
        .await
        .unwrap();

    let loaded = load_config(&storage).await.unwrap();
    assert_eq!(loaded.keywords, vec!["custom"]);
    assert!(!loaded.source_enabled("pubmed"));
    assert_eq!(loaded.pubmed_base_url(), "https://pubmed.example");
    assert!(loaded.source_enabled("biorxiv"));
    assert_eq!(
        loaded.biorxiv_base_url(),
        "https://api.biorxiv.org/details/biorxiv"
    );
    assert_eq!(loaded.biorxiv_categories(), DEFAULT_BIORXIV_CATEGORIES);
    assert!(loaded.source_enabled("arxiv"));
    assert_eq!(
        loaded.arxiv_categories(),
        ["q-bio.GN", "q-bio.QM", "q-bio.BM", "cs.LG", "stat.ML"]
    );

    ensure_user_config(&storage).await.unwrap();
    let raw = storage
        .read_private_json(USER_CONFIG_PATH)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(raw["version"], json!(6));
    assert_eq!(raw["keywords"], json!(["custom"]));
    assert_eq!(raw["sources"]["pubmed"]["enabled"], json!(false));
    assert_eq!(
        raw["sources"]["pubmed"]["baseUrl"],
        json!("https://pubmed.example")
    );
    assert_eq!(
        raw["sources"]["biorxiv"]["baseUrl"],
        json!("https://api.biorxiv.org/details/biorxiv")
    );
    assert_eq!(
        raw["sources"]["biorxiv"]["categories"],
        json!(DEFAULT_BIORXIV_CATEGORIES)
    );
    assert_eq!(
        raw["sources"]["arxiv"]["categories"],
        json!(["q-bio.GN", "q-bio.QM", "q-bio.BM", "cs.LG", "stat.ML"])
    );
    assert_eq!(raw["schedule"]["times"], json!(["05:30"]));
}

#[tokio::test]
async fn upgrades_v2_user_config_with_new_tracked_journals_and_issn() {
    let (_temp, storage) = new_storage().await;
    storage
        .write_private_json(
            USER_CONFIG_PATH,
            &json!({
                "version": 2,
                "keywords": ["custom"],
                "journals": {"core": ["Nature"], "extended": ["Cell"]},
                "journalIssns": {"Nature": ["0028-0836"]},
                "sources": {"pubmed": {"enabled": false, "baseUrl": "https://pubmed.example"}},
                "schedule": {"enabled": true, "times": ["05:30"], "hour": 5}
            }),
        )
        .await
        .unwrap();

    let loaded = load_config(&storage).await.unwrap();
    assert_eq!(loaded.keywords, vec!["custom"]);
    assert!(!loaded.source_enabled("pubmed"));
    assert!(
        loaded
            .all_journals()
            .contains(&"Plant Phenomics".to_owned())
    );
    assert!(loaded.all_journals().contains(&"Sensors".to_owned()));
    assert!(loaded.all_journals().contains(&"Cell".to_owned()));
    assert!(
        loaded
            .journal_issns
            .get("The Plant Phenome Journal")
            .is_some_and(|items| items == &vec!["2578-2703".to_owned()])
    );

    ensure_user_config(&storage).await.unwrap();
    let raw = storage
        .read_private_json(USER_CONFIG_PATH)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(raw["version"], json!(6));
    assert_eq!(raw["keywords"], json!(["custom"]));
    assert_eq!(raw["sources"]["pubmed"]["enabled"], json!(false));
    assert_eq!(loaded.biorxiv_categories(), DEFAULT_BIORXIV_CATEGORIES);
    assert_eq!(
        raw["journalIssns"]["Plant Phenomics"],
        json!(["2643-6515", "2097-0374"])
    );
    assert_eq!(
        raw["journals"]["extended"]
            .as_array()
            .unwrap()
            .last()
            .unwrap(),
        "PLOS Biology"
    );
    assert_eq!(
        raw["sources"]["arxiv"]["baseUrl"],
        json!("https://export.arxiv.org/api/query")
    );
    assert_eq!(
        raw["sources"]["biorxiv"]["categories"],
        json!(DEFAULT_BIORXIV_CATEGORIES)
    );
}

#[tokio::test]
async fn upgrades_v3_config_with_arxiv_and_biorxiv_sources_and_preserves_existing_settings() {
    let (_temp, storage) = new_storage().await;
    storage
        .write_private_json(
            USER_CONFIG_PATH,
            &json!({
                "version": 3,
                "keywords": ["custom"],
                "sources": {
                    "pubmed": {"enabled": true},
                    "arxiv": {"enabled": false, "baseUrl": "https://arxiv.example/query"}
                }
            }),
        )
        .await
        .unwrap();

    let loaded = load_config(&storage).await.unwrap();
    assert!(!loaded.source_enabled("arxiv"));
    assert_eq!(loaded.arxiv_base_url(), "https://arxiv.example/query");
    assert_eq!(loaded.arxiv_categories().len(), 5);
    assert!(loaded.source_enabled("biorxiv"));
    assert_eq!(loaded.biorxiv_categories(), DEFAULT_BIORXIV_CATEGORIES);

    ensure_user_config(&storage).await.unwrap();
    let raw = storage
        .read_private_json(USER_CONFIG_PATH)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(raw["version"], json!(6));
    assert_eq!(raw["sources"]["arxiv"]["enabled"], json!(false));
    assert_eq!(
        raw["sources"]["arxiv"]["baseUrl"],
        json!("https://arxiv.example/query")
    );
    assert_eq!(
        raw["sources"]["arxiv"]["categories"],
        json!(["q-bio.GN", "q-bio.QM", "q-bio.BM", "cs.LG", "stat.ML"])
    );
    assert_eq!(
        raw["sources"]["biorxiv"]["categories"],
        json!(DEFAULT_BIORXIV_CATEGORIES)
    );
}

#[tokio::test]
async fn upgrades_v4_config_with_professional_preset_journals_and_issns() {
    let (_temp, storage) = new_storage().await;
    storage
        .write_private_json(
            USER_CONFIG_PATH,
            &json!({
                "version": 4,
                "keywords": ["custom"],
                "journals": {
                    "core": ["Nature"],
                    "extended": ["Cell", "Legacy Custom Journal"]
                },
                "journalIssns": {"Nature": ["0028-0836"]},
                "sources": {"pubmed": {"enabled": false, "baseUrl": "https://pubmed.example"}},
                "schedule": {"enabled": true, "times": ["05:30"], "hour": 5},
                "extraField": "keep-me"
            }),
        )
        .await
        .unwrap();

    let loaded = load_config(&storage).await.unwrap();
    assert_eq!(loaded.keywords, vec!["custom"]);
    assert!(!loaded.source_enabled("pubmed"));
    assert_eq!(loaded.pubmed_base_url(), "https://pubmed.example");
    assert!(
        loaded
            .all_journals()
            .contains(&"Legacy Custom Journal".to_owned())
    );
    assert!(
        loaded
            .all_journals()
            .contains(&"Physical Review Letters".to_owned())
    );
    assert!(loaded.all_journals().contains(&"PLOS Biology".to_owned()));
    assert_eq!(
        loaded.journal_issns.get("Physical Review Letters"),
        Some(&vec!["0031-9007".to_owned(), "1079-7114".to_owned()])
    );

    ensure_user_config(&storage).await.unwrap();
    let raw = storage
        .read_private_json(USER_CONFIG_PATH)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(raw["version"], json!(6));
    assert_eq!(raw["extraField"], json!("keep-me"));
    assert_eq!(
        raw["journals"]["extended"]
            .as_array()
            .unwrap()
            .last()
            .unwrap(),
        "PLOS Biology"
    );
    assert!(
        raw["journals"]["extended"]
            .as_array()
            .unwrap()
            .contains(&json!("Legacy Custom Journal"))
    );
    assert_eq!(
        raw["journalIssns"]["Physical Review Letters"],
        json!(["0031-9007", "1079-7114"])
    );
    assert_eq!(raw["journalIssns"]["Nature"], json!(["0028-0836"]));
}

#[tokio::test]
async fn fills_biorxiv_categories_for_existing_source_without_changing_settings() {
    let (_temp, storage) = new_storage().await;
    storage
        .write_private_json(
            USER_CONFIG_PATH,
            &json!({
                "version": 3,
                "keywords": ["custom"],
                "sources": {
                    "biorxiv": {"enabled": false, "baseUrl": "https://biorxiv.example/details"}
                }
            }),
        )
        .await
        .unwrap();

    let loaded = load_config(&storage).await.unwrap();
    assert!(!loaded.source_enabled("biorxiv"));
    assert_eq!(loaded.biorxiv_base_url(), "https://biorxiv.example/details");
    assert_eq!(loaded.biorxiv_categories(), DEFAULT_BIORXIV_CATEGORIES);

    ensure_user_config(&storage).await.unwrap();
    let raw = storage
        .read_private_json(USER_CONFIG_PATH)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(raw["sources"]["biorxiv"]["enabled"], json!(false));
    assert_eq!(
        raw["sources"]["biorxiv"]["baseUrl"],
        json!("https://biorxiv.example/details")
    );
    assert_eq!(
        raw["sources"]["biorxiv"]["categories"],
        json!(DEFAULT_BIORXIV_CATEGORIES)
    );
}

#[tokio::test]
async fn saves_preferences_with_default_categories_for_new_sources() {
    let (_temp, storage) = new_storage().await;
    storage
        .write_private_json(
            USER_CONFIG_PATH,
            &json!({
                "version": 1,
                "keywords": ["custom"],
                "sources": {"pubmed": {"enabled": true}}
            }),
        )
        .await
        .unwrap();
    let mut enabled_sources = BTreeMap::new();
    enabled_sources.insert("pubmed".to_owned(), false);
    enabled_sources.insert("arxiv".to_owned(), true);
    enabled_sources.insert("biorxiv".to_owned(), false);
    enabled_sources.insert("frontiers".to_owned(), true);
    enabled_sources.insert("mdpi".to_owned(), true);

    save_collector_preferences_config(&storage, 8, 40, &enabled_sources)
        .await
        .unwrap();
    let raw = storage
        .read_private_json(USER_CONFIG_PATH)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(raw["concurrency"], json!(8));
    assert_eq!(raw["maxPerSource"], json!(40));
    assert_eq!(raw["sources"]["pubmed"]["enabled"], json!(false));
    assert_eq!(
        raw["sources"]["arxiv"]["categories"],
        json!(["q-bio.GN", "q-bio.QM", "q-bio.BM", "cs.LG", "stat.ML"])
    );
    assert_eq!(raw["sources"]["biorxiv"]["enabled"], json!(false));
    assert_eq!(
        raw["sources"]["biorxiv"]["categories"],
        json!(DEFAULT_BIORXIV_CATEGORIES)
    );
    assert_eq!(raw["sources"]["frontiers"]["maxPages"], json!(3));
    assert_eq!(
        raw["sources"]["frontiers"]["journalUrls"]["Frontiers in Plant Science"],
        json!("https://www.frontiersin.org/journals/plant-science/articles")
    );
    assert_eq!(raw["sources"]["mdpi"]["maxPages"], json!(2));
    assert_eq!(
        raw["sources"]["mdpi"]["journalUrls"]["Sensors"],
        json!("https://www.mdpi.com/journal/sensors/most-recent")
    );
}

#[tokio::test]
async fn upgrades_v5_config_with_browser_sources_and_preserves_existing_overrides() {
    let (_temp, storage) = new_storage().await;
    storage
        .write_private_json(
            USER_CONFIG_PATH,
            &json!({
                "version": 5,
                "keywords": ["custom"],
                "sources": {
                    "pubmed": {"enabled": false},
                    "frontiers": {
                        "enabled": false,
                        "baseUrl": "https://www.frontiersin.org",
                        "journalUrls": {
                            "Frontiers in Plant Science": "https://www.frontiersin.org/journals/plant-science/articles"
                        },
                        "maxPages": 5
                    }
                }
            }),
        )
        .await
        .unwrap();

    let loaded = load_config(&storage).await.unwrap();
    assert!(!loaded.source_enabled("pubmed"));
    assert!(!loaded.source_enabled("frontiers"));
    assert_eq!(loaded.sources["frontiers"].max_pages, 5);
    assert!(loaded.source_enabled("mdpi"));
    assert_eq!(
        loaded.sources["mdpi"].journal_urls.get("Sensors"),
        Some(&"https://www.mdpi.com/journal/sensors/most-recent".to_owned())
    );

    ensure_user_config(&storage).await.unwrap();
    let raw = storage
        .read_private_json(USER_CONFIG_PATH)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(raw["version"], json!(6));
    assert_eq!(raw["sources"]["frontiers"]["enabled"], json!(false));
    assert_eq!(raw["sources"]["frontiers"]["maxPages"], json!(5));
    assert_eq!(
        raw["sources"]["mdpi"]["journalUrls"]["Remote Sensing"],
        json!("https://www.mdpi.com/journal/remotesensing/most-recent")
    );
}
