//! Map tile providers (seeded from `MapProvider.cs`) and the HTTP options of the tile loader.

use as_maps::{TileKey, TileStore};
use as_settings::Secret;
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasher, RandomState};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, PoisonError, RwLock};
use std::time::{Duration, Instant};
use walkers::sources::{Attribution, TileUrls};
use walkers::{
    HeaderValue, HttpOptions, HttpSource, SourceData, Stats, Style, StyledSources, TileData,
    TileId, TiledSource,
};

mod transport_dark;
use transport_dark::TransportDarkSource;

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

/// Name of Thunderforest "Transport Dark", the dark basemap ([`TilePolicy::basemap`]).
pub const TRANSPORT_DARK_NAME: &str = "Transport Dark";

/// Thunderforest "Transport Dark" with `key`. It is not in [`providers`]: the user never picks
/// it. It has no GMap `DbId`, so its tiles are never in the tile store, the map preloader or
/// "Download data for the area"; they load over HTTP into the disk cache only.
pub fn transport_dark(key: &Secret) -> TileProvider {
    TileProvider {
        name: TRANSPORT_DARK_NAME,
        url: "https://tile.thunderforest.com/transport-dark/{z}/{x}/{y}.png?apikey={apikey}".into(),
        attribution: "Maps © Thunderforest, Data © OpenStreetMap contributors",
        attribution_url: "https://www.thunderforest.com/",
        max_zoom: 22,
        api_key: key.clone(),
    }
}

/// The Thunderforest key built into release builds: the build env var
/// `AIRSCOUT_THUNDERFOREST_KEY` (the repository secret `THUNDERFOREST_API_KEY`), trimmed;
/// `None` in builds without it (local, forks). Only for Transport Dark: never shown in Options,
/// written to the settings, logged or used for OCM Landscape, the preloader or the area
/// download.
pub fn builtin_key() -> Option<Secret> {
    key_from_env(option_env!("AIRSCOUT_THUNDERFOREST_KEY"))
}

/// The key of the env var value `v`; `None` if it is missing or blank.
fn key_from_env(v: Option<&str>) -> Option<Secret> {
    v.map(str::trim).filter(|k| !k.is_empty()).map(Secret::from)
}

/// The verdict of one Thunderforest key check ([`run_dark_check`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DarkTilesCheck {
    /// The key gives Transport Dark tiles.
    Ok,
    /// Thunderforest refuses the key (invalid, revoked, quota used up): darkened tiles for the
    /// rest of the session.
    Refused,
    /// No verdict (network error, server error): checked again later.
    Failed,
}

/// The verdict of a Transport Dark answer with HTTP `status` (0: no answer) and, for a 2xx
/// status, its `body` (`None`: not read in full). 2xx with a body that decodes as an image is
/// Ok; 401, 403, 429 or 2xx with a complete body that is no image (whatever its
/// `Content-Type`) is Refused; anything else (a body read failure, a redirect, 404, 5xx)
/// Failed. The key check ([`run_dark_check`]) is judged by it.
pub fn classify_dark_answer(status: u16, body: Option<&[u8]>) -> DarkTilesCheck {
    match (status, body) {
        (200..=299, Some(b)) if is_tile_image(b) => DarkTilesCheck::Ok,
        (200..=299, Some(_)) | (401 | 403 | 429, _) => DarkTilesCheck::Refused,
        _ => DarkTilesCheck::Failed,
    }
}

/// Whether `body` decodes as an image.
fn is_tile_image(body: &[u8]) -> bool {
    decode_tile(body).is_some()
}

/// The encoded tile image `encoded`, decoded with limits: at most [`TILE_MAX_EDGE`] pixels a
/// side and 16 MiB of memory; `None` if it does not decode within them.
pub(crate) fn decode_tile(encoded: &[u8]) -> Option<image::DynamicImage> {
    let mut reader = image::ImageReader::new(std::io::Cursor::new(encoded))
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(TILE_MAX_EDGE);
    limits.max_image_height = Some(TILE_MAX_EDGE);
    limits.max_alloc = Some(16 * 1024 * 1024);
    reader.limits(limits);
    reader.decode().ok()
}

/// `img` as a PNG with nothing but its pixels: no text or other metadata chunk.
fn encode_png(img: &image::RgbaImage) -> Option<Vec<u8>> {
    use image::ImageEncoder as _;
    let mut out = Vec::new();
    image::codecs::png::PngEncoder::new_with_quality(
        &mut out,
        image::codecs::png::CompressionType::Fast,
        image::codecs::png::FilterType::Adaptive,
    )
    .write_image(
        img.as_raw(),
        img.width(),
        img.height(),
        image::ExtendedColorType::Rgba8,
    )
    .ok()?;
    Some(out)
}

/// The encoded tile image `encoded` re-encoded as a bare PNG ([`encode_png`]), so no metadata
/// of the answer (which might echo the request) is kept; `None` if it does not decode
/// ([`decode_tile`]).
pub(crate) fn clean_tile(encoded: &[u8]) -> Option<Vec<u8>> {
    encode_png(&decode_tile(encoded)?.into_rgba8())
}
/// The most of a Transport Dark body read: a 256 px tile is some tens of kB. A longer body is
/// not read in full (Failed).
pub const DARK_BODY_LIMIT: u64 = 1024 * 1024;
/// The largest tile edge decoded, in pixels; a tile is 256 or 512 pixels wide.
pub const TILE_MAX_EDGE: u32 = 1024;

/// The client of every Transport Dark request: it follows no redirect and sends no `Referer`,
/// so the key never goes to another host.
pub(crate) fn dark_client(timeout: Duration) -> reqwest::Result<reqwest::blocking::Client> {
    reqwest::blocking::Client::builder()
        .timeout(timeout)
        .user_agent(as_net::user_agent())
        .redirect(reqwest::redirect::Policy::none())
        .referer(false)
        .build()
}

/// GET `url` (a Transport Dark tile with the key) with `client` on the caller's thread: the
/// verdict ([`classify_dark_answer`]) and, when Ok, the body. Nothing of the URL or the key
/// leaves this function: a reqwest error carries the URL, so it is dropped unread.
pub(crate) fn fetch_dark(
    client: &reqwest::blocking::Client,
    url: String,
) -> (DarkTilesCheck, Option<Vec<u8>>) {
    let Ok(response) = client.get(url).send() else {
        return (DarkTilesCheck::Failed, None);
    };
    let status = response.status().as_u16();
    if !response.status().is_success() {
        return (classify_dark_answer(status, None), None);
    }
    let body = as_net::read_response(response, DARK_BODY_LIMIT).ok();
    match classify_dark_answer(status, body.as_deref()) {
        DarkTilesCheck::Ok => (DarkTilesCheck::Ok, body),
        other => (other, None),
    }
}

/// How long an Ok verdict holds before the key is checked again.
pub const RECHECK_OK: Duration = Duration::from_secs(30 * 60);
/// How long after a failed check (no verdict) the key is checked again.
pub const RETRY_FAILED: Duration = Duration::from_secs(5 * 60);

/// Check the key of `p` (Transport Dark) with one request of tile 0/0/0, on the caller's
/// thread, and give the verdict ([`fetch_dark`]): a redirect is Failed, a body that is no image
/// Refused. Nothing of the URL or the key leaves this function.
pub fn run_dark_check(p: &TileProvider) -> DarkTilesCheck {
    match dark_client(Duration::from_secs(15)) {
        Ok(client) => fetch_dark(&client, tile_url(p, 0, 0, 0)).0,
        Err(_) => DarkTilesCheck::Failed,
    }
}

/// The basemap a map draws: `provider`'s tiles, darkened while drawing if `darkened`
/// ([`Darkened`]). With `cached_dark` (Transport Dark while its key is not checked Ok yet,
/// [`TilePolicy::basemap`]) the Transport Dark tiles already in the disk cache come first and
/// `provider`'s fill the rest; nothing is requested from Transport Dark then.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Basemap {
    pub provider: TileProvider,
    pub darkened: bool,
    pub cached_dark: Option<TileProvider>,
}

impl Basemap {
    pub(crate) fn plain(provider: TileProvider) -> Self {
        Self {
            provider,
            darkened: false,
            cached_dark: None,
        }
    }

    pub(crate) fn darkened(provider: TileProvider) -> Self {
        Self {
            provider,
            darkened: true,
            cached_dark: None,
        }
    }

    /// The credit the map shows: the provider's; with `cached_dark` Transport Dark's, followed
    /// by the provider's unless Transport Dark's already names it.
    /// Whether the tiles drawn are dark: darkened, Transport Dark, or both mixed. The ink drawn
    /// over the map follows this, not the theme.
    pub fn is_dark(&self) -> bool {
        self.darkened || self.cached_dark.is_some() || self.provider.name == TRANSPORT_DARK_NAME
    }

    pub fn credit(&self) -> Cow<'static, str> {
        let own = self.provider.attribution;
        match &self.cached_dark {
            Some(td) if td.attribution.contains(own) => Cow::Borrowed(td.attribution),
            Some(td) => Cow::Owned(format!("{}; {own}", td.attribution)),
            None => Cow::Borrowed(own),
        }
    }
}

/// One colour of a light map tile in the dark style: as the CSS filter
/// `invert(1) hue-rotate(180deg) brightness(0.92) contrast(0.88) saturate(0.7)`. Inverting
/// makes the light ground dark, the hue turn brings water back to blue and parks to green, the
/// rest softens the result. Each step is clamped to 0..=1, as CSS does.
pub fn darken_rgb(p: [u8; 3]) -> [u8; 3] {
    fn clamp(c: [f32; 3]) -> [f32; 3] {
        c.map(|v| v.clamp(0.0, 1.0))
    }
    fn matrix(m: [[f32; 3]; 3], c: [f32; 3]) -> [f32; 3] {
        clamp(m.map(|row| row[0] * c[0] + row[1] * c[1] + row[2] * c[2]))
    }
    // hue-rotate(180deg): the CSS matrix with cos = -1, sin = 0.
    const HUE_180: [[f32; 3]; 3] = [
        [-0.574, 1.430, 0.144],
        [0.426, 0.430, 0.144],
        [0.426, 1.430, -0.856],
    ];
    const S: f32 = 0.7;
    const SATURATE: [[f32; 3]; 3] = [
        [0.213 + 0.787 * S, 0.715 - 0.715 * S, 0.072 - 0.072 * S],
        [0.213 - 0.213 * S, 0.715 + 0.285 * S, 0.072 - 0.072 * S],
        [0.213 - 0.213 * S, 0.715 - 0.715 * S, 0.072 + 0.928 * S],
    ];
    let c = p.map(|v| 1.0 - f32::from(v) / 255.0);
    let c = matrix(HUE_180, c);
    let c = clamp(c.map(|v| v * 0.92));
    let c = clamp(c.map(|v| (v - 0.5) * 0.88 + 0.5));
    let c = matrix(SATURATE, c);
    c.map(|v| (v * 255.0).round() as u8)
}

/// The encoded tile image `encoded` (PNG or JPEG) with every pixel through [`darken_rgb`],
/// as a PNG; `None` if it does not decode (an error body, for example).
pub fn darken_image(encoded: &[u8]) -> Option<Vec<u8>> {
    let mut img = decode_tile(encoded)?.into_rgba8();
    for px in img.pixels_mut() {
        let [r, g, b] = darken_rgb([px[0], px[1], px[2]]);
        px.0 = [r, g, b, px[3]];
    }
    encode_png(&img)
}

/// A tile source whose ready tiles are darkened ([`darken_image`]); `Loading` and `Missing`
/// pass through, and so does a tile that does not decode. Each tile is darkened once: the
/// result is memoised per [`TileId`] while `inner` answers with the same data, and the memo is
/// cleared when it holds [`MEMO_CAP`] tiles.
pub struct Darkened<F: TiledSource> {
    inner: F,
    /// Per tile: the data `inner` gave and what it was turned into.
    memo: HashMap<TileId, (Arc<SourceData>, Arc<SourceData>)>,
}

impl<F: TiledSource> Darkened<F> {
    pub fn new(inner: F) -> Self {
        Self {
            inner,
            memo: HashMap::new(),
        }
    }

    fn remember(&mut self, id: TileId, from: Arc<SourceData>, to: Arc<SourceData>) {
        if self.memo.len() >= MEMO_CAP {
            self.memo.clear();
        }
        self.memo.insert(id, (from, to));
    }
}

impl<F: TiledSource> TiledSource for Darkened<F> {
    fn data(&mut self, tile_id: TileId) -> TileData {
        let data = match self.inner.data(tile_id) {
            TileData::Ready(data) => data,
            other => return other,
        };
        if let Some((from, to)) = self.memo.get(&tile_id) {
            if Arc::ptr_eq(from, &data) {
                return TileData::Ready(to.clone());
            }
        }
        let out = match data.as_ref() {
            SourceData::Encoded(bytes) => darken_image(bytes)
                .map(|png| Arc::new(SourceData::Encoded(png.into())))
                .unwrap_or_else(|| data.clone()),
            _ => data.clone(),
        };
        self.remember(tile_id, data, out.clone());
        TileData::Ready(out)
    }

    fn attribution(&self) -> Attribution {
        self.inner.attribution()
    }

    fn tile_size(&self) -> u32 {
        self.inner.tile_size()
    }

    fn max_zoom(&self) -> u8 {
        self.inner.max_zoom()
    }

    fn stats(&self) -> Stats {
        self.inner.stats()
    }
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
pub fn tile_layer(
    p: &TileProvider,
    store: Option<Arc<TileStore>>,
    cache_dir: &Path,
    ctx: &eframe::egui::Context,
) -> StyledSources {
    styled(http_source(p, store, cache_dir, ctx), false, ctx)
}

/// The source of [`tile_layer`]. A provider without a GMap `DbId` (Transport Dark) skips the
/// store and loads every tile over HTTP.
fn http_source(
    p: &TileProvider,
    store: Option<Arc<TileStore>>,
    cache_dir: &Path,
    ctx: &eframe::egui::Context,
) -> StoreFirst<HttpSource> {
    StoreFirst::new(
        store,
        as_maps::db_id(p.name),
        HttpSource::new(
            ProviderSource(p.clone()),
            http_options(cache_dir),
            ctx.clone(),
        ),
    )
}

/// The layer of one `source`, darkened while drawing if `darkened`.
// `Style` is a unit struct only while the walkers `vector` feature is off; `default()` builds
// in both cases.
#[allow(clippy::default_constructed_unit_structs)]
fn styled(
    source: impl TiledSource + 'static,
    darkened: bool,
    ctx: &eframe::egui::Context,
) -> StyledSources {
    let layer = StyledSources::new(Style::default(), ctx.clone());
    if darkened {
        layer.with_tiled_source("", Darkened::new(source))
    } else {
        layer.with_tiled_source("", source)
    }
}

/// The one runtime tile policy of the app ([`crate::app::AppState::tile_policy`]): whether a
/// map may fetch a missing tile over HTTP (the disk cache directory of the HTTP loader, set by
/// the app shell from the data directory; `None` downloads nothing) and the committed provider
/// (`gui.map_provider` with the Thunderforest key, mirrored from the stored settings by
/// [`crate::app::AppState::sync_tile_policy`]). The main and Spectrum maps
/// ([`crate::ui::map::MapView`]) and every dialog map ([`MapTiles::like_main_map`]) read this
/// one shared value in each pass, so they always agree, and a change also applies to the maps
/// already open. It also holds the Thunderforest key in effect for Transport Dark (the user's,
/// else the built-in one) and its key check state ([`Self::dark_check_due`],
/// [`Self::dark_checked`]). Clones share the state.
#[derive(Clone, Default)]
pub struct TilePolicy(Arc<RwLock<PolicyState>>);

struct PolicyState {
    http_cache: Option<PathBuf>,
    committed: Option<TileProvider>,
    provider_override: Option<TileProvider>,
    /// `gui.map_dark`: dark UI draws a dark basemap.
    dark_map: bool,
    /// The user's Thunderforest key; never empty.
    user_key: Option<Secret>,
    /// The key built into the build ([`builtin_key`]); never empty.
    builtin_key: Option<Secret>,
    /// The check state of the key in effect.
    check: KeyCheck,
    /// The check handed out and not answered yet, whatever key is in effect now: its key id
    /// and key hash ([`Self::key_hash`]). One check at a time, also across key changes.
    in_flight: Option<(u64, u64)>,
    /// The keys refused this session (by the key check or a tile), as [`Self::key_hash`]es,
    /// never the key itself: a key in it is not checked again and its dark maps stay darkened.
    /// Apart from the key ids, which only drop stale answers.
    refused: HashSet<u64>,
    /// The hasher of [`Self::key_hash`], seeded per policy.
    key_hasher: RandomState,
    /// A map drew a dark basemap that wants a key check ([`TilePolicy::basemap`]) since the
    /// last [`TilePolicy::dark_check_due`].
    dark_wanted: AtomicBool,
    /// The URL template Transport Dark tiles are requested from instead (test seam).
    dark_request_url: Option<String>,
    /// A Transport Dark tile refused the key in effect since the last
    /// [`TilePolicy::take_dark_refusal`].
    dark_refusal_notice: AtomicBool,
}

/// The verdict on the key in effect.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum KeyVerdict {
    /// Not checked yet, or the checks so far failed: darkened tiles.
    #[default]
    Unchecked,
    /// Transport Dark.
    Ok,
    /// Darkened tiles for the rest of the session.
    Refused,
}

/// The key check state of the key in effect (the user's key, else the built-in one).
#[derive(Default)]
struct KeyCheck {
    /// The key in effect; never empty.
    key: Option<Secret>,
    /// Changes whenever `key` does, so answers for an older key are dropped.
    key_id: u64,
    verdict: KeyVerdict,
    /// When the next check is due; `None`: at once.
    next: Option<Instant>,
}

impl Default for PolicyState {
    fn default() -> Self {
        Self {
            http_cache: None,
            committed: None,
            provider_override: None,
            dark_map: true,
            user_key: None,
            builtin_key: None,
            check: KeyCheck::default(),
            in_flight: None,
            refused: HashSet::new(),
            key_hasher: RandomState::new(),
            dark_wanted: AtomicBool::new(false),
            dark_request_url: None,
            dark_refusal_notice: AtomicBool::new(false),
        }
    }
}

impl PolicyState {
    /// Take the key in effect from the user's and the built-in key; a new key starts
    /// unchecked under a new key id, or refused if it was refused this session. A check still
    /// in flight for the old key stays in flight.
    fn update_key(&mut self) {
        let key = self.user_key.clone().or_else(|| self.builtin_key.clone());
        if self.check.key != key {
            self.check = KeyCheck {
                key,
                key_id: self.check.key_id.wrapping_add(1),
                ..KeyCheck::default()
            };
            self.apply_refusals();
        }
    }

    /// The identity of `key` in [`Self::refused`] and [`Self::in_flight`].
    fn key_hash(&self, key: &Secret) -> u64 {
        self.key_hasher.hash_one(key.expose())
    }

    /// Note that Thunderforest refused the key of hash `hash`; the key in effect, if it is that
    /// key, is refused for the rest of the session.
    fn refuse(&mut self, hash: u64) {
        self.refused.insert(hash);
        self.apply_refusals();
    }

    /// The key in effect is refused if it is in [`Self::refused`].
    fn apply_refusals(&mut self) {
        let hash = self.check.key.as_ref().map(|k| self.key_hash(k));
        if hash.is_some_and(|h| self.refused.contains(&h)) {
            self.check.verdict = KeyVerdict::Refused;
            self.check.next = None;
        }
    }

    /// The provider whose URL the tiles of `p` are requested from: `p`, or for Transport Dark
    /// the URL of [`TilePolicy::set_dark_request_url`] without a key.
    fn request_provider(&self, p: &TileProvider) -> TileProvider {
        match &self.dark_request_url {
            Some(url) if p.name == TRANSPORT_DARK_NAME => TileProvider {
                url: url.clone(),
                api_key: Secret::default(),
                ..p.clone()
            },
            _ => p.clone(),
        }
    }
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

    /// Whether dark UI draws a dark basemap (`gui.map_dark`).
    pub fn set_dark_map(&self, on: bool) {
        if self.read().dark_map != on {
            self.write().dark_map = on;
        }
    }

    /// The user's Thunderforest key. It wins over the built-in key
    /// ([`Self::set_builtin_key`]); `None` or an empty key leaves the built-in one, else the
    /// dark maps stay on darkened tiles.
    pub fn set_dark_key(&self, key: Option<Secret>) {
        let key = key.filter(|k| !k.is_empty());
        if self.read().user_key != key {
            let mut st = self.write();
            st.user_key = key;
            st.update_key();
        }
    }

    /// The key built into the build ([`builtin_key`]), used for Transport Dark only while the
    /// user has none. The app shell sets it at start; test seam for other keys.
    #[doc(hidden)]
    pub fn set_builtin_key(&self, key: Option<Secret>) {
        let key = key.filter(|k| !k.is_empty());
        let mut st = self.write();
        st.builtin_key = key;
        st.update_key();
    }

    /// The key check to run now, if one is due: `(key id, Transport Dark provider)`, whose tile
    /// 0/0/0 the services request ([`run_dark_check`]). The app asks after drawing each pass.
    /// Due only if a map drew a dark basemap since the last ask ([`Self::basemap`]: dark UI,
    /// the dark map on, a key in effect, the maps may download): at once for a new key,
    /// [`RECHECK_OK`] after an Ok, [`RETRY_FAILED`] after a failure, never after a refusal.
    /// One at a time: none while a check, also one of an older key, is not answered.
    pub fn dark_check_due(&self, now: Instant) -> Option<(u64, TileProvider)> {
        let mut st = self.write();
        if !st.dark_wanted.swap(false, Ordering::Relaxed) || st.in_flight.is_some() {
            return None;
        }
        let c = &st.check;
        let key = c.key.as_ref()?;
        if !st.dark_map
            || st.http_cache.is_none()
            || c.verdict == KeyVerdict::Refused
            || c.next.is_some_and(|t| now < t)
        {
            return None;
        }
        let provider = st.request_provider(&transport_dark(key));
        let key_id = c.key_id;
        let hash = st.key_hash(key);
        st.in_flight = Some((key_id, hash));
        Some((key_id, provider))
    }

    /// Take the answer `result` of the key check `key_id` at `now`. It ends the check in
    /// flight. An answer for an older key, or an Ok for a refused key, is dropped: gives
    /// whether it was taken. A refusal counts for the key it was asked for all the same
    /// ([`PolicyState::refused`]). A failure keeps the verdict (Unchecked stays darkened, Ok
    /// stays Transport Dark).
    pub fn dark_checked(&self, key_id: u64, result: DarkTilesCheck, now: Instant) -> bool {
        let mut st = self.write();
        let asked = st.in_flight.take_if(|(id, _)| *id == key_id);
        if let (DarkTilesCheck::Refused, Some((_, hash))) = (result, asked) {
            st.refuse(hash);
        }
        if st.check.key_id != key_id {
            return false;
        }
        let current = st.check.key.as_ref().map(|k| st.key_hash(k));
        let c = &mut st.check;
        match result {
            // A key refused once stays refused (a repeated or reordered answer): not taken.
            DarkTilesCheck::Ok if c.verdict == KeyVerdict::Refused => return false,
            DarkTilesCheck::Ok => {
                c.verdict = KeyVerdict::Ok;
                c.next = Some(now + RECHECK_OK);
            }
            DarkTilesCheck::Refused => {
                if let Some(hash) = current {
                    st.refuse(hash);
                }
            }
            DarkTilesCheck::Failed => c.next = Some(now + RETRY_FAILED),
        }
        true
    }

    /// Whether a Transport Dark tile may be requested with `key`: the maps may download and
    /// Thunderforest has not refused `key` this session.
    pub(crate) fn may_fetch_dark(&self, key: &Secret) -> bool {
        let st = self.read();
        st.http_cache.is_some() && !st.refused.contains(&st.key_hash(key))
    }

    /// Note that Thunderforest refused a Transport Dark tile asked for with `key` (401, 403,
    /// 429 or a body that is no image, [`classify_dark_answer`]). As a refused key check
    /// ([`Self::dark_checked`]) it refuses that key for the session, so every dark map draws
    /// darkened tiles and the key is not checked again. If it was the key in effect and not
    /// refused yet, [`Self::take_dark_refusal`] tells the app once.
    pub(crate) fn dark_tile_refused(&self, key: &Secret) {
        let mut st = self.write();
        let hash = st.key_hash(key);
        let current = st
            .check
            .key
            .as_ref()
            .is_some_and(|k| st.key_hash(k) == hash);
        if current && st.check.verdict != KeyVerdict::Refused {
            st.dark_refusal_notice.store(true, Ordering::Relaxed);
        }
        st.refuse(hash);
    }

    /// Whether a Transport Dark tile refused the key in effect since the last call
    /// ([`Self::dark_tile_refused`]).
    pub fn take_dark_refusal(&self) -> bool {
        self.read()
            .dark_refusal_notice
            .swap(false, Ordering::Relaxed)
    }

    /// Request Transport Dark tiles from the URL template `url` instead. Only the requests
    /// change: the basemap, its probe and its credit stay the real Transport Dark. Test seam: a
    /// localhost tile server, so tests never reach Thunderforest.
    #[doc(hidden)]
    pub fn set_dark_request_url(&self, url: Option<String>) {
        self.write().dark_request_url = url;
    }

    /// The provider whose URL the tiles of `p` are requested from: `p`, or for Transport Dark
    /// the URL of [`Self::set_dark_request_url`] without a key.
    fn request_provider(&self, p: &TileProvider) -> TileProvider {
        self.read().request_provider(p)
    }

    /// The basemap of a map that would draw `chosen`. Light UI (`dark_ui` false) or the dark
    /// map off: `chosen` as it is. Else, while the maps may download and a key is in effect:
    /// Transport Dark once its check said Ok; before a verdict (not checked yet, or the checks
    /// failed, offline for example) `chosen` darkened under the Transport Dark tiles already in
    /// the disk cache ([`Basemap::cached_dark`]), with no Transport Dark request; after a
    /// refusal `chosen` darkened. Otherwise `chosen` darkened, so a map that cannot download
    /// never gets a Transport Dark layer that could only stay blank. Each map calls it in each
    /// pass it is drawn; a dark one with a key and downloads marks the key check as wanted
    /// ([`Self::dark_check_due`]).
    pub fn basemap(&self, chosen: TileProvider, dark_ui: bool) -> Basemap {
        let st = self.read();
        if !dark_ui || !st.dark_map {
            return Basemap::plain(chosen);
        }
        if st.check.key.is_some() && st.http_cache.is_some() {
            st.dark_wanted.store(true, Ordering::Relaxed);
        }
        match (&st.check.key, st.check.verdict, st.http_cache.is_some()) {
            (Some(key), KeyVerdict::Ok, true) => Basemap::plain(transport_dark(key)),
            (Some(key), KeyVerdict::Unchecked, true) => Basemap {
                cached_dark: Some(transport_dark(key)),
                ..Basemap::darkened(chosen)
            },
            _ => Basemap::darkened(chosen),
        }
    }
}

/// Where a map takes its tiles from (owner 2026-11-30: the dialog maps online like the main
/// map).
///
/// The local `store` comes first. [`Self::like_main_map`] follows the app's [`TilePolicy`] in
/// each pass: while it may download, a missing tile is fetched with the main map's layer
/// ([`tile_layer`]: same provider URL, user agent, attribution and disk cache), else the layer
/// is the cache-only one ([`cached_source`]) and nothing is downloaded; the provider is the
/// policy's committed one, never an unsaved Options draft. [`Self::cache_only`] (dialogs and
/// the first-run wizard built without the app) never downloads and draws the caller's own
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

    /// The provider the tiles of `p` are requested from ([`TilePolicy::request_provider`]).
    fn request_provider(&self, p: &TileProvider) -> TileProvider {
        match &self.policy {
            Some(policy) => policy.request_provider(p),
            None => p.clone(),
        }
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

    /// The basemap of a map whose own provider is `own`: with a policy its
    /// [`TilePolicy::basemap`] of [`Self::provider_or`]; a cache-only map has no `gui.map_dark`
    /// of its own and takes it as on (the default), so dark UI darkens its provider.
    pub fn basemap(&self, own: TileProvider, dark_ui: bool) -> Basemap {
        let provider = self.provider_or(own);
        match &self.policy {
            Some(p) => p.basemap(provider, dark_ui),
            None if dark_ui => Basemap::darkened(provider),
            None => Basemap::plain(provider),
        }
    }

    /// The map layer of `b`; `None` for a cache-only layer without a store (a blank map).
    pub fn layer(&self, b: &Basemap, ctx: &eframe::egui::Context) -> Option<StyledSources> {
        self.source(b, ctx)
            .map(|source| styled(AnySource(source), false, ctx))
    }

    /// The tile source of [`Self::layer`], darkened as `b` says. While the layer may download,
    /// Transport Dark has a source of its own ([`TransportDarkSource`]: its own requests and
    /// disk cache, never walkers' HTTP cache, which would keep the key), and a basemap with
    /// [`Basemap::cached_dark`] draws its cached Transport Dark tiles over the provider's.
    pub(crate) fn source(
        &self,
        b: &Basemap,
        ctx: &eframe::egui::Context,
    ) -> Option<Box<dyn TiledSource>> {
        let maybe_darkened = |source: Box<dyn TiledSource>| -> Box<dyn TiledSource> {
            if b.darkened {
                Box::new(Darkened::new(AnySource(source)))
            } else {
                source
            }
        };
        let (Some(dir), Some(policy)) = (self.http_cache(), &self.policy) else {
            return self
                .store
                .as_ref()
                .map(|st| maybe_darkened(Box::new(cached_source(&b.provider, st.clone()))));
        };
        if b.provider.name == TRANSPORT_DARK_NAME {
            return Some(Box::new(TransportDarkSource::online(
                &b.provider,
                self.request_provider(&b.provider),
                &dir,
                policy.clone(),
                ctx,
            )));
        }
        let chosen = maybe_darkened(Box::new(http_source(
            &b.provider,
            self.store.clone(),
            &dir,
            ctx,
        )));
        Some(match &b.cached_dark {
            Some(td) => Box::new(TransportDarkSource::cached(td, &dir, chosen)),
            None => chosen,
        })
    }
}

/// Any tile source, so one layer type takes each of them.
struct AnySource(Box<dyn TiledSource>);

impl TiledSource for AnySource {
    fn data(&mut self, tile_id: TileId) -> TileData {
        self.0.data(tile_id)
    }

    fn attribution(&self) -> Attribution {
        self.0.attribution()
    }

    fn tile_size(&self) -> u32 {
        self.0.tile_size()
    }

    fn max_zoom(&self) -> u8 {
        self.0.max_zoom()
    }

    fn stats(&self) -> Stats {
        self.0.stats()
    }
}

/// The basemap layer of one dialog or wizard map: built from a [`MapTiles`] and rebuilt when
/// the basemap or the download policy changes.
#[derive(Default)]
pub(crate) struct MapLayer {
    tiles: Option<StyledSources>,
    /// The basemap of `tiles` and whether they download.
    key: Option<(Basemap, bool)>,
}

impl MapLayer {
    /// Bring the layer up to date with `source` (the basemap from [`MapTiles::basemap`] of
    /// `own` in the theme of `ui`, the map's own) and record the probe of the map `name`.
    pub(crate) fn update(
        &mut self,
        ui: &eframe::egui::Ui,
        name: &str,
        source: &MapTiles,
        own: TileProvider,
    ) {
        let ctx = ui.ctx();
        let basemap = source.basemap(own, ui.visuals().dark_mode);
        let online = !source.is_cache_only();
        let key = (basemap, online);
        if self.key.as_ref() != Some(&key) {
            self.tiles = source.layer(&key.0, ctx);
            self.key = Some(key.clone());
        }
        record_basemap_probe(ctx, name, &key.0, !online);
    }

    /// The layer, if any (none: a cache-only map without a store).
    pub(crate) fn tiles_mut(&mut self) -> Option<&mut StyledSources> {
        self.tiles.as_mut()
    }

    /// Whether a layer exists.
    pub(crate) fn is_some(&self) -> bool {
        self.tiles.is_some()
    }

    /// Whether the drawn tiles are dark ([`Basemap::is_dark`]); `None` without a layer, where
    /// the map shows its background instead.
    pub(crate) fn tiles_dark(&self) -> Option<bool> {
        self.tiles.as_ref()?;
        self.key.as_ref().map(|(b, _)| b.is_dark())
    }

    /// The credit of the drawn basemap ([`Basemap::credit`]), `None` without a layer. The map
    /// paints it with the main map's painter ([`crate::ui::map::draw_credit`]).
    pub(crate) fn credit(&self) -> Option<Cow<'static, str>> {
        self.tiles.as_ref()?;
        self.key.as_ref().map(|(b, _)| b.credit())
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
    /// Whether the layer is the cache-only one ([`cached_source`]); `false` for the main
    /// map's store-first + HTTP layer ([`tile_layer`], see [`MapTiles`]).
    pub cached_only: bool,
    /// Whether the tiles are darkened while drawing ([`Basemap::darkened`]).
    pub darkened: bool,
    /// Whether cached Transport Dark tiles come first ([`Basemap::cached_dark`]).
    pub cached_dark: bool,
}

/// The per-context storage of [`MapProbe`]s.
const MAP_PROBES: &str = "airscout.tiles.map_probes";

/// Record that the dialog map `name` is drawn with `provider` in this pass; every dialog map
/// calls it in each pass in which it shows its walkers map. `cached_only` is true for a layer
/// built on [`cached_source`]. A no-op while the forms trace is off
/// ([`crate::ui::forms::trace::enable`]), so production records nothing.
#[doc(hidden)]
pub fn record_map_probe(
    ctx: &eframe::egui::Context,
    name: &str,
    provider: &TileProvider,
    cached_only: bool,
) {
    record_basemap_probe(ctx, name, &Basemap::plain(provider.clone()), cached_only);
}

/// [`record_map_probe`] of the basemap `b`, with its darkening.
#[doc(hidden)]
pub fn record_basemap_probe(
    ctx: &eframe::egui::Context,
    name: &str,
    b: &Basemap,
    cached_only: bool,
) {
    if !crate::ui::forms::trace::is_enabled(ctx) {
        return;
    }
    ctx.data_mut(|d| {
        d.get_temp_mut_or(eframe::egui::Id::unique(MAP_PROBES), Vec::new())
            .push(MapProbe {
                name: name.to_owned(),
                url: b.provider.url.clone(),
                cached_only,
                darkened: b.darkened,
                cached_dark: b.cached_dark.is_some(),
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

/// The source of provider `p` drawn only from the tiles already in `store`: on a cache miss
/// the tile is left missing (blank) and nothing is downloaded. The dialog maps use it while the
/// main map may not download, and the first-run wizard always ([`MapTiles`]).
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
        let layer = MapTiles::cache_only(Some(store))
            .layer(&Basemap::plain(p.clone()), &ctx)
            .unwrap();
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
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
        let ctx = eframe::egui::Context::default();
        let p = osm_provider();
        let cache = tempfile::tempdir().unwrap();
        // The main map may not download: cache-only, and blank without a store.
        let policy = TilePolicy::default();
        let off = MapTiles::like_main_map(None, &policy);
        assert!(off.is_cache_only());
        assert!(off.layer(&Basemap::plain(p.clone()), &ctx).is_none());
        let (_dir, store) = store_with(DBID_OSM);
        let off = MapTiles::like_main_map(Some(store.clone()), &policy);
        assert!(off.is_cache_only());
        assert!(off.layer(&Basemap::plain(p.clone()), &ctx).is_some());
        // It may: the main map's store-first + HTTP layer, also without a store; the change
        // reaches the `MapTiles` handed out before it, and so does its revocation.
        let on = MapTiles::like_main_map(None, &policy);
        policy.set_http_cache(Some(cache.path().to_path_buf()));
        assert!(!on.is_cache_only() && !off.is_cache_only());
        let layer = on
            .layer(&Basemap::plain(p.clone()), &ctx)
            .expect("an HTTP layer without a store");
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

    /// Relative luminance in 0..=255 (Rec. 709 weights).
    fn luma([r, g, b]: [u8; 3]) -> f32 {
        0.2126 * f32::from(r) + 0.7152 * f32::from(g) + 0.0722 * f32::from(b)
    }

    #[test]
    fn darken_rgb_turns_white_dark_and_keeps_hue() {
        assert!(luma(darken_rgb([255, 255, 255])) < 40.0);
        // Black roads and labels turn light.
        assert!(luma(darken_rgb([0, 0, 0])) > 180.0);
        // OSM water stays bluish, parks stay greenish.
        let water = darken_rgb([170, 211, 223]);
        assert!(water[2] > water[0], "{water:?}");
        let park = darken_rgb([200, 230, 180]);
        assert!(park[1] > park[0] && park[1] > park[2], "{park:?}");
    }

    /// A PNG of `w`×`h` pixels, all `rgb`.
    fn png_of(w: u32, h: u32, rgb: [u8; 3]) -> Vec<u8> {
        let img = image::RgbImage::from_pixel(w, h, image::Rgb(rgb));
        let mut out = std::io::Cursor::new(Vec::new());
        img.write_to(&mut out, image::ImageFormat::Png).unwrap();
        out.into_inner()
    }

    #[test]
    fn darken_image_round_trips_a_png() {
        let out = darken_image(&png_of(2, 2, [255, 255, 255])).expect("a PNG");
        assert_eq!(image::guess_format(&out).unwrap(), image::ImageFormat::Png);
        let img = image::load_from_memory(&out).unwrap().into_rgba8();
        assert_eq!(img.dimensions(), (2, 2));
        for p in img.pixels() {
            assert!(luma([p[0], p[1], p[2]]) < 40.0, "{p:?}");
            assert_eq!(p[3], 255);
        }
    }

    #[test]
    fn darken_image_rejects_non_images() {
        assert_eq!(darken_image(b"{\"error\":1}"), None);
        assert_eq!(darken_image(PNG), None);
    }

    /// A source with a white PNG at `ID`, `Loading` at x 35 and `Missing` elsewhere; counts its
    /// calls.
    struct Tiles {
        png: Arc<SourceData>,
        calls: usize,
    }

    impl TiledSource for Tiles {
        fn data(&mut self, tile_id: TileId) -> TileData {
            self.calls += 1;
            match tile_id.x {
                _ if tile_id == ID => TileData::Ready(self.png.clone()),
                35 => TileData::Loading,
                _ => TileData::Missing,
            }
        }

        fn attribution(&self) -> Attribution {
            Fake::default().attribution()
        }

        fn max_zoom(&self) -> u8 {
            17
        }
    }

    #[test]
    fn darkened_source_darkens_ready_tiles_and_passes_missing() {
        let png = png_of(4, 4, [255, 255, 255]);
        let mut s = Darkened::new(Tiles {
            png: Arc::new(SourceData::Encoded(png.clone().into())),
            calls: 0,
        });
        let TileData::Ready(first) = s.data(ID) else {
            panic!("ready")
        };
        let bytes = ready_bytes(&TileData::Ready(first.clone())).unwrap();
        assert_ne!(bytes, png);
        let img = image::load_from_memory(&bytes).unwrap().into_rgb8();
        assert!(img.pixels().all(|p| luma(p.0) < 40.0));
        // Darkened once: the second answer is the memoised tile.
        let TileData::Ready(second) = s.data(ID) else {
            panic!("ready")
        };
        assert!(Arc::ptr_eq(&first, &second));
        assert!(matches!(s.data(TileId { x: 35, ..ID }), TileData::Loading));
        assert!(matches!(s.data(TileId { x: 36, ..ID }), TileData::Missing));
        assert_eq!(s.inner.calls, 4);
        assert_eq!(s.attribution().text, "fake");
        assert_eq!(s.max_zoom(), 17);
        // A body that is no image passes as it is.
        let json = Arc::new(SourceData::Encoded(b"{\"error\":1}".to_vec().into()));
        let mut s = Darkened::new(Tiles {
            png: json.clone(),
            calls: 0,
        });
        let TileData::Ready(got) = s.data(ID) else {
            panic!("ready")
        };
        assert!(Arc::ptr_eq(&got, &json));
    }

    #[test]
    fn darkened_memo_is_capped() {
        let mut s = Darkened::new(Tiles {
            png: Arc::new(SourceData::Encoded(png_of(1, 1, [9, 9, 9]).into())),
            calls: 0,
        });
        for _ in 0..=MEMO_CAP {
            let _ = s.data(ID);
        }
        for x in 0..MEMO_CAP as u32 + 2 {
            s.remember(
                TileId { x, y: 0, zoom: 3 },
                s.inner.png.clone(),
                s.inner.png.clone(),
            );
        }
        assert!(s.memo.len() <= MEMO_CAP);
    }

    #[test]
    fn basemap_rules() {
        let key = Secret::from("TE1STKEY");
        let chosen = osm_provider();
        let dark = transport_dark(&key);
        let plain = Basemap::plain(chosen.clone());
        let darkened = Basemap::darkened(chosen.clone());
        let td = Basemap::plain(dark.clone());
        // Before a verdict: the chosen provider darkened under the cached Transport Dark tiles.
        let mixed = Basemap {
            cached_dark: Some(dark.clone()),
            ..darkened.clone()
        };
        let some = Some(key.clone());
        let empty = Some(Secret::default());
        // (dark UI, map_dark, key in effect, may download) → basemap
        let table = [
            (false, true, some.clone(), true, &plain),
            (false, false, some.clone(), true, &plain),
            (false, true, None, false, &plain),
            (true, false, some.clone(), true, &plain),
            (true, false, None, false, &plain),
            (true, true, some.clone(), true, &td),
            (true, true, None, true, &darkened),
            (true, true, empty, true, &darkened),
            (true, true, some.clone(), false, &darkened),
            (true, true, None, false, &darkened),
        ];
        let cache = tempfile::tempdir().unwrap();
        let now = Instant::now();
        for (dark_ui, map_dark, key, may_download, want) in table {
            let p = TilePolicy::default();
            p.set_dark_map(map_dark);
            p.set_dark_key(key.clone());
            p.set_http_cache(may_download.then(|| cache.path().to_path_buf()));
            // The key check, where one is due, says Ok.
            let _ = p.basemap(chosen.clone(), dark_ui);
            if let Some((id, _)) = p.dark_check_due(now) {
                p.dark_checked(id, DarkTilesCheck::Ok, now);
            }
            let at = format!("{dark_ui} {map_dark} {key:?} {may_download}");
            assert_eq!(&p.basemap(chosen.clone(), dark_ui), want, "{at}");
        }
        // The dark map is on by default, as `gui.map_dark` is.
        assert_eq!(
            TilePolicy::default().basemap(chosen.clone(), true),
            darkened
        );
        // A dialog map that follows the policy draws the policy's provider.
        let p = TilePolicy::default();
        p.set_dark_key(Some(key.clone()));
        let topo = provider_by_name("OpenTopoMap", &Secret::default());
        let follows = MapTiles::like_main_map(None, &p);
        assert_eq!(follows.basemap(topo.clone(), true), darkened);
        p.set_http_cache(Some(cache.path().to_path_buf()));
        assert_eq!(follows.basemap(topo.clone(), true), mixed);
        // A failed check (offline) keeps it; only Ok makes it Transport Dark.
        answer_check(&p, now, DarkTilesCheck::Failed);
        assert_eq!(follows.basemap(topo.clone(), true), mixed);
        answer_check(&p, now + RETRY_FAILED, DarkTilesCheck::Ok);
        assert_eq!(follows.basemap(topo.clone(), true), td);
        assert_eq!(follows.basemap(topo.clone(), false), plain);
        // The test seam redirects only the Transport Dark requests, never the basemap.
        let local = "http://127.0.0.1:1/{z}/{x}/{y}.png";
        p.set_dark_request_url(Some(local.into()));
        assert_eq!(follows.basemap(topo.clone(), true), td);
        assert_eq!(follows.basemap(topo.clone(), false), plain);
        let req = follows.request_provider(&td.provider);
        assert_eq!((req.name, req.url.as_str()), (TRANSPORT_DARK_NAME, local));
        assert!(req.api_key.is_empty());
        assert_eq!(follows.request_provider(&topo), topo);
        p.set_dark_key(None);
        assert_eq!(follows.basemap(topo.clone(), true), darkened);
        // A refused key: darkened only, no cached Transport Dark tiles.
        p.set_dark_key(Some(Secret::from("TE2STKEY")));
        answer_check(&p, now, DarkTilesCheck::Refused);
        assert_eq!(follows.basemap(topo.clone(), true), darkened);
        // Cache-only maps have no policy: dark UI darkens their own (or override) provider.
        let own = MapTiles::cache_only(None);
        let topo_dark = Basemap::darkened(topo.clone());
        assert_eq!(own.basemap(topo.clone(), true), topo_dark);
        assert_eq!(
            own.basemap(topo.clone(), false),
            Basemap {
                darkened: false,
                ..topo_dark.clone()
            }
        );
        let over = MapTiles::cache_only(None).with_provider_override(Some(chosen.clone()));
        assert_eq!(over.basemap(topo, true), darkened);
    }

    /// Ruling A: a map that draws cached Transport Dark tiles over the chosen provider's credits
    /// both, the chosen one only if Transport Dark's credit does not already name it.
    #[test]
    fn a_mixed_basemap_credits_transport_dark_and_the_chosen_provider() {
        let dark = transport_dark(&Secret::from("TE1STKEY"));
        let mixed = |chosen| Basemap {
            cached_dark: Some(dark.clone()),
            ..Basemap::darkened(chosen)
        };
        assert_eq!(mixed(osm_provider()).credit(), dark.attribution);
        let topo = provider_by_name("OpenTopoMap", &Secret::default());
        assert_eq!(
            mixed(topo.clone()).credit(),
            format!("{}; {}", dark.attribution, topo.attribution)
        );
        assert_eq!(Basemap::darkened(topo.clone()).credit(), topo.attribution);
    }

    #[test]
    fn transport_dark_is_never_in_the_store() {
        assert_eq!(as_maps::db_id(TRANSPORT_DARK_NAME), None);
        // So its layer skips the store and asks the tile server for every tile.
        let (_dir, store) = store_with(DBID_OSM);
        let mut s = StoreFirst::new(
            Some(store),
            as_maps::db_id(TRANSPORT_DARK_NAME),
            Fake::default(),
        );
        assert!(matches!(s.data(ID), TileData::Missing));
        assert_eq!(s.fallback.calls, vec![ID]);
        // No mirror: neither the preloader nor "Download data for the area" fetches it.
        let mirror = as_settings::Settings::default().background.map_mirror_url;
        assert!(crate::map_preloader::map_mirror_ok(TRANSPORT_DARK_NAME, &mirror).is_err());
    }

    #[test]
    fn darkened_layers_keep_the_credit_of_the_chosen_provider() {
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
        let ctx = eframe::egui::Context::default();
        let (_dir, store) = store_with(DBID_OSM);
        let b = Basemap::darkened(osm_provider());
        let cached = MapTiles::cache_only(Some(store.clone()));
        let layer = cached.layer(&b, &ctx).expect("a cache-only layer");
        let texts: Vec<&str> = layer.attributions().iter().map(|a| a.text).collect();
        assert_eq!(texts, [b.provider.attribution]);
        let policy = TilePolicy::default();
        let cache = tempfile::tempdir().unwrap();
        policy.set_http_cache(Some(cache.path().to_path_buf()));
        let online = MapTiles::like_main_map(Some(store), &policy);
        let layer = online.layer(&b, &ctx).expect("an HTTP layer");
        let texts: Vec<&str> = layer.attributions().iter().map(|a| a.text).collect();
        assert_eq!(texts, [b.provider.attribution]);
    }

    #[test]
    fn map_layer_follows_the_basemap() {
        let ctx = eframe::egui::Context::default();
        ctx.set_theme(eframe::egui::Theme::Dark);
        let (_dir, store) = store_with(DBID_OSM);
        let source = MapTiles::cache_only(Some(store));
        let mut layer = MapLayer::default();
        let update = |ctx: &eframe::egui::Context, layer: &mut MapLayer| {
            let mut out = ctx.run_ui(Default::default(), |ui| {
                layer.update(ui, "gm_Test", &source, osm_provider());
            });
            out.textures_delta.clear();
        };
        update(&ctx, &mut layer);
        assert_eq!(layer.key, Some((Basemap::darkened(osm_provider()), false)));
        assert_eq!(layer.credit().as_deref(), Some(osm_provider().attribution));
        ctx.set_theme(eframe::egui::Theme::Light);
        update(&ctx, &mut layer);
        assert_eq!(layer.key.as_ref().map(|(b, _)| b.darkened), Some(false));
    }

    /// A policy whose maps may download.
    fn online_policy(cache: &tempfile::TempDir) -> TilePolicy {
        let p = TilePolicy::default();
        p.set_http_cache(Some(cache.path().to_path_buf()));
        p
    }

    /// The key check intervals of the spec, independent of [`RETRY_FAILED`] and [`RECHECK_OK`].
    const FIVE_MIN: Duration = Duration::from_secs(5 * 60);
    const HALF_HOUR: Duration = Duration::from_secs(30 * 60);
    /// Just before a deadline.
    const JUST: Duration = Duration::from_secs(1);

    /// Draw one dark map with `p`, as a map does in each pass, then take the key check due at
    /// `now`, as the app does after drawing.
    fn due(p: &TilePolicy, now: Instant) -> Option<(u64, TileProvider)> {
        let _ = p.basemap(osm_provider(), true);
        p.dark_check_due(now)
    }

    /// Answer the key check that is due now with `result`; its key id and provider.
    fn answer_check(p: &TilePolicy, now: Instant, result: DarkTilesCheck) -> (u64, TileProvider) {
        let (id, provider) = due(p, now).expect("a key check is due");
        p.dark_checked(id, result, now);
        (id, provider)
    }

    fn dark_of(key: &str) -> Basemap {
        Basemap::plain(transport_dark(&Secret::from(key)))
    }

    /// The basemap before a verdict on `key`: OpenStreetMap darkened, under the cached
    /// Transport Dark tiles.
    fn unverified(key: &str) -> Basemap {
        Basemap {
            cached_dark: Some(transport_dark(&Secret::from(key))),
            ..Basemap::darkened(osm_provider())
        }
    }

    #[test]
    fn classify_dark_answer_table() {
        use DarkTilesCheck::*;
        let png = png_bytes();
        let png: &[u8] = &png;
        let truncated = &png[..png.len() / 2];
        let table: [(u16, Option<&[u8]>, DarkTilesCheck); 15] = [
            (200, Some(png), Ok),
            (203, Some(png), Ok),
            // A complete body that is no tile image, whatever its Content-Type said.
            (200, Some(b""), Refused),
            (200, Some(b"{}"), Refused),
            (200, Some(truncated), Refused),
            (204, Some(b""), Refused),
            // The body of a 2xx could not be read in full: no verdict.
            (200, None, Failed),
            (401, None, Refused),
            (403, Some(png), Refused),
            (429, Some(b"slow down"), Refused),
            (500, Some(png), Failed),
            (301, Some(png), Failed),
            (307, None, Failed),
            (404, Some(b"{}"), Failed),
            (0, None, Failed),
        ];
        for (status, body, want) in table {
            let len = body.map(<[u8]>::len);
            assert_eq!(classify_dark_answer(status, body), want, "{status} {len:?}");
        }
    }

    /// A 1×1 PNG.
    fn png_bytes() -> Vec<u8> {
        let mut out = std::io::Cursor::new(Vec::new());
        image::RgbaImage::new(1, 1)
            .write_to(&mut out, image::ImageFormat::Png)
            .unwrap();
        out.into_inner()
    }

    /// An HTTP/1.1 response with `head` (status line and headers) and `body`, leaked for
    /// [`serve_once`].
    fn http_answer(head: &str, body: &[u8]) -> &'static [u8] {
        let mut r = format!("{head}\r\nConnection: close\r\n\r\n").into_bytes();
        r.extend_from_slice(body);
        Box::leak(r.into_boxed_slice())
    }

    #[test]
    fn builtin_key_is_trimmed_and_never_empty() {
        assert_eq!(key_from_env(None), None);
        assert_eq!(key_from_env(Some("")), None);
        assert_eq!(key_from_env(Some(" \n")), None);
        assert_eq!(
            key_from_env(Some(" BUILTIN\n")).map(|k| k.expose().to_owned()),
            Some("BUILTIN".to_owned())
        );
    }

    #[test]
    fn user_key_wins_over_builtin_and_builtin_only_for_transport_dark() {
        let cache = tempfile::tempdir().unwrap();
        let now = Instant::now();
        let p = online_policy(&cache);
        p.set_builtin_key(Some(Secret::from("BUILTIN")));
        // As `AppState::sync_tile_policy` passes it: the user's key, here empty.
        p.set_dark_key(Some(Secret::default()));
        let (_, asked) = answer_check(&p, now, DarkTilesCheck::Ok);
        assert_eq!(asked, transport_dark(&Secret::from("BUILTIN")));
        assert_eq!(p.basemap(osm_provider(), true), dark_of("BUILTIN"));
        // Never OCM Landscape: the chosen provider takes only the user's key.
        assert!(providers(&Secret::default())
            .iter()
            .all(|q| q.name != THUNDERFOREST_NAME && q.api_key.is_empty()));
        p.set_committed(THUNDERFOREST_NAME, &Secret::default());
        assert_eq!(p.provider(), osm_provider());
        assert_eq!(
            p.basemap(p.provider(), false),
            Basemap::plain(osm_provider())
        );
        // The user's key wins, after its own check.
        p.set_dark_key(Some(Secret::from("TE1STKEY")));
        assert_eq!(p.basemap(osm_provider(), true), unverified("TE1STKEY"));
        let (_, asked) = answer_check(&p, now, DarkTilesCheck::Ok);
        assert_eq!(asked.api_key, Secret::from("TE1STKEY"));
        assert_eq!(p.basemap(osm_provider(), true), dark_of("TE1STKEY"));
    }

    #[test]
    fn refused_key_falls_back_to_darkened_for_the_session() {
        let cache = tempfile::tempdir().unwrap();
        let now = Instant::now();
        let p = online_policy(&cache);
        p.set_dark_key(Some(Secret::from("TE1STKEY")));
        // Unchecked: darkened, with the cached Transport Dark tiles, until the check says Ok.
        assert_eq!(p.basemap(osm_provider(), true), unverified("TE1STKEY"));
        answer_check(&p, now, DarkTilesCheck::Ok);
        assert_eq!(p.basemap(osm_provider(), true), dark_of("TE1STKEY"));
        // The re-check after 30 minutes is refused (quota used up, key revoked).
        assert!(due(&p, now + HALF_HOUR - JUST).is_none());
        answer_check(&p, now + HALF_HOUR, DarkTilesCheck::Refused);
        assert_eq!(
            p.basemap(osm_provider(), true),
            Basemap::darkened(osm_provider())
        );
        // No further Transport Dark request in the session.
        for later in [FIVE_MIN, HALF_HOUR, HALF_HOUR * 10] {
            assert!(due(&p, now + HALF_HOUR + later).is_none());
        }
        assert_eq!(
            p.basemap(osm_provider(), true),
            Basemap::darkened(osm_provider())
        );
    }

    #[test]
    fn new_key_resets_a_refused_verdict() {
        let cache = tempfile::tempdir().unwrap();
        let now = Instant::now();
        let p = online_policy(&cache);
        p.set_builtin_key(Some(Secret::from("BUILTIN")));
        p.set_dark_key(Some(Secret::from("TE1STKEY")));
        answer_check(&p, now, DarkTilesCheck::Refused);
        assert_eq!(
            p.basemap(osm_provider(), true),
            Basemap::darkened(osm_provider())
        );
        // Another key in Options: checked anew, its verdict is its own.
        p.set_dark_key(Some(Secret::from("TE2STKEY")));
        let (_, asked) = answer_check(&p, now, DarkTilesCheck::Ok);
        assert_eq!(asked.api_key, Secret::from("TE2STKEY"));
        assert_eq!(p.basemap(osm_provider(), true), dark_of("TE2STKEY"));
        // The key cleared while Transport Dark is drawn: the built-in key, after its check.
        p.set_dark_key(Some(Secret::default()));
        assert_eq!(p.basemap(osm_provider(), true), unverified("BUILTIN"));
        let (_, asked) = answer_check(&p, now, DarkTilesCheck::Ok);
        assert_eq!(asked.api_key, Secret::from("BUILTIN"));
        assert_eq!(p.basemap(osm_provider(), true), dark_of("BUILTIN"));
        // No key at all: darkened, and nothing to check.
        p.set_builtin_key(None);
        assert_eq!(
            p.basemap(osm_provider(), true),
            Basemap::darkened(osm_provider())
        );
        assert!(due(&p, now).is_none());
    }

    /// Review (Ruling C): a refused key is remembered for the session, apart from the key ids
    /// that drop stale answers. Refuse the built-in key, check a personal one, clear it: the
    /// built-in key is not checked again and the maps stay darkened.
    #[test]
    fn refused_keys_are_remembered_for_the_session() {
        let cache = tempfile::tempdir().unwrap();
        let now = Instant::now();
        let p = online_policy(&cache);
        p.set_builtin_key(Some(Secret::from("BUILTIN")));
        let (_, asked) = answer_check(&p, now, DarkTilesCheck::Refused);
        assert_eq!(asked.api_key, Secret::from("BUILTIN"));
        let darkened = Basemap::darkened(osm_provider());
        assert_eq!(p.basemap(osm_provider(), true), darkened);
        // A personal key: checked, Transport Dark.
        p.set_dark_key(Some(Secret::from("TE1STKEY")));
        let (_, asked) = answer_check(&p, now, DarkTilesCheck::Ok);
        assert_eq!(asked.api_key, Secret::from("TE1STKEY"));
        assert_eq!(p.basemap(osm_provider(), true), dark_of("TE1STKEY"));
        // Cleared: the built-in key again, never checked again.
        p.set_dark_key(Some(Secret::default()));
        for later in [Duration::ZERO, FIVE_MIN, HALF_HOUR * 10] {
            assert!(due(&p, now + later).is_none(), "{later:?}");
        }
        assert_eq!(p.basemap(osm_provider(), true), darkened);
        // The same key typed in as the user's key is the same refused key.
        p.set_dark_key(Some(Secret::from("BUILTIN")));
        assert!(due(&p, now).is_none());
        assert_eq!(p.basemap(osm_provider(), true), darkened);
        // A different key is checked.
        p.set_dark_key(Some(Secret::from("TE2STKEY")));
        let (_, asked) = due(&p, now).expect("a check of the new key");
        assert_eq!(asked.api_key, Secret::from("TE2STKEY"));
    }

    /// A refusal that arrives after the key changed is not taken for the key in effect, but
    /// still counts for the key it was asked for.
    #[test]
    fn a_late_refusal_is_remembered_for_its_key() {
        let cache = tempfile::tempdir().unwrap();
        let now = Instant::now();
        let p = online_policy(&cache);
        p.set_dark_key(Some(Secret::from("TE1STKEY")));
        let (old, _) = due(&p, now).expect("a check");
        p.set_dark_key(Some(Secret::from("TE2STKEY")));
        assert!(!p.dark_checked(old, DarkTilesCheck::Refused, now));
        let (_, asked) = answer_check(&p, now, DarkTilesCheck::Ok);
        assert_eq!(asked.api_key, Secret::from("TE2STKEY"));
        assert_eq!(p.basemap(osm_provider(), true), dark_of("TE2STKEY"));
        p.set_dark_key(Some(Secret::from("TE1STKEY")));
        assert!(due(&p, now).is_none());
        assert_eq!(
            p.basemap(osm_provider(), true),
            Basemap::darkened(osm_provider())
        );
    }

    #[test]
    fn stale_check_results_are_dropped() {
        let cache = tempfile::tempdir().unwrap();
        let now = Instant::now();
        let p = online_policy(&cache);
        p.set_dark_key(Some(Secret::from("TE1STKEY")));
        let (old, _) = due(&p, now).expect("a check");
        // One at a time.
        assert!(due(&p, now).is_none());
        // A new key waits until the check of the old key is answered.
        p.set_dark_key(Some(Secret::from("TE2STKEY")));
        assert!(due(&p, now).is_none());
        // The answer for the old key changes nothing, but frees the way for the new key.
        assert!(!p.dark_checked(old, DarkTilesCheck::Ok, now));
        assert_eq!(p.basemap(osm_provider(), true), unverified("TE2STKEY"));
        let (new, asked) = due(&p, now).expect("a check of the new key");
        assert_ne!(old, new);
        assert_eq!(asked.api_key, Secret::from("TE2STKEY"));
        // A late or repeated answer for the old key neither frees nor changes anything.
        assert!(!p.dark_checked(old, DarkTilesCheck::Ok, now));
        assert!(due(&p, now).is_none());
        assert!(p.dark_checked(new, DarkTilesCheck::Refused, now));
        assert!(!p.dark_checked(old, DarkTilesCheck::Ok, now));
        assert_eq!(
            p.basemap(osm_provider(), true),
            Basemap::darkened(osm_provider())
        );
        // Back to the first key while nothing runs: checked anew under a third id.
        p.set_dark_key(Some(Secret::from("TE1STKEY")));
        let (third, _) = due(&p, now).expect("a check of the key in effect");
        assert!(third != old && third != new);
        assert!(!p.dark_checked(old, DarkTilesCheck::Ok, now));
        assert!(due(&p, now).is_none(), "the third check still runs");
    }

    #[test]
    fn key_checks_run_only_while_a_dark_map_is_drawn() {
        let cache = tempfile::tempdir().unwrap();
        let now = Instant::now();
        let p = online_policy(&cache);
        p.set_dark_key(Some(Secret::from("TE1STKEY")));
        // No map drawn in this pass (Latest News, no dialog map): no check.
        assert!(p.dark_check_due(now).is_none());
        // A light map does not ask for one either.
        let _ = p.basemap(osm_provider(), false);
        assert!(p.dark_check_due(now).is_none());
        // A drawn dark map asks once per pass.
        let _ = p.basemap(osm_provider(), true);
        let (id, _) = p.dark_check_due(now).expect("a dark map is drawn");
        p.dark_checked(id, DarkTilesCheck::Failed, now);
        let _ = p.basemap(osm_provider(), true);
        assert!(p.dark_check_due(now + FIVE_MIN - JUST).is_none());
        // The retry is due, but no dark map was drawn since the last pass.
        assert!(p.dark_check_due(now + FIVE_MIN).is_none());
        let _ = p.basemap(osm_provider(), true);
        assert!(p.dark_check_due(now + FIVE_MIN).is_some());
    }

    #[test]
    fn key_checks_wait_for_a_dark_map_and_repeat() {
        let cache = tempfile::tempdir().unwrap();
        let now = Instant::now();
        let p = online_policy(&cache);
        p.set_dark_key(Some(Secret::from("TE1STKEY")));
        // No dark map shown: light UI, the box off, or maps that may not download.
        let _ = p.basemap(osm_provider(), false);
        assert!(p.dark_check_due(now).is_none());
        p.set_dark_map(false);
        assert!(due(&p, now).is_none());
        p.set_dark_map(true);
        p.set_http_cache(None);
        assert!(due(&p, now).is_none());
        p.set_http_cache(Some(cache.path().to_path_buf()));
        // A failure (network) does not switch: still unchecked, retried after 5 minutes.
        answer_check(&p, now, DarkTilesCheck::Failed);
        assert_eq!(p.basemap(osm_provider(), true), unverified("TE1STKEY"));
        assert!(due(&p, now + FIVE_MIN - JUST).is_none());
        let t = now + FIVE_MIN;
        answer_check(&p, t, DarkTilesCheck::Ok);
        assert_eq!(p.basemap(osm_provider(), true), dark_of("TE1STKEY"));
        // Ok is checked again after 30 minutes; a failed re-check keeps Transport Dark.
        assert!(due(&p, t + HALF_HOUR - JUST).is_none());
        let t = t + HALF_HOUR;
        answer_check(&p, t, DarkTilesCheck::Failed);
        assert_eq!(p.basemap(osm_provider(), true), dark_of("TE1STKEY"));
        assert!(due(&p, t + FIVE_MIN - JUST).is_none());
        answer_check(&p, t + FIVE_MIN, DarkTilesCheck::Ok);
        // While a check runs, the maps keep drawing Transport Dark.
        let _ = due(&p, t + FIVE_MIN + HALF_HOUR).expect("the next re-check");
        assert_eq!(p.basemap(osm_provider(), true), dark_of("TE1STKEY"));
    }

    /// A localhost server that answers one request with `response` and hands back the request
    /// line; its URL template.
    fn serve_once(response: &'static [u8]) -> (String, std::thread::JoinHandle<String>) {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let handle = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut buf = [0u8; 4096];
            let n = stream.read(&mut buf).unwrap_or(0);
            let _ = stream.write_all(response);
            String::from_utf8_lossy(&buf[..n])
                .lines()
                .next()
                .unwrap_or_default()
                .to_owned()
        });
        let url = format!(
            "http://127.0.0.1:{port}/transport-dark/{{z}}/{{x}}/{{y}}.png?apikey={{apikey}}"
        );
        (url, handle)
    }

    fn local_dark(url: String) -> TileProvider {
        TileProvider {
            url,
            ..transport_dark(&Secret::from("TE1STKEY"))
        }
    }

    /// A localhost server that answers every request with `response`, until the test process
    /// ends; its URL template (as [`serve_once`]) and the request lines so far.
    fn serve_always(response: &'static [u8]) -> (String, Arc<std::sync::Mutex<Vec<String>>>) {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let requests = Arc::new(std::sync::Mutex::new(Vec::new()));
        let seen = requests.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
                let mut buf = [0u8; 4096];
                let n = stream.read(&mut buf).unwrap_or(0);
                let line = String::from_utf8_lossy(&buf[..n])
                    .lines()
                    .next()
                    .unwrap_or_default()
                    .to_owned();
                seen.lock().unwrap().push(line);
                let _ = stream.write_all(response);
            }
        });
        let url = format!(
            "http://127.0.0.1:{port}/transport-dark/{{z}}/{{x}}/{{y}}.png?apikey={{apikey}}"
        );
        (url, requests)
    }

    /// The data of `id` once `source` stops loading it (or after 5 s).
    fn poll(source: &mut dyn TiledSource, id: TileId) -> TileData {
        let until = Instant::now() + Duration::from_secs(5);
        loop {
            let d = source.data(id);
            if !matches!(d, TileData::Loading) || Instant::now() > until {
                return d;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// Every file below `dir` with its contents.
    fn files_under(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
        let mut out = Vec::new();
        let mut todo = vec![dir.to_path_buf()];
        while let Some(d) = todo.pop() {
            for entry in std::fs::read_dir(&d).into_iter().flatten().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    todo.push(path);
                } else {
                    let bytes = std::fs::read(&path).unwrap_or_default();
                    out.push((path, bytes));
                }
            }
        }
        out
    }

    fn holds(haystack: &[u8], needle: &[u8]) -> bool {
        haystack.windows(needle.len()).any(|w| w == needle)
    }

    /// A policy whose maps may download into `cache`, with the key "TE1STKEY" checked Ok.
    fn checked_ok(cache: &tempfile::TempDir) -> TilePolicy {
        let p = online_policy(cache);
        p.set_dark_key(Some(Secret::from("TE1STKEY")));
        answer_check(&p, Instant::now(), DarkTilesCheck::Ok);
        p
    }

    const TILE: TileId = TileId {
        x: 1,
        y: 2,
        zoom: 3,
    };

    /// Review Critical 1 (Ruling A): a cacheable Transport Dark tile is kept in its own disk
    /// cache, `transport-dark/{z}/{x}/{y}.png`; no path and no file below the tile cache
    /// directory carries the key, though the request did.
    #[test]
    fn transport_dark_tiles_are_cached_without_the_key() {
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
        let png = png_bytes();
        let (url, requests) = serve_always(http_answer(
            &format!(
                "HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nCache-Control: public, max-age=86400\r\nContent-Length: {}",
                png.len()
            ),
            &png,
        ));
        let cache = tempfile::tempdir().unwrap();
        let p = checked_ok(&cache);
        let ctx = eframe::egui::Context::default();
        let td = Basemap::plain(local_dark(url));
        let mut source = MapTiles::like_main_map(None, &p).source(&td, &ctx).unwrap();
        let served = ready_bytes(&poll(&mut *source, TILE)).expect("a ready tile");
        assert!(image::load_from_memory(&served).is_ok());
        assert_eq!(
            requests.lock().unwrap().as_slice(),
            ["GET /transport-dark/3/1/2.png?apikey=TE1STKEY HTTP/1.1"]
        );
        drop(source);
        let files = files_under(cache.path());
        for (path, bytes) in &files {
            assert!(!path.to_string_lossy().contains("TE1STKEY"), "{path:?}");
            assert!(!holds(bytes, b"TE1STKEY"), "{path:?} holds the key");
        }
        let tile = cache
            .path()
            .join("transport-dark")
            .join("3")
            .join("1")
            .join("2.png");
        assert!(
            files
                .iter()
                .any(|(path, bytes)| path == &tile && image::load_from_memory(bytes).is_ok()),
            "{files:?}"
        );
    }

    /// `png` with a `tEXt` chunk `keyword`=`text` before its `IEND`.
    fn with_text_chunk(png: &[u8], keyword: &str, text: &str) -> Vec<u8> {
        fn crc32(bytes: &[u8]) -> u32 {
            let mut crc = !0u32;
            for &b in bytes {
                crc ^= u32::from(b);
                for _ in 0..8 {
                    crc = if crc & 1 == 1 {
                        (crc >> 1) ^ 0xEDB8_8320
                    } else {
                        crc >> 1
                    };
                }
            }
            !crc
        }
        let mut data = keyword.as_bytes().to_vec();
        data.push(0);
        data.extend_from_slice(text.as_bytes());
        let mut typed = b"tEXt".to_vec();
        typed.extend_from_slice(&data);
        let mut chunk = u32::try_from(data.len()).unwrap().to_be_bytes().to_vec();
        chunk.extend_from_slice(&typed);
        chunk.extend_from_slice(&crc32(&typed).to_be_bytes());
        let iend = png.len() - 12;
        let mut out = png[..iend].to_vec();
        out.extend_from_slice(&chunk);
        out.extend_from_slice(&png[iend..]);
        out
    }

    /// Final re-review Critical 1: a valid PNG whose metadata echoes the key is cached and
    /// served re-encoded, without the metadata.
    #[test]
    fn transport_dark_tile_metadata_is_not_cached() {
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
        let png = with_text_chunk(&png_bytes(), "Comment", "apikey=TE1STKEY");
        assert!(image::load_from_memory(&png).is_ok());
        let body: &'static [u8] = Box::leak(png.into_boxed_slice());
        let (url, _requests) = serve_always(http_answer(
            &format!(
                "HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nContent-Length: {}",
                body.len()
            ),
            body,
        ));
        let cache = tempfile::tempdir().unwrap();
        let p = checked_ok(&cache);
        let ctx = eframe::egui::Context::default();
        let td = Basemap::plain(local_dark(url));
        let mut source = MapTiles::like_main_map(None, &p).source(&td, &ctx).unwrap();
        let served = ready_bytes(&poll(&mut *source, TILE)).expect("a ready tile");
        assert!(!holds(&served, b"TE1STKEY"));
        assert!(image::load_from_memory(&served).is_ok());
        drop(source);
        let files = files_under(cache.path());
        assert!(!files.is_empty());
        for (path, bytes) in &files {
            assert!(!holds(bytes, b"TE1STKEY"), "{path:?} holds the key");
        }
    }

    /// Final re-review: a tile is decoded with limits, so a small body that claims a huge
    /// image is no tile, for the key check and for darkening.
    #[test]
    fn a_tile_too_large_to_decode_is_no_tile_image() {
        let huge = png_of(TILE_MAX_EDGE + 1, 1, [0, 0, 0]);
        assert!(image::load_from_memory(&huge).is_ok());
        assert_eq!(
            classify_dark_answer(200, Some(&huge)),
            DarkTilesCheck::Refused
        );
        assert_eq!(darken_image(&huge), None);
        let ok = png_of(TILE_MAX_EDGE, TILE_MAX_EDGE, [0, 0, 0]);
        assert_eq!(classify_dark_answer(200, Some(&ok)), DarkTilesCheck::Ok);
        assert!(darken_image(&ok).is_some());
    }

    /// Review Critical 1: a Transport Dark tile request follows no redirect, so the key never
    /// goes to another host; the tile stays missing.
    #[test]
    fn transport_dark_tiles_follow_no_redirect() {
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
        let other = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        other.set_nonblocking(true).unwrap();
        let port = other.local_addr().unwrap().port();
        let response = format!(
            "HTTP/1.1 302 Found\r\nLocation: http://localhost:{port}/0.png?apikey=TE1STKEY\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
        );
        let (url, requests) = serve_always(Box::leak(response.into_bytes().into_boxed_slice()));
        let cache = tempfile::tempdir().unwrap();
        let p = checked_ok(&cache);
        let ctx = eframe::egui::Context::default();
        let td = Basemap::plain(local_dark(url));
        let mut source = MapTiles::like_main_map(None, &p).source(&td, &ctx).unwrap();
        assert!(matches!(poll(&mut *source, TILE), TileData::Missing));
        assert_eq!(requests.lock().unwrap().len(), 1);
        assert_eq!(
            other.accept().map(|_| ()).map_err(|e| e.kind()),
            Err(std::io::ErrorKind::WouldBlock),
            "the redirect was followed"
        );
    }

    /// Review Important 2 (Ruling A): a tile Thunderforest refuses after an Ok key check (the
    /// requests go to the test seam, [`TilePolicy::set_dark_request_url`]) refuses the key: every
    /// map draws darkened tiles, the old source asks for no more tiles, and the key is not
    /// checked again.
    #[test]
    fn a_refused_tile_after_an_ok_check_refuses_the_key() {
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
        let (url, requests) = serve_always(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\n\r\n");
        let cache = tempfile::tempdir().unwrap();
        let p = checked_ok(&cache);
        p.set_dark_request_url(Some(url));
        let td = p.basemap(osm_provider(), true);
        assert_eq!(td, dark_of("TE1STKEY"));
        let ctx = eframe::egui::Context::default();
        let mut source = MapTiles::like_main_map(None, &p).source(&td, &ctx).unwrap();
        assert!(matches!(poll(&mut *source, TILE), TileData::Missing));
        assert_eq!(
            requests.lock().unwrap().as_slice(),
            ["GET /transport-dark/3/1/2.png?apikey= HTTP/1.1"]
        );
        assert_eq!(
            p.basemap(osm_provider(), true),
            Basemap::darkened(osm_provider())
        );
        let next = TileId { x: 2, ..TILE };
        assert!(!matches!(poll(&mut *source, next), TileData::Ready(_)));
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(
            requests.lock().unwrap().len(),
            1,
            "no request after the refusal"
        );
        assert!(due(&p, Instant::now() + 2 * HALF_HOUR).is_none());
    }

    /// Final re-review Important 2: a refusal that comes in after its map's source is gone
    /// (the map hidden or its basemap switched) still refuses the key.
    #[test]
    fn a_refusal_after_the_source_is_gone_still_refuses_the_key() {
        use std::io::{Read, Write};
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let (asked_tx, asked) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut buf = [0u8; 4096];
            let _ = stream.read(&mut buf);
            asked_tx.send(()).unwrap();
            std::thread::sleep(Duration::from_millis(300));
            let _ = stream.write_all(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\n\r\n");
        });
        let cache = tempfile::tempdir().unwrap();
        let p = checked_ok(&cache);
        p.set_dark_request_url(Some(format!(
            "http://127.0.0.1:{port}/transport-dark/{{z}}/{{x}}/{{y}}.png?apikey={{apikey}}"
        )));
        let td = p.basemap(osm_provider(), true);
        assert_eq!(td, dark_of("TE1STKEY"));
        let ctx = eframe::egui::Context::default();
        let mut source = MapTiles::like_main_map(None, &p).source(&td, &ctx).unwrap();
        assert!(matches!(source.data(TILE), TileData::Loading));
        asked.recv_timeout(Duration::from_secs(5)).unwrap();
        drop(source);
        let until = Instant::now() + Duration::from_secs(5);
        while p.basemap(osm_provider(), true) != Basemap::darkened(osm_provider())
            && Instant::now() < until
        {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(
            p.basemap(osm_provider(), true),
            Basemap::darkened(osm_provider())
        );
    }

    /// Review Important 4 (Ruling A): a fresh start whose key check failed (offline) draws the
    /// Transport Dark tiles already in its disk cache at once, with no request; a tile not
    /// cached comes from the chosen provider, darkened, and Transport Dark gets no request.
    #[test]
    fn cached_transport_dark_tiles_show_while_the_check_failed() {
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
        let png = png_bytes();
        let cache = tempfile::tempdir().unwrap();
        let file = cache.path().join("transport-dark").join("3").join("1");
        std::fs::create_dir_all(&file).unwrap();
        std::fs::write(file.join("2.png"), &png).unwrap();
        let (dark_url, dark_requests) =
            serve_always(b"HTTP/1.1 500 Internal Server Error\r\nContent-Length: 0\r\n\r\n");
        let (chosen_url, chosen_requests) =
            serve_always(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n");
        let chosen = TileProvider {
            name: "Localhost",
            url: chosen_url,
            ..osm_provider()
        };
        let p = online_policy(&cache);
        p.set_dark_key(Some(Secret::from("TE1STKEY")));
        p.set_dark_request_url(Some(dark_url));
        answer_check(&p, Instant::now(), DarkTilesCheck::Failed);
        let b = p.basemap(chosen.clone(), true);
        let ctx = eframe::egui::Context::default();
        let mut source = MapTiles::like_main_map(None, &p).source(&b, &ctx).unwrap();
        assert_eq!(ready_bytes(&source.data(TILE)), Some(png));
        let uncached = TileId {
            x: 0,
            y: 0,
            zoom: 0,
        };
        assert!(!matches!(poll(&mut *source, uncached), TileData::Ready(_)));
        std::thread::sleep(Duration::from_millis(200));
        assert!(dark_requests.lock().unwrap().is_empty());
        let chosen_lines = chosen_requests.lock().unwrap().clone();
        assert!(
            chosen_lines
                .iter()
                .all(|l| l.starts_with("GET /transport-dark/0/0/0.png")),
            "{chosen_lines:?}"
        );
    }

    /// Ruling A: a complete Transport Dark body that is no image is not cached (it refuses the
    /// key, as the key check would).
    #[test]
    fn a_transport_dark_body_that_is_no_image_is_not_cached() {
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
        let body = b"not a tile image";
        let (url, _requests) = serve_always(http_answer(
            &format!(
                "HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nCache-Control: public, max-age=86400\r\nContent-Length: {}",
                body.len()
            ),
            body,
        ));
        let cache = tempfile::tempdir().unwrap();
        let p = checked_ok(&cache);
        let ctx = eframe::egui::Context::default();
        let td = Basemap::plain(local_dark(url));
        let mut source = MapTiles::like_main_map(None, &p).source(&td, &ctx).unwrap();
        assert!(!matches!(poll(&mut *source, TILE), TileData::Ready(_)));
        drop(source);
        let files = files_under(cache.path());
        assert!(
            files.iter().all(|(_, bytes)| !holds(bytes, body)),
            "{:?}",
            files.iter().map(|(p, _)| p).collect::<Vec<_>>()
        );
        assert_eq!(
            p.basemap(osm_provider(), true),
            Basemap::darkened(osm_provider())
        );
    }

    /// Review (Ruling B): the verdict comes from the body. A zero-byte `200 image/png` is
    /// Refused, a real PNG Ok, a body cut short by the server Failed.
    #[test]
    fn key_check_asks_tile_zero_and_classifies_the_answer() {
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
        let png = png_bytes();
        let answers: [(&[u8], DarkTilesCheck); 7] = [
            (
                http_answer(
                    &format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nContent-Length: {}",
                        png.len()
                    ),
                    &png,
                ),
                DarkTilesCheck::Ok,
            ),
            (
                http_answer(
                    "HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nContent-Length: 0",
                    b"",
                ),
                DarkTilesCheck::Refused,
            ),
            (
                http_answer(
                    "HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nContent-Length: 2",
                    b"{}",
                ),
                DarkTilesCheck::Refused,
            ),
            (
                http_answer(
                    "HTTP/1.1 401 Unauthorized\r\nContent-Type: application/json\r\nContent-Length: 2",
                    b"{}",
                ),
                DarkTilesCheck::Refused,
            ),
            (
                http_answer(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 2",
                    b"{}",
                ),
                DarkTilesCheck::Refused,
            ),
            // The server promises more than it sends, then closes: a read failure.
            (
                http_answer(
                    &format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nContent-Length: {}",
                        png.len() + 100
                    ),
                    &png,
                ),
                DarkTilesCheck::Failed,
            ),
            (
                http_answer(
                    "HTTP/1.1 500 Internal Server Error\r\nContent-Length: 0",
                    b"",
                ),
                DarkTilesCheck::Failed,
            ),
        ];
        for (i, (response, want)) in answers.into_iter().enumerate() {
            let (url, server) = serve_once(response);
            let got = run_dark_check(&local_dark(url));
            let request = server.join().unwrap();
            assert_eq!(
                request,
                "GET /transport-dark/0/0/0.png?apikey=TE1STKEY HTTP/1.1"
            );
            assert_eq!(got, want, "answer {i}");
        }
    }

    /// Review: a redirect must not carry the key (in the URL or a `Referer`) to another host,
    /// nor give the verdict of another server.
    #[test]
    fn key_check_follows_no_redirect() {
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
        let other = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        other.set_nonblocking(true).unwrap();
        let port = other.local_addr().unwrap().port();
        for status in [
            "301 Moved Permanently",
            "302 Found",
            "307 Temporary Redirect",
        ] {
            let response = format!(
                "HTTP/1.1 {status}\r\nLocation: http://localhost:{port}/0.png?apikey=TE1STKEY\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            );
            let (url, server) = serve_once(Box::leak(response.into_bytes().into_boxed_slice()));
            let got = run_dark_check(&local_dark(url));
            server.join().unwrap();
            assert_eq!(got, DarkTilesCheck::Failed, "{status}");
            assert_eq!(
                other.accept().map(|_| ()).map_err(|e| e.kind()),
                Err(std::io::ErrorKind::WouldBlock),
                "{status}: the redirect was followed"
            );
        }
    }

    #[test]
    fn key_never_appears_in_debug_probes_or_errors() {
        let key = Secret::from("TE1STKEY");
        let dark = transport_dark(&key);
        assert!(!format!("{dark:?}").contains("TE1STKEY"));
        assert!(!format!("{:?}", Basemap::plain(dark.clone())).contains("TE1STKEY"));
        let ctx = eframe::egui::Context::default();
        crate::ui::forms::trace::enable(&ctx);
        record_basemap_probe(&ctx, "gm_Main", &Basemap::plain(dark.clone()), false);
        let probes = take_map_probes(&ctx);
        assert_eq!(probes.len(), 1);
        assert!(probes
            .iter()
            .all(|p| !format!("{p:?}").contains("TE1STKEY")));
        // A failed check (nothing listens) gives only its verdict: no text with the URL or key.
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
        let port = std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let url = format!("http://127.0.0.1:{port}/{{z}}/{{x}}/{{y}}.png?apikey={{apikey}}");
        let got = run_dark_check(&local_dark(url));
        assert_eq!(got, DarkTilesCheck::Failed);
        let event = crate::services::ServiceEvent::DarkTilesChecked {
            key_id: 1,
            result: got,
        };
        assert!(!format!("{event:?}").contains("TE1STKEY"));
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
