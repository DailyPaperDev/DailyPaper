use std::{
    collections::BTreeMap,
    fs,
    io::Write,
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

use dailypaper_paths::{set_private_directory_permissions, set_private_file_permissions};
use serde::{Deserialize, Serialize};
use url::Url;

use crate::{BrowserError, PageExtraction, PageMode, PublisherId};

const CACHE_VERSION: u32 = 1;
const DEFAULT_MAX_ENTRIES: usize = 200;
const DEFAULT_MAX_TOTAL_BYTES: usize = 32 * 1024 * 1024;
const DEFAULT_MAX_ENTRY_BYTES: usize = 2 * 1024 * 1024;
static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CacheLimits {
    pub max_entries: usize,
    pub max_total_bytes: usize,
    pub max_entry_bytes: usize,
}

impl Default for CacheLimits {
    fn default() -> Self {
        Self {
            max_entries: DEFAULT_MAX_ENTRIES,
            max_total_bytes: DEFAULT_MAX_TOTAL_BYTES,
            max_entry_bytes: DEFAULT_MAX_ENTRY_BYTES,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CachedPage {
    pub publisher: PublisherId,
    pub mode: PageMode,
    pub url: String,
    pub final_url: String,
    pub fetched_at_unix: u64,
    pub expires_at_unix: u64,
    pub extraction: PageExtraction,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CacheFile {
    version: u32,
    entries: Vec<CachedPage>,
}

#[derive(Clone, Debug)]
pub struct PageCache {
    limits: CacheLimits,
    entries: BTreeMap<String, CachedPage>,
    total_bytes: usize,
}

impl Default for PageCache {
    fn default() -> Self {
        Self::new(CacheLimits::default())
    }
}

impl PageCache {
    pub fn new(limits: CacheLimits) -> Self {
        Self {
            limits,
            entries: BTreeMap::new(),
            total_bytes: 0,
        }
    }

    pub fn get(&mut self, key: &str, now_unix: u64) -> Option<CachedPage> {
        let expired = self
            .entries
            .get(key)
            .is_some_and(|page| page.expires_at_unix <= now_unix);
        if expired {
            self.remove_entry(key);
            return None;
        }
        self.entries.get(key).cloned()
    }

    pub fn insert(&mut self, page: CachedPage, now_unix: u64) -> bool {
        self.prune_expired(now_unix);
        let Ok(encoded) = serde_json::to_vec(&page) else {
            return false;
        };
        let size = encoded.len();
        if self.limits.max_entries == 0
            || self.limits.max_total_bytes == 0
            || size > self.limits.max_entry_bytes
            || size > self.limits.max_total_bytes
        {
            return false;
        }
        let key = cache_key(page.publisher, page.mode, &page.url);
        self.remove_entry(&key);
        let inserted_key = key.clone();
        self.entries.insert(key, page);
        self.total_bytes = self.total_bytes.saturating_add(size);
        self.evict_to_limits();
        self.entries.contains_key(&inserted_key)
    }

    pub fn prune_expired(&mut self, now_unix: u64) -> usize {
        let expired = self
            .entries
            .iter()
            .filter(|(_, page)| page.expires_at_unix <= now_unix)
            .map(|(key, _)| key.clone())
            .collect::<Vec<_>>();
        for key in &expired {
            self.remove_entry(key);
        }
        expired.len()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn total_bytes(&self) -> usize {
        self.total_bytes
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.total_bytes = 0;
    }

    pub fn load_from_path(path: &Path, limits: CacheLimits) -> Result<Self, BrowserError> {
        Self::load_from_path_at(path, limits, current_unix())
    }

    pub fn load_from_path_at(
        path: &Path,
        limits: CacheLimits,
        now_unix: u64,
    ) -> Result<Self, BrowserError> {
        let metadata = match fs::symlink_metadata(path) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Self::new(limits));
            }
            Err(error) => return Err(BrowserError::Cache(error.to_string())),
        };
        if metadata.file_type().is_symlink() || !metadata.is_file() {
            return Err(BrowserError::Cache("缓存路径不是普通文件".to_owned()));
        }
        let raw =
            fs::read_to_string(path).map_err(|error| BrowserError::Cache(error.to_string()))?;
        let Ok(file) = serde_json::from_str::<CacheFile>(&raw) else {
            return Ok(Self::new(limits));
        };
        if file.version != CACHE_VERSION {
            return Ok(Self::new(limits));
        }
        let mut cache = Self::new(limits);
        for page in file.entries {
            cache.insert_without_prune(page);
        }
        cache.prune_expired(now_unix);
        cache.evict_to_limits();
        Ok(cache)
    }

    pub fn save_to_path(&self, path: &Path) -> Result<(), BrowserError> {
        if let Ok(metadata) = fs::symlink_metadata(path)
            && (metadata.file_type().is_symlink() || !metadata.is_file())
        {
            return Err(BrowserError::Cache("缓存路径不是普通文件".to_owned()));
        }
        let parent = path
            .parent()
            .ok_or_else(|| BrowserError::Cache("缓存路径缺少父目录".to_owned()))?;
        fs::create_dir_all(parent).map_err(|error| BrowserError::Cache(error.to_string()))?;
        set_private_directory_permissions(parent)
            .map_err(|error| BrowserError::Cache(error.to_string()))?;
        let file = CacheFile {
            version: CACHE_VERSION,
            entries: self.entries.values().cloned().collect(),
        };
        let mut payload =
            serde_json::to_vec(&file).map_err(|error| BrowserError::Cache(error.to_string()))?;
        payload.push(b'\n');
        atomic_write(path, parent, &payload)
    }

    fn insert_without_prune(&mut self, page: CachedPage) {
        let Ok(encoded) = serde_json::to_vec(&page) else {
            return;
        };
        let size = encoded.len();
        if self.limits.max_entries == 0
            || self.limits.max_total_bytes == 0
            || size > self.limits.max_entry_bytes
            || size > self.limits.max_total_bytes
        {
            return;
        }
        let key = cache_key(page.publisher, page.mode, &page.url);
        self.remove_entry(&key);
        self.entries.insert(key, page);
        self.total_bytes = self.total_bytes.saturating_add(size);
    }

    fn evict_to_limits(&mut self) {
        while self.entries.len() > self.limits.max_entries
            || self.total_bytes > self.limits.max_total_bytes
        {
            let Some(oldest_key) = self
                .entries
                .iter()
                .min_by_key(|(key, page)| (page.fetched_at_unix, key.as_str()))
                .map(|(key, _)| key.clone())
            else {
                break;
            };
            self.remove_entry(&oldest_key);
        }
    }

    fn remove_entry(&mut self, key: &str) {
        if let Some(page) = self.entries.remove(key)
            && let Ok(encoded) = serde_json::to_vec(&page)
        {
            self.total_bytes = self.total_bytes.saturating_sub(encoded.len());
        }
    }
}

fn current_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

pub fn cache_key(publisher: PublisherId, mode: PageMode, url: &str) -> String {
    let normalized = Url::parse(url)
        .map(|mut parsed| {
            parsed.set_fragment(None);
            parsed.to_string()
        })
        .unwrap_or_else(|_| url.trim().to_owned());
    format!("{}|{}|{}", publisher.as_str(), mode.as_str(), normalized)
}

fn atomic_write(path: &Path, parent: &Path, payload: &[u8]) -> Result<(), BrowserError> {
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| BrowserError::Cache("缓存文件名无效".to_owned()))?;
    let temporary = parent.join(format!(
        ".{file_name}.{}.{}.tmp",
        std::process::id(),
        TEMP_COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    let result = (|| -> Result<(), BrowserError> {
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)
            .map_err(|error| BrowserError::Cache(error.to_string()))?;
        file.write_all(payload)
            .map_err(|error| BrowserError::Cache(error.to_string()))?;
        file.flush()
            .map_err(|error| BrowserError::Cache(error.to_string()))?;
        file.sync_all()
            .map_err(|error| BrowserError::Cache(error.to_string()))?;
        drop(file);
        set_private_file_permissions(&temporary)
            .map_err(|error| BrowserError::Cache(error.to_string()))?;
        fs::rename(&temporary, path).map_err(|error| BrowserError::Cache(error.to_string()))?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}
