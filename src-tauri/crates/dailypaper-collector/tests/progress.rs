use dailypaper_collector::{CollectionProgress, ProviderReport};

#[test]
fn tracks_sources_stages_completion_and_failures() {
    let progress = CollectionProgress::with_sources(["europepmc".to_owned(), "pubmed".to_owned()]);
    let snapshot = progress.snapshot();
    assert!(snapshot.active);
    assert_eq!(snapshot.stage, "collecting");
    assert_eq!(snapshot.percent, 5);
    assert_eq!(snapshot.sources.len(), 2);
    assert_eq!(snapshot.sources[0].status, "pending");
    assert_eq!(snapshot.sources[0].message, "等待检索");
    assert!(!snapshot.started_at.is_empty());

    progress.begin_source("europepmc");
    let snapshot = progress.snapshot();
    assert_eq!(snapshot.sources[0].status, "running");
    assert_eq!(snapshot.sources[0].message, "开始检索…");
    assert_eq!(snapshot.sources[0].percent, 5);
    assert_eq!(snapshot.percent, 7);

    progress.update_source("europepmc", Some(120), Some("检索中"), Some(12), Some(3));
    let snapshot = progress.snapshot();
    assert_eq!(snapshot.sources[0].percent, 99);
    assert_eq!(snapshot.sources[0].raw_hits, 12);
    assert_eq!(snapshot.sources[0].candidates, 3);
    assert_eq!(snapshot.sources[0].message, "检索中");
    assert!(snapshot.percent > 40);

    progress.finish_source(&ProviderReport {
        source: "europepmc".to_owned(),
        requests: 2,
        raw_hits: 7,
        skipped_known: 0,
        candidates: vec![],
        error: None,
    });
    let snapshot = progress.snapshot();
    assert_eq!(snapshot.sources[0].status, "done");
    assert_eq!(snapshot.sources[0].percent, 100);
    assert_eq!(snapshot.sources[0].raw_hits, 7);
    assert_eq!(snapshot.sources[0].message, "完成：命中 7 条，候选 0 篇");
    assert_eq!(snapshot.percent, 45);

    progress.finish_source(&ProviderReport {
        source: "pubmed".to_owned(),
        requests: 1,
        raw_hits: 0,
        skipped_known: 0,
        candidates: vec![],
        error: Some("超时".to_owned()),
    });
    let snapshot = progress.snapshot();
    assert_eq!(snapshot.sources[1].status, "failed");
    assert_eq!(snapshot.sources[1].error.as_deref(), Some("超时"));
    assert_eq!(snapshot.sources[1].message, "失败：超时");
    assert_eq!(snapshot.sources[1].percent, 100);

    progress.set_stage("deduplicating", "正在去重并核对已有论文…", Some(90));
    let snapshot = progress.snapshot();
    assert_eq!(snapshot.stage, "deduplicating");
    assert_eq!(snapshot.percent, 90);
    progress.set_stage("saving", "正在写入本地论文库…", Some(150));
    assert_eq!(progress.snapshot().percent, 100);

    progress.complete("采集完成：新增 2 篇候选，已入池");
    let snapshot = progress.snapshot();
    assert!(!snapshot.active);
    assert_eq!(snapshot.stage, "done");
    assert_eq!(snapshot.percent, 100);
    assert_eq!(snapshot.message, "采集完成：新增 2 篇候选，已入池");
    assert!(!progress.is_active());
}

#[test]
fn fail_marks_unfinished_sources_and_keeps_finished_ones() {
    let progress = CollectionProgress::new();
    progress.set_sources(["europepmc".to_owned(), "pubmed".to_owned()]);
    progress.begin_source("europepmc");
    progress.finish_source(&ProviderReport {
        source: "europepmc".to_owned(),
        requests: 1,
        raw_hits: 1,
        skipped_known: 0,
        candidates: vec![],
        error: None,
    });

    progress.fail("来源全部失败");
    let snapshot = progress.snapshot();
    assert!(!snapshot.active);
    assert_eq!(snapshot.stage, "failed");
    assert_eq!(snapshot.message, "来源全部失败");
    assert_eq!(snapshot.sources[0].status, "done");
    assert_eq!(snapshot.sources[1].status, "failed");
    assert_eq!(snapshot.sources[1].error.as_deref(), Some("来源全部失败"));
    assert_eq!(snapshot.sources[1].message, "失败：来源全部失败");
}

#[test]
fn notifies_listener_for_updates_with_monotonic_progress() {
    use std::sync::{Arc, Mutex};

    let progress = CollectionProgress::new();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let captured = Arc::clone(&seen);
    progress.set_listener(Arc::new(move |snapshot| {
        captured.lock().unwrap().push(snapshot);
    }));

    {
        let snapshots = seen.lock().unwrap();
        assert_eq!(snapshots.len(), 1);
        assert_eq!(snapshots[0].stage, "starting");
        assert!(snapshots[0].active);
    }

    progress.set_sources(["europepmc".to_owned(), "pubmed".to_owned()]);
    progress.begin_source("europepmc");
    progress.update_source(
        "europepmc",
        Some(40),
        Some("Europe PMC 第 1 页：命中 3 条，候选 2 篇"),
        Some(3),
        Some(2),
    );
    progress.complete("采集完成");

    let snapshots = seen.lock().unwrap();
    assert!(snapshots.len() >= 5);
    let percents = snapshots
        .iter()
        .map(|item| item.percent)
        .collect::<Vec<_>>();
    assert!(
        percents.windows(2).all(|pair| pair[0] <= pair[1]),
        "progress should not regress: {percents:?}"
    );
    let source_event = snapshots
        .iter()
        .find(|item| {
            item.sources
                .first()
                .is_some_and(|source| source.percent == 40)
        })
        .expect("source progress update should be emitted");
    let source = &source_event.sources[0];
    assert_eq!(source.status, "running");
    assert_eq!(source.message, "Europe PMC 第 1 页：命中 3 条，候选 2 篇");
    assert_eq!(source.raw_hits, 3);
    assert_eq!(source.candidates, 2);
    let last = snapshots.last().unwrap();
    assert!(!last.active);
    assert_eq!(last.stage, "done");
    assert_eq!(last.percent, 100);
}

#[test]
fn merges_concurrent_source_updates_without_regressing_counts() {
    use std::sync::{Arc, Mutex};
    use std::thread;

    let progress = Arc::new(CollectionProgress::with_sources(["europepmc".to_owned()]));
    let seen = Arc::new(Mutex::new(Vec::new()));
    let captured = Arc::clone(&seen);
    progress.set_listener(Arc::new(move |snapshot| {
        captured.lock().unwrap().push(snapshot);
    }));

    let mut handles = Vec::new();
    for worker in 1..=8u32 {
        let progress = Arc::clone(&progress);
        handles.push(thread::spawn(move || {
            progress.update_source(
                "europepmc",
                Some(worker as i32 * 10),
                Some(&format!("worker {worker}")),
                Some(worker * 2),
                Some(worker),
            );
        }));
    }
    for handle in handles {
        handle.join().unwrap();
    }

    let snapshot = progress.snapshot();
    assert_eq!(snapshot.sources[0].percent, 80);
    assert_eq!(snapshot.sources[0].raw_hits, 16);
    assert_eq!(snapshot.sources[0].candidates, 8);
    let snapshots = seen.lock().unwrap();
    assert_eq!(snapshots.len(), 9);
    assert_eq!(snapshots.last().unwrap().sources[0].raw_hits, 16);
}
