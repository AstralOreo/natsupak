//! Parallel, hash-verified downloads with throttled progress reporting.
//!
//! Files are written to `<dest>.part`, verified against their expected SHA-1
//! and size, and only then renamed into place, so a destination path either
//! holds a complete, verified file or nothing at all.

use std::{
    collections::HashSet,
    ffi::OsString,
    io,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

use futures::{StreamExt, stream};
use serde::de::DeserializeOwned;
use sha1::{Digest, Sha1};
use tokio::io::AsyncWriteExt;

pub const USER_AGENT: &str = concat!("Natsupak/", env!("CARGO_PKG_VERSION"));

/// Minimum time between two progress callbacks (the final one is always sent).
const PROGRESS_INTERVAL: Duration = Duration::from_millis(100);

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("request to {url} failed: {source}")]
    Http {
        url: String,
        #[source]
        source: reqwest::Error,
    },
    #[error("{path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("hash mismatch for {url}: expected {expected}, got {actual}")]
    HashMismatch {
        url: String,
        expected: String,
        actual: String,
    },
    #[error("invalid JSON from {url}: {source}")]
    Json {
        url: String,
        #[source]
        source: serde_json::Error,
    },
    #[error("{failed} of {total} downloads failed; first error: {first}")]
    Batch {
        failed: usize,
        total: usize,
        first: Box<Error>,
    },
}

impl Error {
    pub fn io(path: &Path, source: io::Error) -> Self {
        Self::Io {
            path: path.to_owned(),
            source,
        }
    }

    fn retryable(&self) -> bool {
        match self {
            Self::Http { source, .. } => http_retryable(source),
            Self::HashMismatch { .. } => true,
            _ => false,
        }
    }
}

fn http_retryable(err: &reqwest::Error) -> bool {
    match err.status() {
        Some(status) => status.is_server_error() || status.as_u16() == 429,
        None => true, // connection, timeout or body errors
    }
}

pub type Result<T, E = Error> = std::result::Result<T, E>;

/// One file to fetch. `sha1` and `size` are verified when present.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadItem {
    pub url: String,
    pub dest: PathBuf,
    pub sha1: Option<String>,
    pub size: Option<u64>,
    pub executable: bool,
    /// `Authorization` header value (private Gitea assets). Never printed.
    pub auth: Option<Secret>,
    /// An existing file of the right size is trusted without hashing it
    /// (content-addressed files such as game assets, checked when fetched).
    pub trust_size: bool,
}

/// A string kept out of `Debug` output.
#[derive(Clone, PartialEq, Eq)]
pub struct Secret(pub String);

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Secret(…)")
    }
}

impl DownloadItem {
    pub fn new(url: impl Into<String>, dest: impl Into<PathBuf>) -> Self {
        Self {
            url: url.into(),
            dest: dest.into(),
            sha1: None,
            size: None,
            executable: false,
            auth: None,
            trust_size: false,
        }
    }

    /// See [`DownloadItem::trust_size`].
    pub fn trust_size(mut self, yes: bool) -> Self {
        self.trust_size = yes;
        self
    }

    pub fn auth(mut self, auth: Option<String>) -> Self {
        self.auth = auth.map(Secret);
        self
    }

    pub fn sha1(mut self, sha1: Option<String>) -> Self {
        self.sha1 = sha1;
        self
    }

    pub fn size(mut self, size: Option<u64>) -> Self {
        self.size = size;
        self
    }

    pub fn executable(mut self, executable: bool) -> Self {
        self.executable = executable;
        self
    }
}

/// Snapshot of a batch. Byte counts only include files whose size is known.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Progress {
    pub total_files: usize,
    pub done_files: usize,
    pub total_bytes: u64,
    pub done_bytes: u64,
}

pub type ProgressFn = Arc<dyn Fn(Progress) + Send + Sync>;

struct Tracker {
    total_files: usize,
    total_bytes: u64,
    done_files: AtomicUsize,
    done_bytes: AtomicU64,
    last_emit: Mutex<Option<Instant>>,
    sink: Option<ProgressFn>,
}

impl Tracker {
    fn new(items: &[DownloadItem], sink: Option<ProgressFn>) -> Self {
        Self {
            total_files: items.len(),
            total_bytes: items.iter().filter_map(|i| i.size).sum(),
            done_files: AtomicUsize::new(0),
            done_bytes: AtomicU64::new(0),
            last_emit: Mutex::new(None),
            sink,
        }
    }

    fn snapshot(&self) -> Progress {
        Progress {
            total_files: self.total_files,
            done_files: self.done_files.load(Ordering::Relaxed),
            total_bytes: self.total_bytes,
            done_bytes: self.done_bytes.load(Ordering::Relaxed),
        }
    }

    fn emit(&self, force: bool) {
        let Some(sink) = &self.sink else { return };
        if !force {
            let mut last = self.last_emit.lock().unwrap_or_else(|e| e.into_inner());
            let now = Instant::now();
            if let Some(prev) = *last
                && now.duration_since(prev) < PROGRESS_INTERVAL
            {
                return;
            }
            *last = Some(now);
        }
        sink(self.snapshot());
    }

    fn add_bytes(&self, n: u64) {
        self.done_bytes.fetch_add(n, Ordering::Relaxed);
        self.emit(false);
    }

    fn sub_bytes(&self, n: u64) {
        self.done_bytes.fetch_sub(n, Ordering::Relaxed);
    }

    fn file_done(&self) {
        self.done_files.fetch_add(1, Ordering::Relaxed);
        self.emit(false);
    }
}

#[derive(Clone)]
pub struct Downloader {
    client: reqwest::Client,
    concurrency: usize,
    retries: u32,
}

impl Downloader {
    pub fn new(concurrency: usize) -> Result<Self> {
        let client = reqwest::Client::builder()
            .user_agent(USER_AGENT)
            .connect_timeout(Duration::from_secs(15))
            .read_timeout(Duration::from_secs(60))
            .build()
            .map_err(|source| Error::Http {
                url: String::new(),
                source,
            })?;
        Ok(Self {
            client,
            concurrency: concurrency.max(1),
            retries: 3,
        })
    }

    pub fn client(&self) -> &reqwest::Client {
        &self.client
    }

    /// Fetches a small resource into memory, retrying transient failures.
    pub async fn get_bytes(&self, url: &str) -> Result<bytes::Bytes> {
        let mut attempt = 0;
        loop {
            let res = async {
                self.client
                    .get(url)
                    .send()
                    .await?
                    .error_for_status()?
                    .bytes()
                    .await
            }
            .await;
            match res {
                Ok(bytes) => return Ok(bytes),
                Err(e) if attempt < self.retries && http_retryable(&e) => {
                    attempt += 1;
                    tokio::time::sleep(backoff(attempt)).await;
                }
                Err(source) => {
                    return Err(Error::Http {
                        url: url.to_owned(),
                        source,
                    });
                }
            }
        }
    }

    pub async fn get_json<T: DeserializeOwned>(&self, url: &str) -> Result<T> {
        let bytes = self.get_bytes(url).await?;
        serde_json::from_slice(&bytes).map_err(|source| Error::Json {
            url: url.to_owned(),
            source,
        })
    }

    pub async fn download(&self, item: DownloadItem) -> Result<()> {
        self.download_all(vec![item], None).await
    }

    /// Downloads every item, skipping files already present and valid.
    /// Items sharing a destination are fetched once. All items are attempted
    /// even if some fail; the error reports how many failed.
    pub async fn download_all(
        &self,
        items: Vec<DownloadItem>,
        progress: Option<ProgressFn>,
    ) -> Result<()> {
        let mut seen = HashSet::new();
        let items: Vec<_> = items
            .into_iter()
            .filter(|i| seen.insert(i.dest.clone()))
            .collect();
        let total = items.len();
        let tracker = Tracker::new(&items, progress);
        tracker.emit(true);

        let tracker = &tracker;
        let mut errors: Vec<Error> = stream::iter(items)
            .map(|item| async move { self.download_tracked(&item, tracker).await })
            .buffer_unordered(self.concurrency)
            .filter_map(|r| async move { r.err() })
            .collect()
            .await;
        tracker.emit(true);

        match errors.len() {
            0 => Ok(()),
            1 => Err(errors.remove(0)),
            failed => Err(Error::Batch {
                failed,
                total,
                first: Box::new(errors.remove(0)),
            }),
        }
    }

    async fn download_tracked(&self, item: &DownloadItem, tracker: &Tracker) -> Result<()> {
        if is_valid(item).await? {
            if let Some(size) = item.size {
                tracker.add_bytes(size);
            }
            tracker.file_done();
            return Ok(());
        }
        let mut attempt = 0;
        loop {
            let mut counted = 0;
            match self.fetch(item, tracker, &mut counted).await {
                Ok(()) => {
                    tracker.file_done();
                    return Ok(());
                }
                Err(e) => {
                    tracker.sub_bytes(counted);
                    if attempt < self.retries && e.retryable() {
                        attempt += 1;
                        tokio::time::sleep(backoff(attempt)).await;
                    } else {
                        return Err(e);
                    }
                }
            }
        }
    }

    async fn fetch(&self, item: &DownloadItem, tracker: &Tracker, counted: &mut u64) -> Result<()> {
        let http = |source: reqwest::Error| Error::Http {
            url: item.url.clone(),
            source,
        };
        if let Some(parent) = item.dest.parent() {
            tokio::fs::create_dir_all(parent)
                .await
                .map_err(|e| Error::io(parent, e))?;
        }
        // Its own temp name, so two downloads of one file never share it,
        // removed on any failure or cancellation.
        let part = unique_part_path(&item.dest);
        let mut guard = PartGuard(&part, true);
        let mut req = self.client.get(&item.url);
        if let Some(Secret(auth)) = &item.auth {
            req = req.header(reqwest::header::AUTHORIZATION, auth);
        }
        let resp = req
            .send()
            .await
            .and_then(|r| r.error_for_status())
            .map_err(http)?;

        let mut file = tokio::fs::File::create(&part)
            .await
            .map_err(|e| Error::io(&part, e))?;
        let mut hasher = Sha1::new();
        let mut written = 0u64;
        let mut body = resp.bytes_stream();
        while let Some(chunk) = body.next().await {
            let chunk = chunk.map_err(http)?;
            written += chunk.len() as u64;
            hasher.update(&chunk);
            file.write_all(&chunk)
                .await
                .map_err(|e| Error::io(&part, e))?;
            if item.size.is_some() {
                *counted += chunk.len() as u64;
                tracker.add_bytes(chunk.len() as u64);
            }
        }
        file.flush().await.map_err(|e| Error::io(&part, e))?;
        drop(file);

        if let Some(size) = item.size
            && written != size
        {
            return Err(Error::HashMismatch {
                url: item.url.clone(),
                expected: format!("{size} bytes"),
                actual: format!("{written} bytes"),
            });
        }
        let actual = hex::encode(hasher.finalize());
        if let Some(expected) = &item.sha1
            && !actual.eq_ignore_ascii_case(expected)
        {
            return Err(Error::HashMismatch {
                url: item.url.clone(),
                expected: expected.clone(),
                actual,
            });
        }
        // Windows has no executable bit.
        #[cfg(unix)]
        if item.executable {
            use std::os::unix::fs::PermissionsExt;
            tokio::fs::set_permissions(&part, std::fs::Permissions::from_mode(0o755))
                .await
                .map_err(|e| Error::io(&part, e))?;
        }
        tokio::fs::rename(&part, &item.dest)
            .await
            .map_err(|e| Error::io(&item.dest, e))?;
        guard.1 = false;
        Ok(())
    }
}

/// Sends an API request, trying twice more after a rate limit (429), a
/// server error or a dropped connection. Only GET/HEAD requests are
/// repeated unless `repeatable` says the request is safe to send again
/// (e.g. a POST that only looks things up). Error statuses are returned as
/// responses for the caller to read.
pub async fn send_retrying(req: reqwest::RequestBuilder, repeatable: bool) -> reqwest::Result<reqwest::Response> {
    let again = repeatable
        || req
            .try_clone()
            .and_then(|r| r.build().ok())
            .is_some_and(|r| matches!(*r.method(), reqwest::Method::GET | reqwest::Method::HEAD));
    let mut attempt = 0;
    loop {
        let retry = if again && attempt < 2 { req.try_clone() } else { None };
        let Some(next) = retry else { return req.send().await };
        attempt += 1;
        match next.send().await {
            Ok(r) if r.status().as_u16() == 429 || r.status().is_server_error() => {
                // Honour a short Retry-After; otherwise back off a little.
                let wait = r
                    .headers()
                    .get(reqwest::header::RETRY_AFTER)
                    .and_then(|v| v.to_str().ok()?.parse::<u64>().ok())
                    .map(|s| Duration::from_secs(s.min(10)))
                    .unwrap_or_else(|| backoff(attempt));
                tokio::time::sleep(wait).await;
            }
            Err(e) if http_retryable(&e) => tokio::time::sleep(backoff(attempt)).await,
            other => return other,
        }
    }
}

fn backoff(attempt: u32) -> Duration {
    Duration::from_millis(500 * u64::from(attempt))
}

/// Deletes the partial file when dropped while still armed.
struct PartGuard<'a>(&'a Path, bool);

impl Drop for PartGuard<'_> {
    fn drop(&mut self) {
        if self.1 {
            let _ = std::fs::remove_file(self.0);
        }
    }
}

fn unique_part_path(dest: &Path) -> PathBuf {
    use std::sync::atomic::{AtomicU64, Ordering};
    static N: AtomicU64 = AtomicU64::new(0);
    let mut s = OsString::from(dest.as_os_str());
    s.push(format!(".{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
    part_path(Path::new(&s))
}

fn part_path(dest: &Path) -> PathBuf {
    let mut s = OsString::from(dest.as_os_str());
    s.push(".part");
    PathBuf::from(s)
}

async fn is_valid(item: &DownloadItem) -> Result<bool> {
    let meta = match tokio::fs::metadata(&item.dest).await {
        Ok(m) => m,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(Error::io(&item.dest, e)),
    };
    if !meta.is_file() {
        return Ok(false);
    }
    if let Some(size) = item.size
        && meta.len() != size
    {
        return Ok(false);
    }
    let Some(expected) = &item.sha1 else {
        return Ok(true);
    };
    if item.trust_size && item.size.is_some() {
        return Ok(true);
    }
    let path = item.dest.clone();
    let actual = tokio::task::spawn_blocking(move || sha1_file(&path))
        .await
        .map_err(|e| Error::io(&item.dest, io::Error::other(e.to_string())))??;
    Ok(actual.eq_ignore_ascii_case(expected))
}

/// Hex SHA-1 of a file on disk.
pub fn sha1_file(path: &Path) -> Result<String> {
    let mut file = std::fs::File::open(path).map_err(|e| Error::io(path, e))?;
    let mut hasher = Sha1::new();
    io::copy(&mut file, &mut hasher).map_err(|e| Error::io(path, e))?;
    Ok(hex::encode(hasher.finalize()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn part_path_appends_suffix() {
        assert_eq!(
            part_path(Path::new("/a/b/c.jar")),
            PathBuf::from("/a/b/c.jar.part")
        );
    }

    #[tokio::test]
    async fn existing_file_is_validated_by_size_and_hash() {
        let dir = std::env::temp_dir().join(format!("natsu-dl-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("f.txt");
        std::fs::write(&path, b"hello").unwrap();
        let sha = "aaf4c61ddcc5e8a2dabede0f3b482cd9aea9434d".to_string();

        let ok = DownloadItem::new("http://x", &path).sha1(Some(sha.clone())).size(Some(5));
        assert!(is_valid(&ok).await.unwrap());
        let wrong_size = ok.clone().size(Some(6));
        assert!(!is_valid(&wrong_size).await.unwrap());
        let wrong_hash = ok.clone().sha1(Some("00".repeat(20)));
        assert!(!is_valid(&wrong_hash).await.unwrap());
        let missing = DownloadItem::new("http://x", dir.join("nope"));
        assert!(!is_valid(&missing).await.unwrap());

        std::fs::remove_dir_all(&dir).unwrap();
    }
}
