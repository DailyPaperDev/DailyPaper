mod support;

use serde_json::{Value, json};
use tempfile::tempdir;

use dailypaper_storage::{AgentAnnotationInput, AnnotationError, AnnotationPage, Storage};

async fn seeded_storage() -> (tempfile::TempDir, Storage, sqlx::SqlitePool) {
    let temp = tempdir().unwrap();
    let database = temp.path().join("radar.db");
    let storage = Storage::open(&database).await.unwrap();
    let pool = support::sqlite_pool(&database).await;
    sqlx::query("INSERT INTO journals (name, tier, position) VALUES ('Nature', 'core', 1)")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO runs (date, label, run_at, window_start, window_end, window_label, summary, conclusion, sources_note, checked_journals_json) VALUES ('2026-12-20', 'Legacy', '2026-12-20T00:00:00Z', '', '', '', '', '', '', '[]')")
        .execute(&pool)
        .await
        .unwrap();
    for (index, id) in ["paper-1", "paper-2"].into_iter().enumerate() {
        sqlx::query(
            "INSERT INTO papers (id, run_date, position, published, journal, journal_group, title, doi, method, contribution, data_code, availability, links_json, tags_json, abstract, pool_only) \
             VALUES (?, '2026-12-20', ?, '2026-12-19', 'Nature', 'core', 'Paper', ?, '', '', '', 'verified', '[]', '[]', '', 0)",
        )
        .bind(id)
        .bind(index as i64 + 1)
        .bind(format!("10.1000/{id}"))
        .execute(&pool)
        .await
        .unwrap();
    }
    (temp, storage, pool)
}

fn payload() -> Value {
    json!({
        "pageIndex": 0,
        "kind": "highlight",
        "color": "#FFD24A",
        "quads": [[10.123456, 20, 110.123456, 20, 110.123456, 36, 10.123456, 36]],
        "quote": "  Selected sentence.  ",
        "prefix": "lead ",
        "suffix": " trail",
        "note": "  Important result  "
    })
}

fn with(mut base: Value, key: &str, value: Value) -> Value {
    base.as_object_mut().unwrap().insert(key.to_owned(), value);
    base
}

fn without(mut base: Value, key: &str) -> Value {
    base.as_object_mut().unwrap().remove(key);
    base
}

#[tokio::test]
async fn creates_lists_updates_and_deletes_annotations() {
    let (_temp, storage, pool) = seeded_storage().await;
    assert!(
        storage
            .list_annotations("paper-1")
            .await
            .unwrap()
            .is_empty()
    );
    assert!(matches!(
        storage.list_annotations("missing").await,
        Err(AnnotationError::NotFound(message)) if message == "论文不存在"
    ));

    let created = storage
        .create_annotation("paper-1", &payload())
        .await
        .unwrap();
    assert_eq!(created.paper_id, "paper-1");
    assert_eq!(created.id.len(), 32);
    assert!(
        created
            .id
            .chars()
            .all(|character| character.is_ascii_hexdigit())
    );
    assert_eq!(created.kind, "highlight");
    assert_eq!(created.color, "#ffd24a");
    assert_eq!(created.page_index, 0);
    assert_eq!(
        created.quads,
        vec![vec![
            10.1235, 20.0, 110.1235, 20.0, 110.1235, 36.0, 10.1235, 36.0
        ]]
    );
    assert_eq!(
        created.pages,
        vec![dailypaper_storage::AnnotationPage {
            page_index: 0,
            quads: created.quads.clone(),
        }]
    );
    assert_eq!(created.quote, "Selected sentence.");
    assert_eq!(created.prefix, "lead ");
    assert_eq!(created.suffix, " trail");
    assert_eq!(created.note, "Important result");
    assert!(!created.created_at.is_empty());
    assert_eq!(created.created_at, created.updated_at);

    let second = storage
        .create_annotation(
            "paper-1",
            &json!({
                "pageIndex": 2,
                "kind": "underline",
                "color": "#00AA88",
                "quads": [[1, 2, 3, 2, 3, 4, 1, 4]],
                "note": ""
            }),
        )
        .await
        .unwrap();
    assert_eq!(second.page_index, 2);
    let listed = storage.list_annotations("paper-1").await.unwrap();
    assert_eq!(
        listed
            .iter()
            .map(|item| item.page_index)
            .collect::<Vec<_>>(),
        vec![0, 2]
    );
    assert_eq!(listed[0].id, created.id);
    assert_eq!(listed[1].id, second.id);

    let updated = storage
        .update_annotation(
            "paper-1",
            &created.id,
            &json!({"note": "  Revised note\nsecond line  ", "color": "#ABCDEF"}),
        )
        .await
        .unwrap();
    assert_eq!(updated.note, "Revised note\nsecond line");
    assert_eq!(updated.color, "#abcdef");
    assert_eq!(updated.quote, "Selected sentence.");
    assert_eq!(updated.prefix, "lead ");
    assert_eq!(updated.suffix, " trail");
    assert_eq!(updated.kind, "highlight");
    assert_eq!(updated.quads, created.quads);
    assert_eq!(updated.pages, created.pages);
    assert_eq!(updated.created_at, created.created_at);
    assert!(!updated.updated_at.is_empty());

    let ignored = storage
        .update_annotation(
            "paper-1",
            &created.id,
            &json!({"note": null, "color": null}),
        )
        .await
        .unwrap();
    assert_eq!(ignored.note, "Revised note\nsecond line");
    assert_eq!(ignored.color, "#abcdef");

    assert!(matches!(
        storage.update_annotation("paper-2", &created.id, &json!({"note": "x"})).await,
        Err(AnnotationError::NotFound(message)) if message == "标注不存在"
    ));
    assert!(matches!(
        storage.delete_annotation("paper-2", &created.id).await,
        Err(AnnotationError::NotFound(message)) if message == "标注不存在"
    ));

    let deleted = storage
        .delete_annotation("paper-1", &created.id)
        .await
        .unwrap();
    assert_eq!(deleted, created.id);
    assert!(matches!(
        storage.delete_annotation("paper-1", &created.id).await,
        Err(AnnotationError::NotFound(message)) if message == "标注不存在"
    ));
    let remaining = storage.list_annotations("paper-1").await.unwrap();
    assert_eq!(remaining.len(), 1);
    assert_eq!(remaining[0].id, second.id);

    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM pdf_annotations")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 1);
}

#[tokio::test]
async fn stores_and_lists_cross_page_annotations_in_sorted_page_order() {
    let (_temp, storage, _pool) = seeded_storage().await;
    let page_two_quads = json!([[1, 2, 3, 2, 3, 4, 1, 4]]);
    let page_zero_quads = json!([
        [10, 20, 110, 20, 110, 36, 10, 36],
        [10, 40, 80, 40, 80, 56, 10, 56]
    ]);
    let created = storage
        .create_annotation(
            "paper-1",
            &json!({
                "kind": "highlight",
                "color": "#7FD68A",
                "quote": "  first page ... second page  ",
                "note": "  cross page note  ",
                "pages": [
                    {"pageIndex": 2, "quads": page_two_quads},
                    {"pageIndex": 0, "quads": page_zero_quads}
                ]
            }),
        )
        .await
        .unwrap();
    assert_eq!(created.page_index, 0);
    assert_eq!(
        created.quads,
        vec![
            vec![10.0, 20.0, 110.0, 20.0, 110.0, 36.0, 10.0, 36.0],
            vec![10.0, 40.0, 80.0, 40.0, 80.0, 56.0, 10.0, 56.0]
        ]
    );
    assert_eq!(
        created
            .pages
            .iter()
            .map(|page| page.page_index)
            .collect::<Vec<_>>(),
        vec![0, 2]
    );
    assert_eq!(
        created.pages[1].quads,
        vec![vec![1.0, 2.0, 3.0, 2.0, 3.0, 4.0, 1.0, 4.0]]
    );
    assert_eq!(created.quote, "first page ... second page");
    assert_eq!(created.note, "cross page note");

    let listed = storage.list_annotations("paper-1").await.unwrap();
    assert_eq!(listed, vec![created]);

    // Legacy payload plus matching pages array is accepted.
    let matching = storage
        .create_annotation(
            "paper-1",
            &json!({
                "kind": "strikeout",
                "color": "#112233",
                "pageIndex": 2,
                "quads": page_two_quads,
                "pages": [{"pageIndex": 2, "quads": page_two_quads}]
            }),
        )
        .await
        .unwrap();
    assert_eq!(matching.pages.len(), 1);
    assert_eq!(matching.page_index, 2);
    assert_eq!(
        matching.quads,
        vec![vec![1.0, 2.0, 3.0, 2.0, 3.0, 4.0, 1.0, 4.0]]
    );
}

#[tokio::test]
async fn validates_annotation_payloads_with_safe_messages() {
    let (_temp, storage, _pool) = seeded_storage().await;
    let base = payload();
    let cases: Vec<(Value, &str)> = vec![
        (
            with(base.clone(), "kind", json!("ink")),
            "kind 必须是 highlight、underline 或 strikeout",
        ),
        (
            without(base.clone(), "kind"),
            "kind 必须是 highlight、underline 或 strikeout",
        ),
        (
            with(base.clone(), "color", json!("red")),
            "颜色必须是 #RRGGBB 格式",
        ),
        (
            with(base.clone(), "color", json!("#12345")),
            "颜色必须是 #RRGGBB 格式",
        ),
        (
            with(base.clone(), "color", json!("#GGGGGG")),
            "颜色必须是 #RRGGBB 格式",
        ),
        (
            with(base.clone(), "quads", json!([])),
            "quads 必须是非空数组",
        ),
        (
            with(base.clone(), "quads", json!([[1, 2, 3]])),
            "每个 quad 必须包含 8 个坐标值",
        ),
        (
            with(base.clone(), "quads", json!([[1, 2, 3, 4, 5, 6, 7, -1]])),
            "quad 坐标超出有效范围",
        ),
        (
            with(
                base.clone(),
                "quads",
                json!([[1, 2, 3, 4, 5, 6, 7, 1000001]]),
            ),
            "quad 坐标超出有效范围",
        ),
        (
            with(base.clone(), "quads", json!([[true, 2, 3, 4, 5, 6, 7, 8]])),
            "quad 坐标必须是数字",
        ),
        (
            with(base.clone(), "quads", json!([[1, 2, 3, 4, 5, 6, 7, "x"]])),
            "quad 坐标必须是数字",
        ),
        (
            with(base.clone(), "pageIndex", json!(-1)),
            "pageIndex 必须是非负整数",
        ),
        (
            with(base.clone(), "pageIndex", json!(1.5)),
            "pageIndex 必须是非负整数",
        ),
        (
            with(base.clone(), "pageIndex", json!(true)),
            "pageIndex 必须是非负整数",
        ),
        (
            with(base.clone(), "pageIndex", json!("0")),
            "pageIndex 必须是非负整数",
        ),
        (
            with(base.clone(), "note", json!("x".repeat(10001))),
            "note 不能超过 10000 个字符",
        ),
        (
            with(base.clone(), "quote", json!("x".repeat(4001))),
            "quote 不能超过 4000 个字符",
        ),
        (
            with(base.clone(), "prefix", json!("x".repeat(257))),
            "prefix 不能超过 256 个字符",
        ),
        (
            with(base.clone(), "suffix", json!("x".repeat(257))),
            "suffix 不能超过 256 个字符",
        ),
        (
            with(base.clone(), "attachmentId", json!(42)),
            "attachmentId 必须是字符串",
        ),
        (
            with(base.clone(), "attachmentId", json!("x".repeat(129))),
            "attachmentId 不能超过 128 个字符",
        ),
        (with(base.clone(), "quote", json!(42)), "quote 必须是字符串"),
        (
            without(base.clone(), "quads"),
            "需要提供 pages 或 pageIndex/quads",
        ),
        (
            with(base.clone(), "pages", json!([])),
            "pages 必须是非空数组",
        ),
        (
            with(
                base.clone(),
                "pages",
                json!([{"pageIndex": 0, "quads": [[1,2,3,4,5,6,7,8]]}, {"pageIndex": 0, "quads": [[1,2,3,4,5,6,7,8]]}]),
            ),
            "pages 不能包含重复页码",
        ),
        (
            with(
                base.clone(),
                "pages",
                json!([{"pageIndex": 0, "quads": [[1,2,3,4,5,6,7,8]]}, "bad"]),
            ),
            "每个 page 必须包含 pageIndex 与 quads",
        ),
        (
            with(
                base.clone(),
                "pages",
                json!([{"pageIndex": 0, "quads": [[10,20,110,20,110,36,10,36]]}]),
            ),
            "pages 首页必须与 pageIndex/quads 一致",
        ),
        (
            with(
                base.clone(),
                "pages",
                json!([{"pageIndex": 0, "quads": [[1,2,3,4,5,6,7,8]]}]),
            ),
            "pages 首页必须与 pageIndex/quads 一致",
        ),
        (
            json!({"kind": "highlight", "color": "#112233", "pages": [{"pageIndex": 0, "quads": [[1,2,3,4,5,6,7,8]]}], "pageIndex": 0}),
            "pageIndex 与 quads 需同时提供",
        ),
    ];
    for (case, expected) in cases {
        let error = storage
            .create_annotation("paper-1", &case)
            .await
            .unwrap_err();
        assert!(
            matches!(error, AnnotationError::Validation(message) if message == expected),
            "{case}: expected {expected:?}"
        );
    }

    let too_many_quads = (0..2001)
        .map(|_| json!([1, 2, 3, 4, 5, 6, 7, 8]))
        .collect::<Vec<_>>();
    let error = storage
        .create_annotation(
            "paper-1",
            &with(base.clone(), "quads", Value::Array(too_many_quads)),
        )
        .await
        .unwrap_err();
    assert!(matches!(
        error,
        AnnotationError::Validation(message) if message == "quads 最多允许 2000 个选区"
    ));

    let too_many_pages = (0..101)
        .map(|index| json!({"pageIndex": index, "quads": [[1,2,3,4,5,6,7,8]]}))
        .collect::<Vec<_>>();
    let error = storage
        .create_annotation(
            "paper-1",
            &json!({
                "kind": "highlight",
                "color": "#112233",
                "pages": too_many_pages
            }),
        )
        .await
        .unwrap_err();
    assert!(matches!(
        error,
        AnnotationError::Validation(message) if message == "pages 最多允许 100 页"
    ));

    let error = storage
        .create_annotation("missing", &base)
        .await
        .unwrap_err();
    assert!(matches!(
        error,
        AnnotationError::NotFound(message) | AnnotationError::Validation(message) if message == "论文不存在"
    ));

    let created = storage
        .create_annotation("paper-1", &payload())
        .await
        .unwrap();
    for (patch, expected) in [
        (json!({"note": 42}), "note 必须是字符串"),
        (
            json!({"note": "x".repeat(10001)}),
            "note 不能超过 10000 个字符",
        ),
        (json!({"color": "blue"}), "颜色必须是 #RRGGBB 格式"),
    ] {
        let error = storage
            .update_annotation("paper-1", &created.id, &patch)
            .await
            .unwrap_err();
        assert!(matches!(
            error,
            AnnotationError::Validation(message) if message == expected
        ));
    }
}

#[tokio::test]
async fn decodes_legacy_corrupt_and_partial_stored_annotation_payloads() {
    let (_temp, storage, pool) = seeded_storage().await;
    let now = "2026-12-20T00:00:00Z";
    let rows = [
        ("a-invalid", 1_i64, "{broken"),
        ("a-array", 2, "[[1,2,3,4,5,6,7,8]]"),
        ("a-empty-array", 3, "[]"),
        (
            "a-pages",
            0,
            r#"{"version":2,"pages":[{"pageIndex":4,"quads":[[1,2,3,4,5,6,7,8]]},{"pageIndex":0,"quads":[[9,9,9,9,9,9,9,9]]},{"pageIndex":4,"quads":[[2,2,2,2,2,2,2,2]]},{"pageIndex":"bad","quads":[[1]]},{"pageIndex":5,"quads":[]}]}"#,
        ),
        ("a-empty-pages", 6, r#"{"version":2,"pages":[]}"#),
    ];
    for (id, page_index, quads_json) in rows {
        sqlx::query(
            "INSERT INTO pdf_annotations (id, paper_id, page_index, kind, color, quads_json, quote, prefix, suffix, note, created_at, updated_at) \
             VALUES (?, 'paper-1', ?, 'highlight', '#112233', ?, '', '', '', '', ?, ?)",
        )
        .bind(id)
        .bind(page_index)
        .bind(quads_json)
        .bind(now)
        .bind(now)
        .execute(&pool)
        .await
        .unwrap();
    }
    let listed = storage.list_annotations("paper-1").await.unwrap();
    let by_id = listed
        .into_iter()
        .map(|item| (item.id.clone(), item))
        .collect::<std::collections::BTreeMap<_, _>>();
    assert_eq!(by_id["a-invalid"].page_index, 1);
    assert!(by_id["a-invalid"].quads.is_empty());
    assert_eq!(by_id["a-invalid"].pages.len(), 1);
    assert_eq!(by_id["a-array"].page_index, 2);
    assert_eq!(
        by_id["a-array"].quads,
        vec![vec![1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0]]
    );
    assert_eq!(by_id["a-empty-array"].page_index, 3);
    assert!(by_id["a-empty-array"].quads.is_empty());
    assert_eq!(
        by_id["a-pages"]
            .pages
            .iter()
            .map(|page| page.page_index)
            .collect::<Vec<_>>(),
        vec![0, 4]
    );
    assert_eq!(by_id["a-pages"].page_index, 0);
    assert_eq!(by_id["a-pages"].quads, vec![vec![9.0; 8]]);
    assert_eq!(by_id["a-empty-pages"].page_index, 6);
    assert!(by_id["a-empty-pages"].quads.is_empty());
}

fn agent_input(conversation_id: Option<&str>, attachment_id: Option<&str>) -> AgentAnnotationInput {
    AgentAnnotationInput {
        attachment_id: attachment_id.map(str::to_owned),
        page_index: 1,
        kind: "highlight".to_owned(),
        color: "#AABBCC".to_owned(),
        quads: vec![vec![1.0, 2.0, 3.0, 2.0, 3.0, 4.0, 1.0, 4.0]],
        pages: None,
        quote: "  Agent quote  ".to_owned(),
        note: "  Agent note  ".to_owned(),
        conversation_id: conversation_id.map(str::to_owned),
        run_id: Some("run-1".to_owned()),
        tool_call_id: Some("tool-1".to_owned()),
    }
}

#[tokio::test]
async fn user_annotations_default_to_confirmed_and_store_attachment_id() {
    let (_temp, storage, pool) = seeded_storage().await;
    let annotated = storage
        .create_annotation("paper-1", &with(payload(), "attachmentId", json!("att-1")))
        .await
        .unwrap();
    assert_eq!(annotated.attachment_id.as_deref(), Some("att-1"));
    assert_eq!(annotated.source, "user");
    assert_eq!(annotated.status, "confirmed");
    assert_eq!(annotated.conversation_id, None);
    assert_eq!(annotated.run_id, None);
    assert_eq!(annotated.tool_call_id, None);

    let unattached = storage
        .create_annotation("paper-1", &payload())
        .await
        .unwrap();
    assert_eq!(unattached.attachment_id, None);

    sqlx::query(
        "INSERT INTO pdf_annotations (id, paper_id, page_index, kind, color, quads_json, quote, \
         prefix, suffix, note, created_at, updated_at) VALUES ('legacy', 'paper-1', 3, \
         'highlight', '#112233', '[[1,2,3,4,5,6,7,8]]', '', '', '', '', \
         '2026-12-20T00:00:00Z', '2026-12-20T00:00:00Z')",
    )
    .execute(&pool)
    .await
    .unwrap();

    let all = storage
        .list_annotations_filtered("paper-1", None, true)
        .await
        .unwrap();
    let legacy = all.iter().find(|item| item.id == "legacy").unwrap();
    assert_eq!(legacy.source, "user");
    assert_eq!(legacy.status, "confirmed");
    assert_eq!(legacy.attachment_id, None);
    assert_eq!(legacy.conversation_id, None);

    let attached = storage
        .list_annotations_filtered("paper-1", Some("att-1"), false)
        .await
        .unwrap();
    assert_eq!(attached, vec![annotated]);
    assert!(
        storage
            .list_annotations_filtered("paper-1", Some("att-2"), false)
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn creates_pending_agent_annotations_and_updates_status() {
    let (_temp, storage, _pool) = seeded_storage().await;
    let first_quads = vec![vec![10.0, 20.0, 110.0, 20.0, 110.0, 36.0, 10.0, 36.0]];
    let mut input = agent_input(Some("conv-1"), Some("att-1"));
    input.page_index = 0;
    input.quads = first_quads.clone();
    input.pages = Some(vec![
        AnnotationPage {
            page_index: 2,
            quads: vec![vec![1.0, 2.0, 3.0, 2.0, 3.0, 4.0, 1.0, 4.0]],
        },
        AnnotationPage {
            page_index: 0,
            quads: first_quads,
        },
    ]);

    let created = storage
        .create_agent_annotation("paper-1", &input)
        .await
        .unwrap();
    assert_eq!(created.source, "agent");
    assert_eq!(created.status, "pending");
    assert_eq!(created.attachment_id.as_deref(), Some("att-1"));
    assert_eq!(created.conversation_id.as_deref(), Some("conv-1"));
    assert_eq!(created.run_id.as_deref(), Some("run-1"));
    assert_eq!(created.tool_call_id.as_deref(), Some("tool-1"));
    assert_eq!(created.color, "#aabbcc");
    assert_eq!(created.quote, "Agent quote");
    assert_eq!(created.note, "Agent note");
    assert_eq!(created.prefix, "");
    assert_eq!(created.suffix, "");
    assert_eq!(
        created
            .pages
            .iter()
            .map(|page| page.page_index)
            .collect::<Vec<_>>(),
        vec![0, 2]
    );

    let listed = storage.list_annotations("paper-1").await.unwrap();
    assert_eq!(listed, vec![created.clone()]);
    assert_eq!(
        storage
            .list_annotations_filtered("paper-1", Some("att-1"), false)
            .await
            .unwrap(),
        vec![created.clone()]
    );
    assert_eq!(
        storage
            .list_agent_pending_annotations("paper-1", Some("conv-1"))
            .await
            .unwrap(),
        vec![created.clone()]
    );
    assert!(
        storage
            .list_agent_pending_annotations("paper-1", Some("conv-2"))
            .await
            .unwrap()
            .is_empty()
    );

    assert!(matches!(
        storage
            .set_annotation_status("paper-1", &created.id, "approved")
            .await,
        Err(AnnotationError::Validation(message)) if message == "status 必须是 pending、confirmed 或 discarded"
    ));
    assert!(matches!(
        storage
            .set_annotation_status("paper-2", &created.id, "confirmed")
            .await,
        Err(AnnotationError::NotFound(message)) if message == "标注不存在"
    ));

    let confirmed = storage
        .set_annotation_status("paper-1", &created.id, "confirmed")
        .await
        .unwrap();
    assert_eq!(confirmed.status, "confirmed");
    assert_eq!(confirmed.source, "agent");
    assert_eq!(confirmed.attachment_id.as_deref(), Some("att-1"));
    assert_eq!(confirmed.conversation_id.as_deref(), Some("conv-1"));
    assert!(
        storage
            .list_agent_pending_annotations("paper-1", None)
            .await
            .unwrap()
            .is_empty()
    );

    let discarded = storage
        .set_annotation_status("paper-1", &created.id, "discarded")
        .await
        .unwrap();
    assert_eq!(discarded.status, "discarded");
    assert!(
        storage
            .list_annotations("paper-1")
            .await
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        storage
            .list_annotations_filtered("paper-1", Some("att-1"), true)
            .await
            .unwrap(),
        vec![discarded]
    );
}

#[tokio::test]
async fn resolves_agent_annotations_in_bulk_and_hides_discarded() {
    let (_temp, storage, _pool) = seeded_storage().await;
    let user = storage
        .create_annotation("paper-1", &payload())
        .await
        .unwrap();
    let mut first = agent_input(Some("conv-a"), Some("att-1"));
    first.page_index = 1;
    let mut second = agent_input(Some("conv-a"), Some("att-1"));
    second.page_index = 2;
    let mut third = agent_input(Some("conv-b"), Some("att-1"));
    third.page_index = 3;

    let pending_a = storage
        .create_agent_annotation("paper-1", &first)
        .await
        .unwrap();
    let pending_b = storage
        .create_agent_annotation("paper-1", &second)
        .await
        .unwrap();
    let pending_c = storage
        .create_agent_annotation("paper-1", &third)
        .await
        .unwrap();

    assert!(matches!(
        storage
            .resolve_agent_annotations("paper-1", "approve", None, None)
            .await,
        Err(AnnotationError::Validation(message)) if message == "action 必须是 keep 或 discard"
    ));
    assert!(matches!(
        storage
            .resolve_agent_annotations("missing", "keep", None, None)
            .await,
        Err(AnnotationError::NotFound(message)) if message == "论文不存在"
    ));

    let selected = vec![pending_a.id.clone(), user.id.clone()];
    let kept = storage
        .resolve_agent_annotations("paper-1", "keep", Some(&selected), Some("conv-a"))
        .await
        .unwrap();
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].id, pending_a.id);
    assert_eq!(kept[0].status, "confirmed");

    let unchanged = storage
        .resolve_agent_annotations("paper-1", "discard", Some(&selected), None)
        .await
        .unwrap();
    assert!(unchanged.is_empty());

    let discarded = storage
        .resolve_agent_annotations("paper-1", "discard", None, Some("conv-a"))
        .await
        .unwrap();
    assert_eq!(discarded.len(), 1);
    assert_eq!(discarded[0].id, pending_b.id);
    assert_eq!(discarded[0].status, "discarded");

    let remaining = storage
        .list_agent_pending_annotations("paper-1", None)
        .await
        .unwrap();
    assert_eq!(remaining.len(), 1);
    assert_eq!(remaining[0].id, pending_c.id);

    let empty: Vec<String> = Vec::new();
    assert!(
        storage
            .resolve_agent_annotations("paper-1", "discard", Some(&empty), None)
            .await
            .unwrap()
            .is_empty()
    );

    let visible = storage.list_annotations("paper-1").await.unwrap();
    assert_eq!(
        visible
            .iter()
            .map(|item| item.id.as_str())
            .collect::<Vec<_>>(),
        vec![
            user.id.as_str(),
            pending_a.id.as_str(),
            pending_c.id.as_str()
        ]
    );
    assert_eq!(
        visible
            .iter()
            .find(|item| item.id == user.id)
            .unwrap()
            .status,
        "confirmed"
    );
    let all = storage
        .list_annotations_filtered("paper-1", None, true)
        .await
        .unwrap();
    assert_eq!(all.len(), 4);
}

#[tokio::test]
async fn validates_agent_annotation_inputs() {
    let (_temp, storage, _pool) = seeded_storage().await;
    let base = agent_input(Some("conv-1"), Some("att-1"));
    let cases = vec![
        (
            AgentAnnotationInput {
                kind: "ink".to_owned(),
                ..base.clone()
            },
            "kind 必须是 highlight、underline 或 strikeout",
        ),
        (
            AgentAnnotationInput {
                color: "red".to_owned(),
                ..base.clone()
            },
            "颜色必须是 #RRGGBB 格式",
        ),
        (
            AgentAnnotationInput {
                page_index: -1,
                ..base.clone()
            },
            "pageIndex 必须是非负整数",
        ),
        (
            AgentAnnotationInput {
                quads: Vec::new(),
                ..base.clone()
            },
            "quads 必须是非空数组",
        ),
        (
            AgentAnnotationInput {
                quads: vec![vec![1.0; 7]],
                ..base.clone()
            },
            "每个 quad 必须包含 8 个坐标值",
        ),
        (
            AgentAnnotationInput {
                quads: vec![vec![1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, -1.0]],
                ..base.clone()
            },
            "quad 坐标超出有效范围",
        ),
        (
            AgentAnnotationInput {
                quads: vec![vec![1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, f64::NAN]],
                ..base.clone()
            },
            "quad 坐标超出有效范围",
        ),
        (
            AgentAnnotationInput {
                quote: "x".repeat(4001),
                ..base.clone()
            },
            "quote 不能超过 4000 个字符",
        ),
        (
            AgentAnnotationInput {
                note: "x".repeat(10001),
                ..base.clone()
            },
            "note 不能超过 10000 个字符",
        ),
        (
            AgentAnnotationInput {
                attachment_id: Some("x".repeat(129)),
                ..base.clone()
            },
            "attachmentId 不能超过 128 个字符",
        ),
        (
            AgentAnnotationInput {
                conversation_id: Some("x".repeat(129)),
                ..base.clone()
            },
            "conversationId 不能超过 128 个字符",
        ),
        (
            AgentAnnotationInput {
                run_id: Some("x".repeat(129)),
                ..base.clone()
            },
            "runId 不能超过 128 个字符",
        ),
        (
            AgentAnnotationInput {
                tool_call_id: Some("x".repeat(129)),
                ..base.clone()
            },
            "toolCallId 不能超过 128 个字符",
        ),
        (
            AgentAnnotationInput {
                pages: Some(Vec::new()),
                ..base.clone()
            },
            "pages 必须是非空数组",
        ),
        (
            AgentAnnotationInput {
                pages: Some(vec![AnnotationPage {
                    page_index: base.page_index + 1,
                    quads: base.quads.clone(),
                }]),
                ..base.clone()
            },
            "pages 首页必须与 pageIndex/quads 一致",
        ),
        (
            AgentAnnotationInput {
                pages: Some(vec![
                    AnnotationPage {
                        page_index: base.page_index,
                        quads: base.quads.clone(),
                    },
                    AnnotationPage {
                        page_index: base.page_index,
                        quads: base.quads.clone(),
                    },
                ]),
                ..base.clone()
            },
            "pages 不能包含重复页码",
        ),
    ];
    for (case, expected) in cases {
        let error = storage
            .create_agent_annotation("paper-1", &case)
            .await
            .unwrap_err();
        assert!(
            matches!(error, AnnotationError::Validation(message) if message == expected),
            "expected {expected:?}"
        );
    }

    assert!(matches!(
        storage.create_agent_annotation("missing", &base).await,
        Err(AnnotationError::NotFound(message)) if message == "论文不存在"
    ));

    let created = storage
        .create_agent_annotation("paper-1", &base)
        .await
        .unwrap();
    assert_eq!(created.status, "pending");

    let blank_attachment = AgentAnnotationInput {
        attachment_id: Some("   ".to_owned()),
        ..base
    };
    let created_without_attachment = storage
        .create_agent_annotation("paper-1", &blank_attachment)
        .await
        .unwrap();
    assert_eq!(created_without_attachment.attachment_id, None);
}

#[tokio::test]
async fn pending_agent_annotations_are_ordered_and_resolution_respects_filters() {
    let (_temp, storage, _pool) = seeded_storage().await;
    let mut later_page = agent_input(Some("conv-a"), Some("att-1"));
    later_page.page_index = 4;
    let mut earlier_page = agent_input(Some("conv-a"), Some("att-1"));
    earlier_page.page_index = 1;
    let mut other_conversation = agent_input(Some("conv-b"), Some("att-1"));
    other_conversation.page_index = 2;

    let later = storage
        .create_agent_annotation("paper-1", &later_page)
        .await
        .unwrap();
    let earlier = storage
        .create_agent_annotation("paper-1", &earlier_page)
        .await
        .unwrap();
    let other = storage
        .create_agent_annotation("paper-1", &other_conversation)
        .await
        .unwrap();

    let pending = storage
        .list_agent_pending_annotations("paper-1", None)
        .await
        .unwrap();
    assert_eq!(
        pending
            .iter()
            .map(|annotation| annotation.id.as_str())
            .collect::<Vec<_>>(),
        vec![earlier.id.as_str(), other.id.as_str(), later.id.as_str()]
    );

    let selected = vec![other.id.clone()];
    let resolved = storage
        .resolve_agent_annotations("paper-1", "keep", Some(&selected), Some("conv-a"))
        .await
        .unwrap();
    assert!(resolved.is_empty());
    assert_eq!(
        storage
            .list_agent_pending_annotations("paper-1", Some("conv-b"))
            .await
            .unwrap(),
        vec![other]
    );
}

#[tokio::test]
async fn discards_only_pending_agent_annotations_for_a_deleted_conversation() {
    let (_temp, storage, _pool) = seeded_storage().await;
    let mut first = agent_input(Some("conv-delete"), Some("att-1"));
    first.page_index = 0;
    let mut second = agent_input(Some("conv-delete"), Some("att-1"));
    second.page_index = 1;
    let mut other = agent_input(Some("conv-keep"), Some("att-1"));
    other.page_index = 2;

    let confirmed = storage
        .create_agent_annotation("paper-1", &first)
        .await
        .unwrap();
    let pending = storage
        .create_agent_annotation("paper-1", &second)
        .await
        .unwrap();
    let untouched = storage
        .create_agent_annotation("paper-1", &other)
        .await
        .unwrap();
    storage
        .resolve_agent_annotations(
            "paper-1",
            "keep",
            Some(std::slice::from_ref(&confirmed.id)),
            Some("conv-delete"),
        )
        .await
        .unwrap();

    let affected = storage
        .discard_pending_agent_annotations("conv-delete")
        .await
        .unwrap();
    assert_eq!(affected, 1);
    assert_eq!(
        storage
            .discard_pending_agent_annotations("   ")
            .await
            .unwrap(),
        0
    );

    let all = storage
        .list_annotations_filtered("paper-1", None, true)
        .await
        .unwrap();
    let status_of = |id: &str| {
        all.iter()
            .find(|annotation| annotation.id == id)
            .map(|annotation| annotation.status.as_str())
    };
    assert_eq!(status_of(&confirmed.id), Some("confirmed"));
    assert_eq!(status_of(&pending.id), Some("discarded"));
    assert_eq!(status_of(&untouched.id), Some("pending"));
}
