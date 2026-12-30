use std::time::Duration;

use dailypaper_browser::{
    CacheLimits, CachedPage, PageCache, PageExtraction, PageMode, PublisherId, cache_key,
};
use tempfile::tempdir;

fn page(
    publisher: PublisherId,
    mode: PageMode,
    url: &str,
    fetched_at_unix: u64,
    expires_at_unix: u64,
) -> CachedPage {
    CachedPage {
        publisher,
        mode,
        url: url.to_owned(),
        final_url: url.to_owned(),
        fetched_at_unix,
        expires_at_unix,
        extraction: PageExtraction {
            title: Some("Cached title".to_owned()),
            ..PageExtraction::default()
        },
    }
}

fn small_limits(max_entries: usize) -> CacheLimits {
    CacheLimits {
        max_entries,
        max_total_bytes: 1024 * 1024,
        max_entry_bytes: 256 * 1024,
    }
}

#[test]
fn cache_honors_ttl_and_prunes_expired_entries() {
    let mut cache = PageCache::new(small_limits(10));
    let url = "https://www.mdpi.com/2073-4425/18/1/48";
    assert!(cache.insert(page(PublisherId::Mdpi, PageMode::Article, url, 10, 100), 10));
    let key = cache_key(PublisherId::Mdpi, PageMode::Article, url);
    assert!(cache.get(&key, 99).is_some());
    assert!(cache.get(&key, 100).is_none());
    assert!(cache.is_empty());

    cache.insert(page(PublisherId::Mdpi, PageMode::Article, url, 10, 100), 10);
    assert_eq!(cache.prune_expired(100), 1);
    assert_eq!(cache.total_bytes(), 0);
}

#[test]
fn cache_evicts_oldest_entries_to_stay_within_limits() {
    let mut cache = PageCache::new(small_limits(2));
    let first = "https://www.mdpi.com/2073-4425/18/1/1";
    let second = "https://www.mdpi.com/2073-4425/18/1/2";
    let third = "https://www.mdpi.com/2073-4425/18/1/3";
    assert!(cache.insert(
        page(PublisherId::Mdpi, PageMode::Article, first, 1, 1000),
        1
    ));
    assert!(cache.insert(
        page(PublisherId::Mdpi, PageMode::Article, second, 2, 1000),
        2
    ));
    assert!(cache.insert(
        page(PublisherId::Mdpi, PageMode::Article, third, 3, 1000),
        3
    ));
    assert_eq!(cache.len(), 2);
    assert!(
        cache
            .get(&cache_key(PublisherId::Mdpi, PageMode::Article, first), 4)
            .is_none()
    );
    assert!(
        cache
            .get(&cache_key(PublisherId::Mdpi, PageMode::Article, second), 4)
            .is_some()
    );
    assert!(
        cache
            .get(&cache_key(PublisherId::Mdpi, PageMode::Article, third), 4)
            .is_some()
    );
}

#[test]
fn cache_rejects_entries_over_entry_or_total_limits() {
    let mut cache = PageCache::new(CacheLimits {
        max_entries: 10,
        max_total_bytes: 128,
        max_entry_bytes: 128,
    });
    let url = "https://www.mdpi.com/2073-4425/18/1/48";
    assert!(!cache.insert(page(PublisherId::Mdpi, PageMode::Article, url, 1, 1000), 1));
    assert!(cache.is_empty());
}

#[test]
fn cache_round_trips_and_sets_private_permissions() {
    let directory = tempdir().unwrap();
    let path = directory.path().join("private").join("browser-cache.json");
    let limits = small_limits(10);
    let mut cache = PageCache::new(limits);
    let url = "https://www.frontiersin.org/articles/10.3389/fpls.2026.1/full";
    let entry = page(PublisherId::Frontiers, PageMode::Article, url, 100, 500);
    assert!(cache.insert(entry.clone(), 100));
    cache.save_to_path(&path).unwrap();

    let loaded = PageCache::load_from_path_at(&path, limits, 200).unwrap();
    assert_eq!(loaded.len(), 1);
    let key = cache_key(PublisherId::Frontiers, PageMode::Article, url);
    assert_eq!(loaded.clone().get(&key, 200), Some(entry));

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert_eq!(
            std::fs::metadata(path.parent().unwrap())
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o700
        );
    }
}

#[test]
fn cache_load_drops_expired_entries_and_corrupt_files() {
    let directory = tempdir().unwrap();
    let path = directory.path().join("browser-cache.json");
    let limits = small_limits(10);
    let mut cache = PageCache::new(limits);
    let expired = "https://www.mdpi.com/2073-4425/18/1/1";
    let live = "https://www.mdpi.com/2073-4425/18/1/2";
    cache.insert(
        page(PublisherId::Mdpi, PageMode::Article, expired, 10, 100),
        10,
    );
    cache.insert(
        page(PublisherId::Mdpi, PageMode::Article, live, 10, 500),
        10,
    );
    cache.save_to_path(&path).unwrap();
    assert_eq!(
        PageCache::load_from_path_at(&path, limits, 200)
            .unwrap()
            .len(),
        1
    );

    std::fs::write(&path, b"{not valid json").unwrap();
    assert!(PageCache::load_from_path(&path, limits).unwrap().is_empty());
}

#[test]
fn cache_refuses_symlink_targets() {
    #[cfg(unix)]
    {
        let directory = tempdir().unwrap();
        let target = directory.path().join("target.json");
        let link = directory.path().join("cache.json");
        std::fs::write(&target, b"{}").unwrap();
        std::os::unix::fs::symlink(&target, &link).unwrap();
        let cache = PageCache::new(small_limits(2));
        assert!(PageCache::load_from_path(&link, small_limits(2)).is_err());
        assert!(cache.save_to_path(&link).is_err());
    }
}

#[test]
fn cache_key_normalizes_fragments() {
    let left = cache_key(
        PublisherId::Mdpi,
        PageMode::Article,
        "https://www.mdpi.com/2073-4425/18/1/48#top",
    );
    let right = cache_key(
        PublisherId::Mdpi,
        PageMode::Article,
        "https://www.mdpi.com/2073-4425/18/1/48",
    );
    assert_eq!(left, right);
    assert_eq!(
        PageMode::Article.default_cache_ttl_secs(),
        Duration::from_secs(12 * 3600).as_secs()
    );
}
