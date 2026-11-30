//! Port of the download part of `ElevationDatabaseUpdater.cs`: fetch a 4-char square zip of
//! `.loc` tiles and store it, in memory or through the square zip cache next to the database
//! ([`ZipCache`]), and write all tiles in one transaction.

use crate::{ElevationError, ElevationModel, ElevationStore, ElevationTile};
use as_net::{user_agent, NetError};
use std::io::{Read, Seek};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

/// Progress events of the updater.
#[derive(Clone, Debug, PartialEq)]
pub enum UpdateProgress {
    Catalogue { done: usize, total: usize },
    Square { square: String, tiles: usize },
}

/// What [`update_square_cached`] does with the square zip next to the database
/// (`Elevation_<M>_EnableCache`, `ElevationDatabaseUpdater.cs:74-108`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ZipCache {
    /// Download into memory and neither read, write nor remove the cache file.
    Ignore,
    /// Keep the zip: download it only if newer than the cached file (`DownloadFileIfNewer`)
    /// and read the tiles from the file.
    Keep,
    /// Cache off: download into memory and remove a cached zip after the tiles are stored.
    Discard,
}

/// Download `{base}/{MODEL}/{AB}/{ABCD}.zip` and insert every tile (all or nothing).
/// Returns the number of tiles in the square; `Ok(0)` if cancelled before writing.
pub fn update_square(
    client: &reqwest::blocking::Client,
    base_url: &str,
    model: ElevationModel,
    square4: &str,
    store: &ElevationStore,
    cancel: Option<&AtomicBool>,
    progress: &mut dyn FnMut(UpdateProgress),
) -> Result<usize, ElevationError> {
    update_square_cached(
        client,
        base_url,
        model,
        square4,
        store,
        ZipCache::Ignore,
        cancel,
        progress,
    )
}

/// [`update_square`] with the square zip cache `cache`. The cache file is
/// `{store dir}/{MODEL}/{ABCD}.zip`; its directory is created on demand.
#[allow(clippy::too_many_arguments)]
pub fn update_square_cached(
    client: &reqwest::blocking::Client,
    base_url: &str,
    model: ElevationModel,
    square4: &str,
    store: &ElevationStore,
    cache: ZipCache,
    cancel: Option<&AtomicBool>,
    progress: &mut dyn FnMut(UpdateProgress),
) -> Result<usize, ElevationError> {
    let sq = square4.to_uppercase();
    if sq.len() != 4 || !as_geo::maidenhead::check(&sq) {
        return Err(ElevationError::InvalidArgument(format!(
            "not a 4-character square: {square4:?}"
        )));
    }
    let url = format!(
        "{}/{}/{}/{}.zip",
        base_url.trim_end_matches('/'),
        model.dir_name(),
        &sq[..2],
        sq
    );
    let cache_file = store.dir().join(model.dir_name()).join(format!("{sq}.zip"));
    let tiles = match cache {
        ZipCache::Ignore | ZipCache::Discard => {
            let bytes = download_in_memory(client, &url)?;
            read_square(std::io::Cursor::new(bytes), cancel)?
        }
        ZipCache::Keep => read_kept_square(client, &url, &cache_file, cancel)?,
    };
    let Some(tiles) = tiles else {
        return Ok(0);
    };
    store.insert_tiles_atomic(model, &tiles)?;
    if cache == ZipCache::Discard {
        // Best effort, as the C# (which only reports it): the tiles are stored, so a zip that
        // cannot be removed does not fail the square.
        let _ = std::fs::remove_file(&cache_file);
    }
    progress(UpdateProgress::Square {
        square: sq,
        tiles: tiles.len(),
    });
    Ok(tiles.len())
}

/// GET `url` into memory (today's path).
fn download_in_memory(
    client: &reqwest::blocking::Client,
    url: &str,
) -> Result<impl AsRef<[u8]>, ElevationError> {
    let resp = client
        .get(url)
        .header(reqwest::header::USER_AGENT, user_agent())
        .send()
        .map_err(|_| ElevationError::Http("request or response body failed".into()))?;
    if resp.status() == reqwest::StatusCode::NOT_FOUND {
        return Err(ElevationError::NotFound("HTTP 404".into()));
    }
    if !resp.status().is_success() {
        return Err(ElevationError::Http(format!(
            "HTTP {}",
            resp.status().as_u16()
        )));
    }
    resp.bytes()
        .map_err(|_| ElevationError::Http("request or response body failed".into()))
}

/// [`ZipCache::Keep`]: refresh `path` from `url` if the server has a newer file and read its
/// tiles. A cached file that is not a valid zip is removed and, unless cancelled, downloaded
/// once more; a second invalid zip is removed too and gives `Corrupt`.
fn read_kept_square(
    client: &reqwest::blocking::Client,
    url: &str,
    path: &Path,
    cancel: Option<&AtomicBool>,
) -> Result<Option<Vec<ElevationTile>>, ElevationError> {
    let mut retried = false;
    loop {
        as_net::download_if_newer(client, url, path, u64::MAX).map_err(|e| match e {
            NetError::NotFound(s) => ElevationError::NotFound(s),
            NetError::Http(s) => ElevationError::Http(s),
            NetError::Io(e) => ElevationError::Http(format!("square cache: {}", e.kind())),
        })?;
        let read = std::fs::File::open(path)
            .map_err(ElevationError::from)
            .and_then(|f| read_square(std::io::BufReader::new(f), cancel));
        match read {
            Err(ElevationError::Corrupt(e)) => {
                let _ = std::fs::remove_file(path);
                if retried {
                    return Err(ElevationError::Corrupt(e));
                }
                if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
                    return Ok(None);
                }
                // removed: the next request carries no `If-Modified-Since`
                retried = true;
            }
            other => return other,
        }
    }
}

/// The `.loc` tiles of a square zip; `None` if cancelled.
fn read_square(
    reader: impl Read + Seek,
    cancel: Option<&AtomicBool>,
) -> Result<Option<Vec<ElevationTile>>, ElevationError> {
    let mut z = zip::ZipArchive::new(reader)
        .map_err(|_| ElevationError::Corrupt("invalid square archive".into()))?;
    let mut tiles = Vec::with_capacity(z.len());
    for i in 0..z.len() {
        if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
            return Ok(None);
        }
        let mut f = z
            .by_index(i)
            .map_err(|_| ElevationError::Corrupt("invalid square archive".into()))?;
        let is_loc = f
            .name()
            .map_err(|_| ElevationError::Corrupt("invalid square archive".into()))?
            .to_ascii_lowercase()
            .ends_with(".loc");
        if !is_loc {
            continue;
        }
        let mut s = String::new();
        f.read_to_string(&mut s).map_err(|_| {
            ElevationError::Corrupt("could not decode square archive member".into())
        })?;
        tiles.push(
            ElevationTile::from_loc_json(&s).map_err(|error| match error {
                ElevationError::Parse(error) => ElevationError::ArchiveTile {
                    line: error.line(),
                    column: error.column(),
                },
                _ => ElevationError::Corrupt("invalid square archive tile".into()),
            })?,
        );
    }
    Ok(Some(tiles))
}
