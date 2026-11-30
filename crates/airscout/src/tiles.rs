//! Map tile providers (seeded from `MapProvider.cs`) and the HTTP options of the tile loader.

use as_maps::{TileKey, TileStore};
use as_settings::Secret;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, PoisonError, RwLock};
use walkers::sources::{Attribution, TileUrls};
use walkers::{
    HeaderValue, HttpOptions, HttpSource, SourceData, Stats, Style, StyledSources, TileData,
    TileId, TiledSource,
};

/// A slippy-map tile server.
///
/// `url` is a template with `{z}`, `{x}`, `{y}`, optionally `{s}` (subdomain a, b or c) and
/// `{apikey}`. The key lives apart in `api_key` and is substituted only by [`tile_url`], so
/// `Debug` output, status texts and the template never carry it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TileProvider {
    pub name: &'static str,
    pub url: String,
    pub attribution: &'static str,
    /// Page the attribution links to.
    pub attribution_url: &'static str,
    pub max_zoom: u8,
    pub api_key: Secret,
}

/// Name of the Thunderforest provider of the original.
pub const THUNDERFOREST_NAME: &str = "OCM Landscape";

fn osm(name: &'static str, url: &str, attribution: &'static str, max_zoom: u8) -> TileProvider {
    TileProvider {
        name,
        url: url.into(),
        attribution,
        attribution_url: "https://www.openstreetmap.org/copyright",
        max_zoom,
        api_key: Secret::default(),
    }
}

/// OSM and OpenTopoMap, plus Thunderforest "OCM Landscape" if `key` is set (it needs a personal
/// API key, which only comes from the user settings).
pub fn providers(key: &Secret) -> Vec<TileProvider> {
    let mut list = vec![
        osm(
            "OpenStreetMap",
            "https://tile.openstreetmap.org/{z}/{x}/{y}.png",
            "© OpenStreetMap contributors",
            19,
        ),
        osm(
            "OpenTopoMap",
            "https://{s}.tile.opentopomap.org/{z}/{x}/{y}.png",
            "Map © OpenTopoMap, data © OpenStreetMap contributors",
            17,
        ),
    ];
    if !key.is_empty() {
        list.push(TileProvider {
            name: THUNDERFOREST_NAME,
            url: "https://tile.thunderforest.com/landscape/{z}/{x}/{y}.png?apikey={apikey}".into(),
            attribution: "Maps © Thunderforest, Data © OpenStreetMap contributors",
            attribution_url: "https://www.thunderforest.com/",
            max_zoom: 22,
            api_key: key.clone(),
        });
    }
    list
}

/// The registrable domains of every provider's tile server (`openstreetmap.org`,
/// `opentopomap.org`, `thunderforest.com`), taken from [`providers`] so the list follows it.
/// The map preloader refuses a mirror on any of them (owner decision Q3).
pub fn provider_domains() -> Vec<String> {
    let mut list: Vec<String> = providers(&Secret::from("any"))
        .iter()
        .filter_map(|p| {
            let host = p.url.split("://").nth(1)?.split(['/', ':', '?']).next()?;
            let labels: Vec<&str> = host.split('.').filter(|l| !l.starts_with('{')).collect();
            (labels.len() >= 2).then(|| labels[labels.len() - 2..].join(".").to_lowercase())
        })
        .collect();
    list.dedup();
    list
}

/// The provider called `name`; an unknown name (or Thunderforest without a key) gives
/// OpenStreetMap.
pub fn provider_by_name(name: &str, key: &Secret) -> TileProvider {
    let mut list = providers(key);
    let i = list.iter().position(|p| p.name == name).unwrap_or(0);
    list.swap_remove(i)
}

/// Tile cache directory inside the data directory.
pub fn tiles_cache_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("tiles")
}

/// HTTP options of the tile loader: honest user agent, disk cache in `cache_dir`, default
/// parallelism (the OSM tile usage policy forbids a browser user agent and bulk downloads).
pub fn http_options(cache_dir: &Path) -> HttpOptions {
    HttpOptions {
        cache: Some(cache_dir.to_path_buf()),
        user_agent: HeaderValue::from_str(&as_net::user_agent()).ok(),
        ..HttpOptions::default()
    }
}

/// Fills a provider's URL template for one tile. The only place that inserts the API key.
pub fn tile_url(p: &TileProvider, x: u32, y: u32, zoom: u8) -> String {
    let sub = ["a", "b", "c"][(x as usize + y as usize) % 3];
    p.url
        .replace("{apikey}", p.api_key.expose())
        .replace("{s}", sub)
        .replace("{z}", &zoom.to_string())
        .replace("{x}", &x.to_string())
        .replace("{y}", &y.to_string())
}

/// Adapter that lets walkers load tiles of a [`TileProvider`].
pub struct ProviderSource(pub TileProvider);

impl TileUrls for ProviderSource {
    fn tile_url(&self, id: TileId) -> String {
        tile_url(&self.0, id.x, id.y, id.zoom)
    }

    fn attribution(&self) -> Attribution {
        Attribution {
            text: self.0.attribution,
            url: self.0.attribution_url,
            logo_light: None,
            logo_dark: None,
        }
    }

    fn max_zoom(&self) -> u8 {
        self.0.max_zoom
    }
}

/// The `as-maps` tile store inside the data directory (prefilled by `maptile-gen` or the
/// preloader; the map view only reads it).
pub fn store_path(data_dir: &Path) -> PathBuf {
    data_dir.join("maptiles.gmdb")
}

/// Open the tile store of `data_dir` (created when missing). An error gives `None`, so the map
/// loads every tile over HTTP, and the text for the status bar.
pub fn open_store(data_dir: &Path) -> (Option<Arc<TileStore>>, Option<String>) {
    match TileStore::open(&store_path(data_dir)) {
        Ok(store) => (Some(Arc::new(store)), None),
        Err(e) => (None, Some(format!("map tile store: {e}"))),
    }
}

/// The map layer of provider `p`: tiles from `store` first, else over HTTP with the disk cache
/// in `cache_dir`.
// `Style` is a unit struct only while the walkers `vector` feature is off; `default()` builds
// in both cases.
#[allow(clippy::default_constructed_unit_structs)]
pub fn tile_layer(
    p: &TileProvider,
    store: Option<Arc<TileStore>>,
    cache_dir: &Path,
    ctx: &eframe::egui::Context,
) -> StyledSources {
    StyledSources::new(Style::default(), ctx.clone()).with_tiled_source(
        "",
        StoreFirst::new(
            store,
            as_maps::db_id(p.name),
            HttpSource::new(
                ProviderSource(p.clone()),
                http_options(cache_dir),
                ctx.clone(),
            ),
        ),
    )
}

/// The one runtime tile policy of the app ([`crate::app::AppState::tile_policy`]): whether a
/// map may fetch a missing tile over HTTP (the disk cache directory of the HTTP loader, set by
/// the app shell from the data directory; `None` downloads nothing) and the committed provider
/// (`gui.map_provider` with the Thunderforest key, mirrored from the stored settings by
/// [`crate::app::AppState::sync_tile_policy`]). The main and Spectrum maps
/// ([`crate::ui::map::MapView`]) and every dialog map ([`MapTiles::like_main_map`]) read this
/// one shared value in each pass, so they always agree, and a change also applies to the maps
/// already open. Clones share the state.
#[derive(Clone, Default)]
pub struct TilePolicy(Arc<RwLock<PolicyState>>);

#[derive(Default)]
struct PolicyState {
    http_cache: Option<PathBuf>,
    committed: Option<TileProvider>,
    provider_override: Option<TileProvider>,
}

impl TilePolicy {
    fn read(&self) -> std::sync::RwLockReadGuard<'_, PolicyState> {
        self.0.read().unwrap_or_else(PoisonError::into_inner)
    }

    fn write(&self) -> std::sync::RwLockWriteGuard<'_, PolicyState> {
        self.0.write().unwrap_or_else(PoisonError::into_inner)
    }

    /// The disk cache directory of the HTTP loader while the maps may download, else `None`.
    pub fn http_cache(&self) -> Option<PathBuf> {
        self.read().http_cache.clone()
    }

    /// Let the maps download missing tiles into `dir`, or (`None`) download nothing.
    pub fn set_http_cache(&self, dir: Option<PathBuf>) {
        self.write().http_cache = dir;
    }

    /// Whether the maps may download missing tiles.
    pub fn may_download(&self) -> bool {
        self.read().http_cache.is_some()
    }

    /// Take the committed provider `name` with the Thunderforest `key` ([`provider_by_name`]).
    pub fn set_committed(&self, name: &str, key: &Secret) {
        let p = provider_by_name(name, key);
        if self.read().committed.as_ref() != Some(&p) {
            self.write().committed = Some(p);
        }
    }

    /// The provider every map that follows the policy draws with: the test override if set,
    /// else the committed one (OpenStreetMap before the first [`Self::set_committed`]).
    pub fn provider(&self) -> TileProvider {
        let st = self.read();
        st.provider_override
            .clone()
            .or_else(|| st.committed.clone())
            .unwrap_or_else(|| provider_by_name("", &Secret::default()))
    }

    /// Draw every map, the first-run wizard's included, with `provider` instead of the
    /// configured one. Test seam: a localhost tile server.
    #[doc(hidden)]
    pub fn set_provider_override(&self, provider: Option<TileProvider>) {
        self.write().provider_override = provider;
    }

    /// The provider set by [`Self::set_provider_override`].
    #[doc(hidden)]
    pub fn provider_override(&self) -> Option<TileProvider> {
        self.read().provider_override.clone()
    }
}

/// Where a map takes its tiles from (owner 2026-11-30: the dialog maps online like the main
/// map).
///
/// The local `store` comes first. [`Self::like_main_map`] follows the app's [`TilePolicy`] in
/// each pass: while it may download, a missing tile is fetched with the main map's layer
/// ([`tile_layer`]: same provider URL, user agent, attribution and disk cache), else the layer
/// is the cache-only one ([`cached_tile_layer`]) and nothing is downloaded; the provider is the
/// policy's committed one, never an unsaved Options draft. [`Self::cache_only`] (the first-run
/// wizard, and dialogs built without the app) never downloads and draws the caller's own
/// provider. Each view builds its own layer and so its own HTTP downloader; the views share
/// only the disk cache, so concurrent cold misses of the same tile in two views may fetch it
/// twice.
#[derive(Clone, Default)]
pub struct MapTiles {
    store: Option<Arc<TileStore>>,
    policy: Option<TilePolicy>,
    /// The provider a cache-only map draws instead of the caller's own. Test seam
    /// ([`TilePolicy::set_provider_override`]).
    provider_override: Option<TileProvider>,
}

impl MapTiles {
    /// Tiles from `store` only; a missing tile stays blank.
    pub fn cache_only(store: Option<Arc<TileStore>>) -> Self {
        Self {
            store,
            ..Self::default()
        }
    }

    /// Tiles as the main map loads them: `store` first, then over HTTP exactly while `policy`
    /// may download, with its provider.
    pub fn like_main_map(store: Option<Arc<TileStore>>, policy: &TilePolicy) -> Self {
        Self {
            store,
            policy: Some(policy.clone()),
            provider_override: None,
        }
    }

    /// The provider a cache-only map draws with instead of the caller's own (test seam).
    #[doc(hidden)]
    pub fn with_provider_override(mut self, provider: Option<TileProvider>) -> Self {
        self.provider_override = provider;
        self
    }

    /// The disk cache directory of the HTTP loader while the layer may download.
    fn http_cache(&self) -> Option<PathBuf> {
        self.policy.as_ref().and_then(TilePolicy::http_cache)
    }

    /// Whether the layer stays cache-only (no HTTP fallback) in this pass.
    pub fn is_cache_only(&self) -> bool {
        !self.policy.as_ref().is_some_and(TilePolicy::may_download)
    }

    /// The provider to draw: the policy's for [`Self::like_main_map`], else the override if
    /// set, else `own` (the caller's configured one).
    pub(crate) fn provider_or(&self, own: TileProvider) -> TileProvider {
        match &self.policy {
            Some(p) => p.provider(),
            None => self.provider_override.clone().unwrap_or(own),
        }
    }

    /// The map layer of `p`; `None` for a cache-only layer without a store (a blank map).
    pub(crate) fn layer(
        &self,
        p: &TileProvider,
        ctx: &eframe::egui::Context,
    ) -> Option<StyledSources> {
        match self.http_cache() {
            Some(dir) => Some(tile_layer(p, self.store.clone(), &dir, ctx)),
            None => self
                .store
                .as_ref()
                .map(|st| cached_tile_layer(p, st.clone(), ctx)),
        }
    }
}

/// The basemap layer of one dialog or wizard map: built from a [`MapTiles`] and rebuilt when
/// the provider or the download policy changes.
#[derive(Default)]
pub(crate) struct MapLayer {
    tiles: Option<StyledSources>,
    /// The provider of `tiles` and whether they download.
    key: Option<(TileProvider, bool)>,
}

impl MapLayer {
    /// Bring the layer up to date with `source` (the provider from
    /// [`MapTiles::provider_or`] of `own`) and record the probe of the map `name`.
    pub(crate) fn update(
        &mut self,
        ctx: &eframe::egui::Context,
        name: &str,
        source: &MapTiles,
        own: TileProvider,
    ) {
        let provider = source.provider_or(own);
        let online = !source.is_cache_only();
        if self.key.as_ref() != Some(&(provider.clone(), online)) {
            self.tiles = source.layer(&provider, ctx);
            self.key = Some((provider.clone(), online));
        }
        record_map_probe(ctx, name, &provider, !online);
    }

    /// The layer, if any (none: a cache-only map without a store).
    pub(crate) fn tiles_mut(&mut self) -> Option<&mut StyledSources> {
        self.tiles.as_mut()
    }

    /// Whether a layer exists.
    pub(crate) fn is_some(&self) -> bool {
        self.tiles.is_some()
    }

    /// The credit of the drawn provider, `None` without a layer. The map paints it with the main
    /// map's painter ([`crate::ui::map::draw_credit`]).
    pub(crate) fn credit(&self) -> Option<&'static str> {
        self.tiles.as_ref()?;
        self.key.as_ref().map(|(p, _)| p.attribution)
    }
}

/// One pass of a dialog map: which provider it was drawn with, for the no-network tests.
#[doc(hidden)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MapProbe {
    /// The map's Designer control name.
    pub name: String,
    /// The provider's URL template (`{apikey}` is never substituted here).
    pub url: String,
    /// Whether the layer is the cache-only one ([`cached_tile_layer`]); `false` for the main
    /// map's store-first + HTTP layer ([`tile_layer`], see [`MapTiles`]).
    pub cached_only: bool,
}

/// The per-context storage of [`MapProbe`]s.
const MAP_PROBES: &str = "airscout.tiles.map_probes";

/// Record that the dialog map `name` is drawn with `provider` in this pass; every dialog map
/// calls it in each pass in which it shows its walkers map. `cached_only` is true for a layer
/// built by [`cached_tile_layer`]. A no-op while the forms trace is off
/// ([`crate::ui::forms::trace::enable`]), so production records nothing.
#[doc(hidden)]
pub fn record_map_probe(
    ctx: &eframe::egui::Context,
    name: &str,
    provider: &TileProvider,
    cached_only: bool,
) {
    if !crate::ui::forms::trace::is_enabled(ctx) {
        return;
    }
    ctx.data_mut(|d| {
        d.get_temp_mut_or(eframe::egui::Id::unique(MAP_PROBES), Vec::new())
            .push(MapProbe {
                name: name.to_owned(),
                url: provider.url.clone(),
                cached_only,
            });
    });
}

/// Drain the [`MapProbe`]s recorded since the last call.
#[doc(hidden)]
pub fn take_map_probes(ctx: &eframe::egui::Context) -> Vec<MapProbe> {
    ctx.data_mut(|d| {
        std::mem::take(d.get_temp_mut_or(eframe::egui::Id::unique(MAP_PROBES), Vec::new()))
    })
}

/// A tile source that never fetches: every tile is `Missing`, so the map shows
/// only what is already in the local store (the cache-only layer of [`MapTiles::cache_only`]).
struct MissingTiles {
    attribution: Attribution,
    max_zoom: u8,
}

impl MissingTiles {
    fn of(provider: &TileProvider) -> Self {
        let src = ProviderSource(provider.clone());
        Self {
            attribution: src.attribution(),
            max_zoom: provider.max_zoom,
        }
    }
}

impl TiledSource for MissingTiles {
    fn data(&mut self, _tile_id: TileId) -> TileData {
        TileData::Missing
    }

    fn attribution(&self) -> Attribution {
        self.attribution.clone()
    }

    fn max_zoom(&self) -> u8 {
        self.max_zoom
    }
}

/// The map layer of provider `p` drawn only from the tiles already in `store`:
/// on a cache miss the tile is left missing (blank) and nothing is downloaded.
/// The dialog maps use it while the main map may not download, and the first-run wizard always
/// ([`MapTiles`]).
// `Style` is a unit struct only while the walkers `vector` feature is off; `default()` builds
// in both cases.
#[allow(clippy::default_constructed_unit_structs)]
pub(crate) fn cached_tile_layer(
    p: &TileProvider,
    store: Arc<TileStore>,
    ctx: &eframe::egui::Context,
) -> StyledSources {
    StyledSources::new(Style::default(), ctx.clone()).with_tiled_source("", cached_source(p, store))
}

/// The source of [`cached_tile_layer`]: the store first, else a blank tile.
fn cached_source(p: &TileProvider, store: Arc<TileStore>) -> StoreFirst<MissingTiles> {
    StoreFirst::new(Some(store), as_maps::db_id(p.name), MissingTiles::of(p))
        .with_fallback_note("those tiles stay blank")
}

/// A tile source that serves a tile from the `as-maps` store when it is there and asks
/// `fallback` (the HTTP source) otherwise.
///
/// Every store lookup (hit or miss) is memoised, so a frame does not query SQLite again for a
/// tile already looked up. A memoised miss stays a miss: a tile the preloader stores after the
/// map looked it up shows only after the memo is cleared (full), the provider is switched or the
/// app restarts. Accepted, since the HTTP source serves that tile meanwhile. A store error
/// (busy past the timeout, damaged file) counts as a miss for that tile and is reported once.
pub struct StoreFirst<F: TiledSource> {
    store: Option<Arc<TileStore>>,
    db_id: Option<i32>,
    fallback: F,
    /// The store's answer per tile: `Some` is the image, `None` asks `fallback`.
    memo: HashMap<TileId, Option<Arc<SourceData>>>,
    error_logged: bool,
    /// What the user sees instead of a tile the store failed on, for the logged error.
    fallback_note: &'static str,
}

/// Most tiles the memo holds; it is cleared when full.
const MEMO_CAP: usize = 1024;

impl<F: TiledSource> StoreFirst<F> {
    pub fn new(store: Option<Arc<TileStore>>, db_id: Option<i32>, fallback: F) -> Self {
        Self {
            store,
            db_id,
            fallback,
            memo: HashMap::new(),
            error_logged: false,
            fallback_note: "tiles come from the tile server",
        }
    }

    /// Replace the note of the logged store error (a cache-only layer downloads nothing).
    fn with_fallback_note(mut self, note: &'static str) -> Self {
        self.fallback_note = note;
        self
    }

    /// The text logged once on a store error.
    fn error_text(&self, e: impl std::fmt::Display) -> String {
        format!("map tile store: {e}; {}", self.fallback_note)
    }

    /// The tile from the store; `None` without a store, for a provider without a GMap `DbId`,
    /// for a tile not stored, and on a store error (reported once, without tile bytes).
    fn lookup(&mut self, id: TileId) -> Option<Arc<SourceData>> {
        let (store, db_id) = (self.store.as_ref()?, self.db_id?);
        let key = TileKey {
            x: id.x,
            y: id.y,
            zoom: id.zoom,
            db_id,
        };
        match store.get(key) {
            Ok(bytes) => bytes.map(|b| Arc::new(SourceData::Encoded(b.into()))),
            Err(e) => {
                if !std::mem::replace(&mut self.error_logged, true) {
                    eprintln!("{}", self.error_text(e));
                }
                None
            }
        }
    }
}

impl<F: TiledSource> TiledSource for StoreFirst<F> {
    fn data(&mut self, tile_id: TileId) -> TileData {
        let hit = match self.memo.get(&tile_id) {
            Some(memoised) => memoised.clone(),
            None => {
                let found = self.lookup(tile_id);
                if self.memo.len() >= MEMO_CAP {
                    self.memo.clear();
                }
                self.memo.insert(tile_id, found.clone());
                found
            }
        };
        match hit {
            Some(data) => TileData::Ready(data),
            None => self.fallback.data(tile_id),
        }
    }

    fn attribution(&self) -> Attribution {
        self.fallback.attribution()
    }

    fn tile_size(&self) -> u32 {
        self.fallback.tile_size()
    }

    fn max_zoom(&self) -> u8 {
        self.fallback.max_zoom()
    }

    fn stats(&self) -> Stats {
        self.fallback.stats()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use as_maps::{DBID_OPENTOPOMAP, DBID_OSM};

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\nstore tile";
    const ID: TileId = TileId {
        x: 34,
        y: 21,
        zoom: 6,
    };

    /// Fallback that records what it was asked and never fetches anything.
    #[derive(Default)]
    struct Fake {
        calls: Vec<TileId>,
    }

    impl TiledSource for Fake {
        fn data(&mut self, tile_id: TileId) -> TileData {
            self.calls.push(tile_id);
            TileData::Missing
        }

        fn attribution(&self) -> Attribution {
            Attribution {
                text: "fake",
                url: "https://example.invalid/",
                logo_light: None,
                logo_dark: None,
            }
        }
    }

    fn key(id: TileId, db_id: i32) -> TileKey {
        TileKey {
            x: id.x,
            y: id.y,
            zoom: id.zoom,
            db_id,
        }
    }

    /// A store in a temp dir holding `PNG` at `ID` for `db_id`.
    fn store_with(db_id: i32) -> (tempfile::TempDir, Arc<TileStore>) {
        let dir = tempfile::tempdir().unwrap();
        let store = TileStore::open(&store_path(dir.path())).unwrap();
        assert!(store.insert(key(ID, db_id), None, PNG).unwrap());
        (dir, Arc::new(store))
    }

    fn ready_bytes(d: &TileData) -> Option<Vec<u8>> {
        match d {
            TileData::Ready(s) => match s.as_ref() {
                SourceData::Encoded(b) => Some(b.to_vec()),
                _ => None,
            },
            _ => None,
        }
    }

    #[test]
    fn store_path_is_in_data_dir() {
        assert_eq!(
            store_path(Path::new("/data")),
            Path::new("/data").join("maptiles.gmdb")
        );
    }

    #[test]
    fn open_store_creates_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let (store, err) = open_store(dir.path());
        assert!(store.is_some() && err.is_none());
        assert!(store_path(dir.path()).is_file());
    }

    #[test]
    fn open_store_error_gives_none_and_text() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            store_path(dir.path()),
            b"not a database, but long enough to read",
        )
        .unwrap();
        let (store, err) = open_store(dir.path());
        assert!(store.is_none());
        let err = err.unwrap();
        assert!(err.starts_with("map tile store: "), "{err}");
        assert!(err.contains("maptiles.gmdb"), "{err}");
    }

    #[test]
    fn store_hit_is_ready_and_skips_fallback() {
        let (_dir, store) = store_with(DBID_OSM);
        let mut s = StoreFirst::new(Some(store), Some(DBID_OSM), Fake::default());
        assert_eq!(ready_bytes(&s.data(ID)).as_deref(), Some(PNG));
        assert!(s.fallback.calls.is_empty());
    }

    #[test]
    fn store_miss_asks_fallback() {
        let (_dir, store) = store_with(DBID_OSM);
        let mut s = StoreFirst::new(Some(store), Some(DBID_OSM), Fake::default());
        let other = TileId { x: 35, ..ID };
        assert!(matches!(s.data(other), TileData::Missing));
        assert_eq!(s.fallback.calls, vec![other]);
    }

    #[test]
    fn no_store_asks_fallback() {
        let mut s = StoreFirst::new(None, Some(DBID_OSM), Fake::default());
        assert!(matches!(s.data(ID), TileData::Missing));
        assert_eq!(s.fallback.calls, vec![ID]);
    }

    #[test]
    fn unknown_provider_asks_fallback() {
        let (_dir, store) = store_with(DBID_OSM);
        let mut s = StoreFirst::new(Some(store), as_maps::db_id("Unknown"), Fake::default());
        assert!(matches!(s.data(ID), TileData::Missing));
        assert_eq!(s.fallback.calls, vec![ID]);
    }

    #[test]
    fn store_error_falls_back() {
        let (dir, store) = store_with(DBID_OSM);
        // A second connection drops the tables: the next lookup is a "no such table" error.
        let c = rusqlite::Connection::open(store_path(dir.path())).unwrap();
        c.execute_batch("DROP TABLE TilesData; DROP TABLE Tiles;")
            .unwrap();
        let mut s = StoreFirst::new(Some(store), Some(DBID_OSM), Fake::default());
        assert!(matches!(s.data(ID), TileData::Missing));
        assert!(matches!(s.data(ID), TileData::Missing));
        assert_eq!(s.fallback.calls, vec![ID, ID]);
        assert!(s.error_logged);
    }

    #[test]
    fn lookup_is_memoised() {
        let (dir, store) = store_with(DBID_OSM);
        let mut s = StoreFirst::new(Some(store), Some(DBID_OSM), Fake::default());
        assert_eq!(ready_bytes(&s.data(ID)).as_deref(), Some(PNG));
        // Gone from the file: the second call must not ask SQLite again.
        let c = rusqlite::Connection::open(store_path(dir.path())).unwrap();
        c.execute_batch("DELETE FROM TilesData; DELETE FROM Tiles;")
            .unwrap();
        assert_eq!(ready_bytes(&s.data(ID)).as_deref(), Some(PNG));
        assert!(s.fallback.calls.is_empty());
    }

    #[test]
    fn memo_is_cleared_when_full() {
        let (dir, store) = store_with(DBID_OSM);
        let mut s = StoreFirst::new(Some(store), Some(DBID_OSM), Fake::default());
        assert!(ready_bytes(&s.data(ID)).is_some());
        let c = rusqlite::Connection::open(store_path(dir.path())).unwrap();
        c.execute_batch("DELETE FROM TilesData; DELETE FROM Tiles;")
            .unwrap();
        for x in 0..MEMO_CAP as u32 {
            let _ = s.data(TileId { x, y: 0, zoom: 12 });
        }
        assert!(s.memo.len() <= MEMO_CAP);
        // The hit was evicted with the rest, so the deleted tile is now looked up again.
        assert!(matches!(s.data(ID), TileData::Missing));
    }

    #[test]
    fn type_must_match() {
        let (_dir, store) = store_with(DBID_OPENTOPOMAP);
        let mut s = StoreFirst::new(Some(store), Some(DBID_OSM), Fake::default());
        assert!(matches!(s.data(ID), TileData::Missing));
        assert_eq!(s.fallback.calls, vec![ID]);
    }

    fn osm_provider() -> TileProvider {
        provider_by_name("OpenStreetMap", &Secret::default())
    }

    #[test]
    fn cached_layer_serves_a_store_hit_and_leaves_a_miss_blank() {
        let (_dir, store) = store_with(DBID_OSM);
        let p = osm_provider();
        let mut s = cached_source(&p, store.clone());
        assert_eq!(ready_bytes(&s.data(ID)).as_deref(), Some(PNG));
        // A miss asks `MissingTiles`, which never fetches: the tile stays missing.
        assert!(matches!(s.data(TileId { x: 35, ..ID }), TileData::Missing));
        assert_eq!(s.stats().in_progress, 0);
        // The layer the views draw is built from that source.
        let ctx = eframe::egui::Context::default();
        let layer = cached_tile_layer(&p, store, &ctx);
        let texts: Vec<&str> = layer.attributions().iter().map(|a| a.text).collect();
        assert_eq!(texts, [p.attribution]);
        assert_eq!(layer.stats().in_progress, 0);
    }

    #[test]
    fn cache_only_store_error_does_not_promise_the_tile_server() {
        let (dir, store) = store_with(DBID_OSM);
        let c = rusqlite::Connection::open(store_path(dir.path())).unwrap();
        c.execute_batch("DROP TABLE TilesData; DROP TABLE Tiles;")
            .unwrap();
        let mut s = cached_source(&osm_provider(), store);
        assert!(matches!(s.data(ID), TileData::Missing));
        assert!(s.error_logged);
        let text = s.error_text("broken");
        assert!(text.starts_with("map tile store: broken; "), "{text}");
        assert!(!text.contains("tile server"), "{text}");
        // The HTTP-backed layer still says where its tiles come from.
        let http = StoreFirst::new(None, Some(DBID_OSM), Fake::default());
        assert_eq!(
            http.error_text("broken"),
            "map tile store: broken; tiles come from the tile server"
        );
    }

    #[test]
    fn map_tiles_go_online_only_with_the_main_map_cache_dir() {
        // As `main` does before the first HTTP client.
        let _ = rustls::crypto::ring::default_provider().install_default();
        let ctx = eframe::egui::Context::default();
        let p = osm_provider();
        let cache = tempfile::tempdir().unwrap();
        // The main map may not download: cache-only, and blank without a store.
        let policy = TilePolicy::default();
        let off = MapTiles::like_main_map(None, &policy);
        assert!(off.is_cache_only());
        assert!(off.layer(&p, &ctx).is_none());
        let (_dir, store) = store_with(DBID_OSM);
        let off = MapTiles::like_main_map(Some(store.clone()), &policy);
        assert!(off.is_cache_only());
        assert!(off.layer(&p, &ctx).is_some());
        // It may: the main map's store-first + HTTP layer, also without a store; the change
        // reaches the `MapTiles` handed out before it, and so does its revocation.
        let on = MapTiles::like_main_map(None, &policy);
        policy.set_http_cache(Some(cache.path().to_path_buf()));
        assert!(!on.is_cache_only() && !off.is_cache_only());
        let layer = on.layer(&p, &ctx).expect("an HTTP layer without a store");
        let texts: Vec<&str> = layer.attributions().iter().map(|a| a.text).collect();
        assert_eq!(texts, [p.attribution]);
        policy.set_http_cache(None);
        assert!(on.is_cache_only());
        // The provider is the policy's committed one, not the caller's own.
        let topo = provider_by_name("OpenTopoMap", &Secret::default());
        assert_eq!(on.provider_or(topo.clone()), p);
        policy.set_committed("OpenTopoMap", &Secret::default());
        assert_eq!(on.provider_or(p.clone()), topo);
        assert!(MapTiles::cache_only(Some(store)).is_cache_only());
    }

    #[test]
    fn metadata_comes_from_fallback() {
        let s = StoreFirst::new(None, None, Fake::default());
        assert_eq!(s.attribution().text, "fake");
        assert_eq!(s.tile_size(), 256);
        assert_eq!(s.max_zoom(), 19);
        assert_eq!(s.stats().in_progress, 0);
    }
}
