//! The tile source of Transport Dark ([`super::transport_dark`]), with its own downloads and
//! disk cache instead of walkers' HTTP source: that one keeps the full request URL, so the
//! key, in its HTTP cache (review Critical 1).
//!
//! Every request goes through [`super::fetch_dark`]: no redirect, no `Referer`, a bounded body
//! and no URL in any error. A tile is cached as `<tile cache dir>/transport-dark/{z}/{x}/{y}.png`
//! with the tile re-encoded as a bare PNG: neither the path nor the file holds the key, not even
//! in metadata the answer carried. Only a body that decodes as an image within the tile limits
//! is cached.

use super::{
    clean_tile, dark_client, fetch_dark, tile_url, DarkTilesCheck, ProviderSource, TilePolicy,
    TileProvider, MEMO_CAP,
};
use as_settings::Secret;
use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime};
use walkers::sources::{Attribution, TileUrls};
use walkers::{SourceData, Stats, TileData, TileId, TiledSource};

/// The directory of the Transport Dark tiles in the tile cache directory `tiles`.
pub fn cache_dir(tiles: &Path) -> PathBuf {
    tiles.join("transport-dark")
}

/// The cache file of tile `id` in `dir` ([`cache_dir`]).
fn cache_path(dir: &Path, id: TileId) -> PathBuf {
    dir.join(id.zoom.to_string())
        .join(id.x.to_string())
        .join(format!("{}.png", id.y))
}

/// Requests at a time per source.
const WORKERS: usize = 4;
/// Most tiles one source waits for; a tile past it is asked for again in a later pass.
const QUEUE_CAP: usize = 64;
/// How long a tile whose request failed (network, server error) stays missing before it is
/// asked for again. A missing tile shows the one of a lower zoom level.
pub const TILE_RETRY: Duration = Duration::from_secs(60);
/// The age after which a cached tile is downloaded again; it is drawn meanwhile.
pub const REFRESH_AFTER: Duration = Duration::from_secs(30 * 24 * 60 * 60);

/// The cached tile at `path` and whether it is older than [`REFRESH_AFTER`]; `None` if there
/// is none or it is no image file.
fn read_cached(path: &Path) -> Option<(Vec<u8>, bool)> {
    let bytes = std::fs::read(path).ok()?;
    image::guess_format(&bytes).ok()?;
    let stale = std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| SystemTime::now().duration_since(t).ok())
        .is_some_and(|age| age > REFRESH_AFTER);
    Some((bytes, stale))
}

/// A process-wide counter for unique temp file names.
static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

/// Write `bytes` to `path` atomically: to a temp file in the same directory, then renamed over
/// `path`, so a reader never sees a torn tile. On a failure the temp file is removed.
fn write_cached(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let dir = path
        .parent()
        .ok_or_else(|| std::io::Error::from(std::io::ErrorKind::InvalidInput))?;
    std::fs::create_dir_all(dir)?;
    let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp = dir.join(format!(".tile.{}.{seq}.tmp", std::process::id()));
    let result = (|| {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        std::fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

/// One tile to download: its id, request URL (with the key) and cache file.
struct Job {
    id: TileId,
    url: String,
    path: PathBuf,
}

/// What a worker found for one tile: the verdict ([`fetch_dark`]) and, when Ok, the tile.
struct Answer {
    id: TileId,
    result: DarkTilesCheck,
    data: Option<Arc<SourceData>>,
}

/// Whether a worker may still start a request with `key`: its source is alive and `policy`
/// has not refused the key.
#[derive(Clone)]
struct Gate {
    closed: Arc<AtomicBool>,
    policy: TilePolicy,
    key: Secret,
}

impl Gate {
    fn open(&self) -> bool {
        !self.closed.load(Ordering::Relaxed) && self.policy.may_fetch_dark(&self.key)
    }
}

/// The download side of a source that may download: up to [`WORKERS`] threads, started with
/// the first request.
struct Downloads {
    gate: Gate,
    /// The provider the requests go to: Transport Dark with the key, or the URL of the test
    /// seam ([`TilePolicy::set_dark_request_url`]).
    request: TileProvider,
    ctx: eframe::egui::Context,
    jobs: Option<Sender<Job>>,
    answers_tx: Sender<Answer>,
    /// Behind a mutex only so the source is `Sync`, as walkers requires; `drain` takes
    /// `&mut self` and never locks.
    answers: Mutex<Receiver<Answer>>,
    /// The tiles asked for and not answered yet.
    pending: HashSet<TileId>,
    /// The tiles whose request failed, and when.
    failed: HashMap<TileId, Instant>,
}

impl Drop for Downloads {
    fn drop(&mut self) {
        self.gate.closed.store(true, Ordering::Relaxed);
    }
}

impl Downloads {
    /// Hand `job` to the workers, starting them first if need be; `false` if they cannot run.
    fn send(&mut self, job: Job) -> bool {
        if self.jobs.is_none() {
            self.jobs = self.start();
        }
        self.jobs.as_ref().is_some_and(|tx| tx.send(job).is_ok())
    }

    /// Start the workers; `None` if no client or thread could be made.
    fn start(&self) -> Option<Sender<Job>> {
        let client = dark_client(Duration::from_secs(15)).ok()?;
        let (tx, rx) = mpsc::channel::<Job>();
        let rx = Arc::new(Mutex::new(rx));
        let mut started = false;
        for _ in 0..WORKERS {
            let (rx, client, answers) = (rx.clone(), client.clone(), self.answers_tx.clone());
            let (gate, ctx) = (self.gate.clone(), self.ctx.clone());
            started |= std::thread::Builder::new()
                .name("transport-dark".into())
                .spawn(move || work(&rx, &client, &answers, &gate, &ctx))
                .is_ok();
        }
        started.then_some(tx)
    }

    /// Take the answers that came in. A failure or refusal keeps the tile missing for
    /// [`TILE_RETRY`]; the worker has refused the key already ([`work`]).
    fn drain(&mut self, memo: &mut HashMap<TileId, Arc<SourceData>>) {
        while let Ok(a) = self
            .answers
            .get_mut()
            .unwrap_or_else(PoisonError::into_inner)
            .try_recv()
        {
            self.pending.remove(&a.id);
            match (a.result, a.data) {
                (DarkTilesCheck::Ok, Some(data)) => {
                    self.failed.remove(&a.id);
                    remember(memo, a.id, data);
                }
                _ => self.fail(a.id),
            }
        }
    }

    fn fail(&mut self, id: TileId) {
        if self.failed.len() >= MEMO_CAP {
            self.failed.clear();
        }
        self.failed.insert(id, Instant::now());
    }

    /// Whether the request of `id` failed less than [`TILE_RETRY`] ago.
    fn failed_lately(&self, id: TileId) -> bool {
        self.failed
            .get(&id)
            .is_some_and(|t| t.elapsed() < TILE_RETRY)
    }

    /// Ask for tile `id` (cache file `path`) unless it is asked for already, the key may not be
    /// used or too many tiles wait: whether it is on its way.
    fn ask(&mut self, id: TileId, path: PathBuf) -> bool {
        if self.pending.contains(&id) {
            return true;
        }
        if !self.gate.open() || self.pending.len() >= QUEUE_CAP {
            return false;
        }
        let url = tile_url(&self.request, id.x, id.y, id.zoom);
        if self.send(Job { id, url, path }) {
            self.pending.insert(id);
            true
        } else {
            self.fail(id);
            false
        }
    }
}

/// One worker: download the jobs of `jobs` one by one until its source goes. A job whose key
/// the policy refused meanwhile, or whose source is gone, is not requested. A refusal refuses
/// the key in the policy, so every dark map falls back to darkened tiles.
fn work(
    jobs: &Mutex<Receiver<Job>>,
    client: &reqwest::blocking::Client,
    answers: &Sender<Answer>,
    gate: &Gate,
    ctx: &eframe::egui::Context,
) {
    loop {
        let job = match jobs.lock() {
            Ok(rx) => match rx.recv() {
                Ok(job) => job,
                Err(_) => return,
            },
            Err(_) => return,
        };
        let (result, data) = if gate.open() {
            match fetch_dark(client, job.url) {
                (DarkTilesCheck::Ok, Some(body)) => match clean_tile(&body) {
                    Some(tile) => {
                        let _ = write_cached(&job.path, &tile);
                        (
                            DarkTilesCheck::Ok,
                            Some(Arc::new(SourceData::Encoded(tile.into()))),
                        )
                    }
                    None => (DarkTilesCheck::Refused, None),
                },
                (result, _) => (result, None),
            }
        } else {
            (DarkTilesCheck::Failed, None)
        };
        // Refuse the key here, not when the source takes the answer: a source that is gone
        // (its map hidden, its basemap switched) takes none (final re-review Important 2).
        if result == DarkTilesCheck::Refused {
            gate.policy.dark_tile_refused(&gate.key);
        }
        let answer = Answer {
            id: job.id,
            result,
            data,
        };
        if answers.send(answer).is_err() {
            return;
        }
        ctx.request_repaint();
    }
}

/// Keep `data` of tile `id` in `memo`, which is cleared when it holds [`MEMO_CAP`] tiles.
fn remember(memo: &mut HashMap<TileId, Arc<SourceData>>, id: TileId, data: Arc<SourceData>) {
    if memo.len() >= MEMO_CAP {
        memo.clear();
    }
    memo.insert(id, data);
}

/// Transport Dark tiles from the disk cache, then (online, [`Self::online`]) over HTTP; in the
/// cache-only mode ([`Self::cached`]) a tile not cached comes from a fallback source (the
/// chosen provider, darkened). The tiles read are memoised per [`TileId`].
pub struct TransportDarkSource {
    /// [`cache_dir`].
    dir: PathBuf,
    attribution: Attribution,
    max_zoom: u8,
    memo: HashMap<TileId, Arc<SourceData>>,
    /// Cache-only: the tiles not in the cache.
    misses: HashSet<TileId>,
    downloads: Option<Downloads>,
    fallback: Option<Box<dyn TiledSource>>,
}

impl TransportDarkSource {
    fn new(p: &TileProvider, tiles: &Path) -> Self {
        Self {
            dir: cache_dir(tiles),
            attribution: ProviderSource(p.clone()).attribution(),
            max_zoom: p.max_zoom,
            memo: HashMap::new(),
            misses: HashSet::new(),
            downloads: None,
            fallback: None,
        }
    }

    /// Transport Dark `p` (with the key in effect), cached in the tile cache directory `tiles`
    /// and downloaded from `request` (`p`, or the test seam) while `policy` allows the key of
    /// `p` ([`TilePolicy::may_fetch_dark`]). A refused tile refuses that key in `policy`.
    pub(crate) fn online(
        p: &TileProvider,
        request: TileProvider,
        tiles: &Path,
        policy: TilePolicy,
        ctx: &eframe::egui::Context,
    ) -> Self {
        let (answers_tx, answers) = mpsc::channel();
        Self {
            downloads: Some(Downloads {
                gate: Gate {
                    closed: Arc::new(AtomicBool::new(false)),
                    policy,
                    key: p.api_key.clone(),
                },
                request,
                ctx: ctx.clone(),
                jobs: None,
                answers_tx,
                answers: Mutex::new(answers),
                pending: HashSet::new(),
                failed: HashMap::new(),
            }),
            ..Self::new(p, tiles)
        }
    }

    /// Only the Transport Dark tiles of `p` already cached in the tile cache directory `tiles`,
    /// with no request; any other tile from `fallback`.
    pub(crate) fn cached(p: &TileProvider, tiles: &Path, fallback: Box<dyn TiledSource>) -> Self {
        Self {
            fallback: Some(fallback),
            ..Self::new(p, tiles)
        }
    }

    /// The cache-only answer for `id`: the cached tile, else the fallback's (none past its
    /// highest zoom, so a lower zoom level stands in).
    fn cached_data(&mut self, id: TileId) -> TileData {
        if !self.misses.contains(&id) {
            if let Some((bytes, _)) = read_cached(&cache_path(&self.dir, id)) {
                let data = Arc::new(SourceData::Encoded(bytes.into()));
                remember(&mut self.memo, id, data.clone());
                return TileData::Ready(data);
            }
            if self.misses.len() >= MEMO_CAP {
                self.misses.clear();
            }
            self.misses.insert(id);
        }
        match &mut self.fallback {
            Some(f) if id.zoom <= f.max_zoom() => f.data(id),
            _ => TileData::Missing,
        }
    }
}

impl TiledSource for TransportDarkSource {
    fn data(&mut self, id: TileId) -> TileData {
        if let Some(d) = &mut self.downloads {
            d.drain(&mut self.memo);
        }
        if let Some(data) = self.memo.get(&id) {
            return TileData::Ready(data.clone());
        }
        let Some(d) = &mut self.downloads else {
            return self.cached_data(id);
        };
        if d.pending.contains(&id) {
            return TileData::Loading;
        }
        if d.failed_lately(id) {
            return TileData::Missing;
        }
        let path = cache_path(&self.dir, id);
        if let Some((bytes, stale)) = read_cached(&path) {
            if stale {
                d.ask(id, path);
            }
            let data = Arc::new(SourceData::Encoded(bytes.into()));
            remember(&mut self.memo, id, data.clone());
            return TileData::Ready(data);
        }
        if d.ask(id, path) || (d.gate.open() && !d.failed_lately(id)) {
            // On its way, or too many tiles wait and it is asked for again in a later pass.
            TileData::Loading
        } else {
            TileData::Missing
        }
    }

    fn attribution(&self) -> Attribution {
        self.attribution.clone()
    }

    fn max_zoom(&self) -> u8 {
        self.max_zoom
    }

    fn stats(&self) -> Stats {
        let fallback = self.fallback.as_ref().map_or(0, |f| f.stats().in_progress);
        let pending = self.downloads.as_ref().map_or(0, |d| d.pending.len());
        Stats {
            in_progress: pending + fallback,
        }
    }
}
