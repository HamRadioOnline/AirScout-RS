//! App state machine (play/pause, ticks, service events) and the eframe app.
//!
//! [`AppState`] is GUI-free and talks to the background services through [`Services`], so tests
//! inject a recorder. `ui::*` only draws and calls `AppState` methods.

mod cat;
mod dialogs;
mod history;
mod integrations;
mod maintenance;
mod services_api;
mod services_trait;
pub mod shell;
mod station_fields;
mod tracking;
mod wintest;

pub use history::{HistoryState, JobOwner};
pub use maintenance::{MaintState, MAINT_ID_BASE};
pub use services_api::{FailedServices, RealServices};
pub use services_trait::Services;
pub use shell::{AirScoutApp, RootApp};
pub(crate) use station_fields::station_locator_valid;

use crate::background::{BackgroundService, Led, LedState, LEDS};
use crate::horizon_service::{HorizonHandle, HorizonRequest, HorizonService};
use crate::pipeline::{tick, TickInput, TickResult};
use crate::services::{
    open_data, AirportMark, FeedService, MyStation, PathRequest, PathService, PathTarget, Paths,
    ServiceEvent, WatchMark,
};
use crate::sound::{AlarmBeeps, Beeper, NullBeeper};
use crate::speclab::{SpecLabService, SpectrumState};
use crate::ui::dialogs::download_area::DownloadAreaDlg;
use crate::ui::dialogs::horizon::{HorizonDlg, HorizonState};
use crate::ui::dialogs::obstructions::ObstructionsDlg;
use crate::ui::dialogs::set_time::SetTimeDlg;
use crate::ui::dialogs::watchlist::WatchlistDlg;
use crate::ui::dialogs::wizard::WizardState;
use crate::ui::options::stations::{station_key, StationAction, Who};
use crate::ui::options::OptionsDlg;
use as_aircraft::enums::{LifeMode, PathMode};
use as_aircraft::{PlaneInfo, PlaneInfoCache};
use as_elevation::{ElevationModel, LocalObstruction};
use as_feeds::worker::FeedEvent;
use as_geo::latlon::{GPoint, GRect};
use as_geo::maidenhead::{self, PositionInRectangle};
use as_propagation::PropagationPath;
use as_settings::{Settings, Theme, WatchlistItem};
use as_signals::SignalDb;
use as_stations::{Location, Qrv};
use chrono::{DateTime, Utc};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunMode {
    Paused,
    Playing,
}

/// The phase of one active plane feed, shown in the status line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FeedPhase {
    Starting,
    Running,
    Stopped,
    Error,
}

/// The status of one active plane feed slot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FeedState {
    pub phase: FeedPhase,
    /// The number of planes of the last report, once one arrived.
    pub planes: Option<usize>,
}

impl FeedState {
    /// The status-line text of this feed, credential-free.
    fn line(&self, name: &str) -> String {
        match self.phase {
            FeedPhase::Running => match self.planes {
                Some(n) => format!("{name}: {n} planes"),
                None => format!("{name}: running"),
            },
            FeedPhase::Starting => format!("{name}: starting"),
            FeedPhase::Stopped => format!("{name}: stopped"),
            FeedPhase::Error => format!("{name}: error"),
        }
    }
}

/// Tab of the right control panel (`tc_Control`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ControlTab {
    #[default]
    Single,
    Multi,
    Opt,
}

/// Collapsible groups of the MapDlg control column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ControlBox {
    Info,
    Zoom,
    Filter,
    Alarm,
}

/// Tab of the map area (`tc_Map`): the map itself or the news page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MapTab {
    #[default]
    Map,
    News,
}

/// The status text when Thunderforest refuses the key in effect for the dark map.
const DARK_KEY_REFUSED: &str = "Thunderforest refused the key: the dark maps use darkened tiles";

/// Tab of the bottom panel below the map (`tc_Main`), in Designer order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BottomTab {
    #[default]
    Profile,
    Spectrum,
    Analysis,
    Planes,
}

/// A locator (`JO50AA`) or `lat,lon` in degrees. `None` if neither is valid.
pub fn parse_position(text: &str) -> Option<GPoint> {
    let t = text.trim();
    if let Some((a, b)) = t.split_once(',') {
        let lat: f64 = a.trim().parse().ok()?;
        let lon: f64 = b.trim().parse().ok()?;
        return maidenhead::check_lat_lon(lat, lon).then(|| GPoint::new(lat, lon));
    }
    if !maidenhead::check(t) {
        return None;
    }
    let (lat, lon) = maidenhead::lat_lon_from_loc(t, PositionInRectangle::MiddleMiddle).ok()?;
    Some(GPoint::new(lat, lon))
}

/// Load the settings. A file that cannot be read keeps the defaults and returns the error text;
/// the app then never saves, so the broken file survives for the user to fix.
pub fn load_settings(path: &Path) -> (Settings, Option<String>) {
    match Settings::load_or_default(path) {
        Ok(s) => (s, None),
        Err(e) => (Settings::default(), Some(e.to_string())),
    }
}

/// Data directory: the OS data dir of `eu.airscout.AirScout-RS` (on macOS
/// `~/Library/Application Support/eu.airscout.AirScout-RS`), or `./data` if the OS has none.
pub fn data_dir() -> PathBuf {
    directories::ProjectDirs::from("eu", "airscout", "AirScout-RS")
        .map(|d| d.data_dir().to_path_buf())
        .unwrap_or_else(|| {
            // absolute once, so the delete guards (which refuse relative dirs) accept it
            let rel = PathBuf::from("data");
            std::path::absolute(&rel).unwrap_or(rel)
        })
}

/// The watchlist item for the DX station of the settings: locator of 3 precision steps, flagged
/// out of range if the My-DX distance exceeds `Path_MaxLength`. `None` if the DX position has no
/// locator.
pub fn dx_watch_item(s: &Settings) -> Option<WatchlistItem> {
    let loc = maidenhead::loc_from_lat_lon(s.dx_lat, s.dx_lon, false, 3, false)
        .ok()
        .flatten()?;
    let d = as_geo::latlon::distance(s.my_lat, s.my_lon, s.dx_lat, s.dx_lon);
    Some(WatchlistItem {
        call: s.dx_call.clone(),
        loc,
        out_of_range: d > s.path_max_length_km,
        ..WatchlistItem::default()
    })
}

/// The map-layer loads of [`AppState::sync_map_layers`].
#[derive(Default)]
struct MapLayerRequests {
    last_id: u64,
    airports_id: Option<u64>,
    airports_requested: bool,
    watch_id: Option<u64>,
    /// The `(call, locator, checked)` items the marks were last requested for.
    watch_key: Option<Vec<crate::services::WatchItem>>,
}

impl MapLayerRequests {
    fn next_id(&mut self) -> u64 {
        self.last_id += 1;
        self.last_id
    }

    /// The marks were requested for exactly these items.
    fn watch_key_is(&self, list: &[WatchlistItem]) -> bool {
        self.watch_key.as_ref().is_some_and(|key| {
            key.len() == list.len()
                && key
                    .iter()
                    .zip(list)
                    .all(|((c, l, k), i)| *c == i.call && *l == i.loc && *k == i.checked)
        })
    }
}

pub struct AppState {
    pub settings: Settings,
    pub mode: RunMode,
    /// Computed paths, ordered by target index.
    pub paths: Vec<PathEntry>,
    /// Best plane potential per watchlist call of the last MULTI tick (C# writes it into the
    /// watchlist item tooltips, MULTI only).
    pub watch_potential: BTreeMap<String, i32>,
    /// The watchlist check marks changed while playing in MULTI; the next tick re-sends the
    /// paths (`WatchListUpdated`).
    watchlist_dirty: bool,
    /// Id of the request whose `PathsDone` arrived.
    paths_done_id: Option<u64>,
    /// Id of the newest path request; results of older ones are dropped.
    pub path_gen: u64,
    pub tick: TickResult,
    /// Spectrum Lab levels and status of the Spectrum tab.
    pub spectrum: SpectrumState,
    /// LIFE or HISTORY (`LifeMode`).
    pub life_mode: LifeMode,
    /// The HISTORY state; `Some` from ON until OFF.
    pub history: Option<HistoryState>,
    /// Database maintenance: dialogs, confirmation and the running job.
    pub maint: MaintState,
    /// Id of the newest analysis job; events of older ones are dropped.
    job_id: u64,
    /// Who started the running job `job_id`; [`JobOwner::App`] once it ended. Every place that
    /// sets `job_id` sets it too.
    pub job_owner: JobOwner,
    pub status: String,
    /// Elevation note of the current path request (missing squares, download error); shown after
    /// the status, cleared on Play.
    pub path_note: Option<String>,
    /// Id of the newest feed start; events of older feeds are dropped.
    pub feed_gen: u64,
    /// Hex of the plane selected in the map or the lists.
    pub selected: Option<String>,
    /// `TrackMode`, the values of the last tracking step and the TRK status (`app/tracking.rs`).
    pub track_mode: as_aircraft::enums::TrackMode,
    pub track: Option<crate::tracking::TrackValues>,
    pub track_status: crate::tracking::TrackStatus,
    track_rt: tracking::TrackRt,
    /// ROT field of the status bar (`SayRot`), as the Track worker reports it.
    pub rot_status: crate::tracking::RotStatus,
    /// CAT field of the status bar (`SayCAT`) and the rig the worker identified (`app/cat.rs`).
    pub cat_status: as_cat::RigStatus,
    pub cat_ident: Option<as_cat::RigIdent>,
    /// Generation of the running integrations; their events carry it (`app/integrations.rs`).
    pub integration_gen: u64,
    /// The nearest settings the Win-Test receiver got last.
    pub nearest_synced: Option<crate::wintest_nearest::NearestSettings>,
    /// When the web server's settings were checked last and what it got (`integrations.rs`).
    pub web_synced: Option<(Instant, Settings)>,
    pub settings_error: Option<String>,
    pub control_tab: ControlTab,
    pub map_tab: MapTab,
    pub news_prompt: Option<DateTime<Utc>>,
    last_news_check: Option<Instant>,
    news_request_url: Option<String>,
    pub bottom_tab: BottomTab,
    /// Transient widget state of the Analysis tab.
    pub analysis_ui: crate::ui::analysis::AnalysisUi,
    pub my_loc_text: String,
    pub dx_loc_text: String,
    /// Text of the feed LED in the status bar (one entry per active feed, ` | `-joined).
    pub feed_status: String,
    /// The state of each active feed slot, keyed by feed name; the status line renders it.
    feeds: BTreeMap<String, FeedState>,
    /// State and tooltip of each status LED, in status bar order.
    pub leds: Vec<(Led, LedState, String)>,
    /// Background jobs that finished a run since the last (re)start of the workers.
    pub background_idle: BTreeSet<Led>,
    /// Generation of the current background workers; their events carry it.
    pub background_gen: u64,
    /// Progress of the background path calculators (`tsl_Calculations`).
    pub calculations: String,
    /// My as last given to the services.
    my_synced: Option<(String, u64, u64)>,
    pub cache: Arc<PlaneInfoCache>,
    /// Zoom steps requested by the buttons; the map takes them.
    pub pending_zoom: i32,
    /// Current map zoom, updated by the map view.
    pub map_zoom: f64,
    /// Set until the shell has handled the requested map screenshot.
    pub map_save_pending: bool,
    /// The open `WatchlistDlg`, if any.
    pub watchlist_dlg: Option<WatchlistDlg>,
    /// The airports layer, loaded once when it is first shown (`bw_AirportMapper`).
    pub airports: Vec<AirportMark>,
    /// The resolved watchlist locations of the map (`gmo_Callsigns`).
    pub watch_marks: Vec<WatchMark>,
    /// Map-layer requests: the last id given out, the pending airport and watchlist ids, and
    /// what the watchlist marks were requested for. Answers to other ids are dropped.
    map_layers: MapLayerRequests,
    /// The open Options dialog, if any.
    pub options_dlg: Option<OptionsDlg>,
    options_station_request_id: u64,
    /// The open `LocalObstructionsDlg`, if any.
    pub obstructions_dlg: Option<ObstructionsDlg>,
    /// The open `HorizonDlg`, if any.
    pub horizon_dlg: Option<HorizonDlg>,
    /// The open "Download data for the area" dialog, if any.
    pub download_area_dlg: Option<DownloadAreaDlg>,
    /// The data directory; `None` exports nowhere (tests).
    pub data_dir: Option<PathBuf>,
    horizon_seq: u64,
    /// The one tile policy of every map: the app shell lets it download into the HTTP disk
    /// cache of the data directory; the default (tests) downloads nothing. The main and Spectrum
    /// maps and, through [`Self::map_tiles`], the dialog maps read it in each pass, with the
    /// committed provider ([`Self::sync_tile_policy`]). The first-run wizard's maps too
    /// (D-046).
    pub tile_policy: crate::tiles::TilePolicy,
    /// The `as-maps` tile store (`<data>/maptiles.gmdb`) the map layers read first; `None`
    /// loads every tile over HTTP.
    pub map_store: Option<Arc<as_maps::TileStore>>,
    /// Where `apply_options` saves the settings; `None` saves nowhere (tests).
    pub settings_path: Option<PathBuf>,
    /// The first-run wizard, while it is open. Nothing runs and nothing is saved meanwhile.
    pub wizard: Option<WizardState>,
    /// Set when the wizard opens: the shell sets the wizard's window title once.
    pub wizard_title_pending: bool,
    /// Set by a tick when the alarm wants the window in front; the shell takes it.
    pub alarm_focus: bool,
    /// The open `SetTimeDlg`, if any.
    pub set_time_dlg: Option<SetTimeDlg>,
    beeper: Box<dyn Beeper>,
    alarm_beeps: AlarmBeeps,
    services: Box<dyn Services>,
    last_tick: Option<Instant>,
    /// Service events that arrived while the wizard was open and are not its own, in arrival
    /// order; handed to [`Self::on_event`] once it closed ([`Self::flush_deferred`]).
    deferred: Vec<ServiceEvent>,
}

/// One computed path with the data the map and profile need.
#[derive(Debug, Clone)]
pub struct PathEntry {
    /// Index of the target in the path request.
    pub index: usize,
    pub call: String,
    pub path: PropagationPath,
    /// Ground elevation per info point of `path`.
    pub terrain: Vec<f64>,
    pub my_gain_dbi: f64,
    pub dx_gain_dbi: f64,
}

/// The seq the next [`ElevationRequests::ask`] stamps, process-wide, so the answers of two
/// dialogs, or of a closed and reopened one, never match each other's requests.
static NEXT_ELEVATION_SEQ: AtomicU64 = AtomicU64::new(1);

/// One point elevation lookup (`Services::request_point_elevation`): the models of `order` that
/// `enabled` switches on, in the local elevation store only. `Debug` shows the seq only, never
/// the position.
#[derive(Clone, PartialEq)]
pub struct ElevationQuery {
    pub seq: u64,
    pub lat: f64,
    pub lon: f64,
    pub enabled: as_settings::ElevationEnabled,
    pub order: Vec<ElevationModel>,
}

impl std::fmt::Debug for ElevationQuery {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ElevationQuery")
            .field("seq", &self.seq)
            .finish_non_exhaustive()
    }
}

/// The answer to the [`ElevationQuery`] with the same `seq`: the ground elevation [m], 0 when no
/// enabled model has data or the lookup could not start.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ElevationAnswer {
    pub seq: u64,
    pub m: f64,
}

/// The point elevation requests of one consumer (a dialog's map, the horizon tooltip): at most
/// one pending query, and only the answer to the latest one is accepted. Not `Clone`: two copies
/// would accept the same answer or dispatch the same query twice; an owner that must be cloned
/// starts its copy with `ElevationRequests::default()`.
#[derive(Debug, Default)]
pub struct ElevationRequests {
    pending: Option<ElevationQuery>,
    latest: Option<u64>,
}

impl ElevationRequests {
    /// Record a new pending query with a fresh seq and return the seq.
    pub fn ask(
        &mut self,
        lat: f64,
        lon: f64,
        enabled: as_settings::ElevationEnabled,
        order: &[ElevationModel],
    ) -> u64 {
        let seq = NEXT_ELEVATION_SEQ.fetch_add(1, Ordering::Relaxed);
        self.pending = Some(ElevationQuery {
            seq,
            lat,
            lon,
            enabled,
            order: order.to_vec(),
        });
        self.latest = Some(seq);
        seq
    }

    /// The pending query, once.
    pub fn take(&mut self) -> Option<ElevationQuery> {
        self.pending.take()
    }

    /// The elevation of `a` if it answers the latest [`Self::ask`], once.
    pub fn accept(&mut self, a: &ElevationAnswer) -> Option<f64> {
        if self.latest != Some(a.seq) {
            return None;
        }
        self.latest = None;
        Some(a.m)
    }

    /// Drop the pending query and the latest seq (release, close).
    pub fn clear(&mut self) {
        self.pending = None;
        self.latest = None;
    }
}

impl AppState {
    /// `ServiceEvent::PointElevation`: offer the answer to every [`ElevationRequests`] an open
    /// dialog owns; only the one whose latest seq matches takes it: the station map of Options
    /// (`tb_Elevation`) and the two lookups of the horizon dialog (`tb_Horizon_Elevation` and the
    /// map tooltip).
    pub fn on_point_elevation(&mut self, a: ElevationAnswer) {
        if let Some(dlg) = self.options_dlg.as_mut() {
            dlg.accept_elevation(&a);
        }
        if let Some(dlg) = self.horizon_dlg.as_mut() {
            if let Some(m) = dlg.station_elevation.accept(&a) {
                dlg.set_station_elevation(m);
            }
            if let Some(m) = dlg.pointer_elevation.accept(&a) {
                dlg.set_pointer_elevation(m);
            }
        }
    }
}

impl AppState {
    /// The path of SINGLE mode (the first entry), if computed.
    pub fn single_path(&self) -> Option<&PathEntry> {
        self.paths.first()
    }

    pub fn new(
        settings: Settings,
        settings_error: Option<String>,
        services: Box<dyn Services>,
        cache: Arc<PlaneInfoCache>,
    ) -> Self {
        let my_loc_text = crate::ui::options::stations::locator_for_settings(
            Who::My.position(&settings),
            &settings.gui,
        );
        let dx_loc_text = crate::ui::options::stations::locator_for_settings(
            Who::Dx.position(&settings),
            &settings.gui,
        );
        Self {
            settings,
            mode: RunMode::Paused,
            paths: Vec::new(),
            watch_potential: BTreeMap::new(),
            watchlist_dirty: false,
            paths_done_id: None,
            path_gen: 0,
            tick: TickResult::default(),
            spectrum: SpectrumState::default(),
            life_mode: LifeMode::Life,
            history: None,
            maint: MaintState::default(),
            job_id: 0,
            job_owner: JobOwner::App,
            status: String::new(),
            path_note: None,
            feed_gen: 0,
            selected: None,
            track_mode: Default::default(),
            track: None,
            track_status: Default::default(),
            track_rt: Default::default(),
            rot_status: Default::default(),
            cat_status: Default::default(),
            cat_ident: None,
            integration_gen: 0,
            nearest_synced: None,
            web_synced: None,
            settings_error,
            control_tab: ControlTab::default(),
            map_tab: MapTab::default(),
            news_prompt: None,
            last_news_check: None,
            news_request_url: None,
            bottom_tab: BottomTab::default(),
            analysis_ui: Default::default(),
            my_loc_text,
            dx_loc_text,
            feed_status: "off".into(),
            feeds: BTreeMap::new(),
            leds: LEDS
                .iter()
                .map(|l| {
                    (
                        *l,
                        LedState::Unknown,
                        crate::background::led_text(LedState::Unknown).into(),
                    )
                })
                .collect(),
            background_idle: BTreeSet::new(),
            background_gen: 0,
            calculations: String::new(),
            my_synced: None,
            cache,
            pending_zoom: 0,
            map_zoom: 0.0,
            map_save_pending: false,
            watchlist_dlg: None,
            airports: Vec::new(),
            watch_marks: Vec::new(),
            map_layers: MapLayerRequests::default(),
            options_dlg: None,
            options_station_request_id: 0,
            obstructions_dlg: None,
            horizon_dlg: None,
            download_area_dlg: None,
            data_dir: None,
            horizon_seq: 0,
            tile_policy: crate::tiles::TilePolicy::default(),
            map_store: None,
            settings_path: None,
            wizard: None,
            wizard_title_pending: false,
            alarm_focus: false,
            set_time_dlg: None,
            beeper: Box::new(NullBeeper),
            alarm_beeps: AlarmBeeps::default(),
            services,
            last_tick: None,
            deferred: Vec::new(),
        }
    }

    /// Mirror the stored (committed) provider, `gui.map_provider` with the Thunderforest key,
    /// `gui.map_dark` and the user's key for Transport Dark (it wins over the built-in one) into
    /// [`Self::tile_policy`]; an unsaved Options draft never reaches it. The shell calls it in
    /// each pass, and so do [`Self::map_tiles`] and [`Self::dialog_tile_provider`].
    pub fn sync_tile_policy(&self) {
        let gui = &self.settings.gui;
        self.tile_policy
            .set_committed(&gui.map_provider, &gui.thunderforest_api_key);
        self.tile_policy.set_dark_map(gui.map_dark);
        self.tile_policy
            .set_dark_key(Some(gui.thunderforest_api_key.clone()));
    }

    /// The tile provider of the maps: the committed one ([`Self::tile_policy`]; the test
    /// override if set).
    #[doc(hidden)]
    pub fn dialog_tile_provider(&self) -> crate::tiles::TileProvider {
        self.sync_tile_policy();
        self.tile_policy.provider()
    }

    /// The tiles of the main and Spectrum maps and of the dialog maps (Options, first-run
    /// wizard, station, horizon and traffic maps): the store first, then over HTTP exactly
    /// while [`Self::tile_policy`] may download, else cache-only, with its committed provider
    /// (owner 2026-11-30).
    pub fn map_tiles(&self) -> crate::tiles::MapTiles {
        self.sync_tile_policy();
        crate::tiles::MapTiles::like_main_map(self.map_store.clone(), &self.tile_policy)
    }

    /// Both locator fields and their station positions are valid.
    pub fn locators_valid(&self) -> bool {
        self.my_locator_valid()
            && station_locator_valid(
                &self.dx_loc_text,
                self.settings.dx_lat,
                self.settings.dx_lon,
            )
    }

    fn my_locator_valid(&self) -> bool {
        station_locator_valid(
            &self.my_loc_text,
            self.settings.my_lat,
            self.settings.my_lon,
        )
    }

    /// The My-DX great-circle distance [km] if it exceeds `Path_MaxLength` (the C# program
    /// refuses such a path), else `None`. Also `None` while a locator is invalid.
    pub fn path_too_long(&self) -> Option<f64> {
        if !self.locators_valid() {
            return None;
        }
        let s = &self.settings;
        let d = as_geo::latlon::distance(s.my_lat, s.my_lon, s.dx_lat, s.dx_lon);
        (d > s.path_max_length_km).then_some(d)
    }

    /// Status text with the elevation note of the current path request, if any.
    pub fn status_line(&self) -> String {
        match (&self.path_note, self.status.is_empty()) {
            (Some(n), false) => format!("{}; {n}", self.status),
            (Some(n), true) => n.clone(),
            (None, _) => self.status.clone(),
        }
    }

    /// Text of the alarm shown in the status bar while a tick has an alarm plane.
    pub fn alarm_text(&self) -> Option<String> {
        self.tick
            .alarm
            .as_ref()
            .map(|p| format!("ALARM: {} {:.0} km", p.call, p.int_qrb))
    }

    /// `(QTF, QRB)` rounded as in `UpdateStatus` (MapDlg.cs:3400): `(0, 0)` unless both locators
    /// are valid.
    pub fn qtf_qrb(&self) -> (i64, i64) {
        if !self.locators_valid() {
            return (0, 0);
        }
        let s = &self.settings;
        let qtf = as_geo::latlon::bearing(s.my_lat, s.my_lon, s.dx_lat, s.dx_lon);
        let qrb = as_geo::latlon::distance(s.my_lat, s.my_lon, s.dx_lat, s.dx_lon);
        (qtf.round_ties_even() as i64, qrb.round_ties_even() as i64)
    }

    /// All targets of the current path request have been answered.
    pub fn paths_done(&self) -> bool {
        self.paths_done_id == Some(self.path_gen)
    }

    /// MULTI if the Multi tab is selected, else SINGLE (the tab is fixed while playing).
    pub fn path_mode(&self) -> PathMode {
        if self.control_tab == ControlTab::Multi {
            PathMode::Multi
        } else {
            PathMode::Single
        }
    }

    /// Minimize or restore a control group when its title is clicked.
    pub fn toggle_box(&mut self, b: ControlBox) {
        let gui = &mut self.settings.gui;
        let open = match b {
            ControlBox::Info => &mut gui.show_info_box,
            ControlBox::Zoom => &mut gui.show_zoom_box,
            ControlBox::Filter => &mut gui.show_filter_box,
            ControlBox::Alarm => &mut gui.show_alarm_box,
        };
        *open = !*open;
    }

    /// Select a control tab; refused (returns false) while playing (`tc_Control_Selecting`,
    /// MapDlg.cs:9922).
    pub fn set_control_tab(&mut self, tab: ControlTab) -> bool {
        if self.is_playing() {
            return false;
        }
        self.control_tab = tab;
        true
    }

    /// Select the map tab (`tc_Map`); refused while playing.
    pub fn set_map_tab(&mut self, tab: MapTab) -> bool {
        if self.is_playing() {
            return false;
        }
        self.map_tab = tab;
        true
    }

    /// Ask the services for the Thunderforest key check that is due, if any
    /// ([`crate::tiles::TilePolicy::dark_check_due`]). The shell calls it after drawing the
    /// main window or the first-run wizard, so only a dark map drawn in that pass asks. A
    /// Transport Dark tile that refused the key in effect shows the refusal, as a refused check
    /// does ([`crate::tiles::TilePolicy::take_dark_refusal`]).
    pub fn poll_dark_tiles(&mut self, now: Instant) {
        if self.tile_policy.take_dark_refusal() {
            self.status = DARK_KEY_REFUSED.into();
        }
        if let Some((key_id, provider)) = self.tile_policy.dark_check_due(now) {
            self.services.check_dark_tiles(key_id, provider);
        }
    }

    /// Start a due check unless one is running or a news prompt is open.
    pub fn poll_news(&mut self, now: Instant) {
        let gui = &self.settings.gui;
        if self.news_request_url.is_some()
            || self.news_prompt.is_some()
            || !crate::news::news_due(
                self.last_news_check,
                now,
                gui.news_interval_s,
                gui.news_feed_enabled,
            )
        {
            return;
        }
        self.services.check_news(&gui.news_url);
        self.news_request_url = Some(gui.news_url.clone());
        self.last_news_check = Some(now);
    }

    /// Acknowledge the update and return the URL to open on Yes.
    pub fn answer_news(&mut self, yes: bool) -> Option<String> {
        self.settings.gui.news_last_update = self.news_prompt.take()?;
        if yes {
            self.set_map_tab(MapTab::News);
            Some(self.settings.gui.news_url.clone())
        } else {
            None
        }
    }

    /// Select the bottom-panel tab (`tc_Main`); refused while playing.
    pub fn set_bottom_tab(&mut self, tab: BottomTab) -> bool {
        if self.is_playing() {
            return false;
        }
        self.bottom_tab = tab;
        true
    }

    /// The lower panel (`sc_Map.Panel2`) is collapsed in MULTI and on the News page, where the
    /// path profile/spectrum/analysis/planes have nothing to show.
    pub fn lower_panel_collapsed(&self) -> bool {
        self.control_tab == ControlTab::Multi || self.map_tab == MapTab::News
    }

    /// MULTI targets (`UpdatePaths`): checked, in-range items with a valid call and locator. The
    /// position is the stored one of the station database (`LocationFindOrCreate` returns the
    /// stored entry), else the locator centre (what a newly created entry gets).
    fn multi_targets(&self) -> Vec<PathTarget> {
        self.settings
            .watchlist
            .0
            .iter()
            .filter(|i| i.checked && !i.out_of_range)
            .filter(|i| as_stations::callsign::check(&i.call) && maidenhead::check(&i.loc))
            .filter_map(|i| {
                let pos = self
                    .services
                    .station_position(&i.call, &i.loc)
                    .or_else(|| parse_position(&i.loc))?;
                Some(PathTarget {
                    call: i.call.clone(),
                    pos,
                })
            })
            .collect()
    }

    /// Send a path request for `targets` under a new id (older results are dropped).
    fn send_paths(&mut self, targets: Vec<PathTarget>) {
        self.paths.clear();
        self.path_gen += 1;
        self.services.request_path(PathRequest {
            id: self.path_gen,
            my: GPoint::new(self.settings.my_lat, self.settings.my_lon),
            my_call: self.settings.my_call.clone(),
            targets,
            settings: self.settings.clone(),
        });
    }

    /// `Play` (MapDlg.cs:3998): validate, request the path(s), start the feed.
    pub fn play(&mut self) -> Result<(), String> {
        if self.maint.running.is_some() {
            // the feed would write while a clear holds the database
            let e = "database maintenance is running";
            self.status = e.into();
            return Err(e.into());
        }
        let targets = self.path_targets()?;
        let mode = self.path_mode();
        self.feed_gen += 1;
        if let Err(e) = self
            .services
            .start_feed(self.feed_gen, &self.settings, self.cache.clone())
        {
            self.status = format!("feed: {e}");
            self.feed_status = "error".into();
            return Err(e);
        }
        self.reset_feed_status();
        self.start_speclab();
        self.last_tick = None;
        self.track_reset();
        self.send_targets(targets, mode);
        self.mode = RunMode::Playing;
        self.status = "calculating path".into();
        Ok(())
    }

    /// Start the Spectrum Lab poller if it is enabled; the plot starts empty.
    fn start_speclab(&mut self) {
        self.spectrum.clear();
        self.spectrum.record.store(false, Ordering::Relaxed);
        if self.settings.speclab.enabled {
            self.services
                .start_speclab(&self.settings, self.spectrum.record.clone());
        } else {
            self.services.stop_speclab();
        }
    }

    /// Replace the alarm beeper (the default is silent).
    pub fn set_beeper(&mut self, beeper: Box<dyn Beeper>) {
        self.beeper = beeper;
    }

    /// The time the UTC field shows (`CurrentTime`).
    pub fn current_time(&self, now: DateTime<Utc>) -> DateTime<Utc> {
        if self.settings.time.online {
            now
        } else {
            self.settings.time.offline
        }
    }

    /// Queue a screenshot for the eframe shell (`btn_Map_Save_Click`).
    pub fn request_map_save(&mut self) {
        self.map_save_pending = true;
    }

    /// Write a map screenshot to the same Tmp directory used by the other exports.
    pub fn save_map_image(
        &mut self,
        image: &eframe::egui::ColorImage,
        now: DateTime<Utc>,
    ) -> Result<PathBuf, String> {
        use crate::map_save::{encode_png, map_save_file_name};

        let result = (|| {
            if image.width() == 0 || image.height() == 0 {
                return Err("empty screenshot".into());
            }
            let dir = self.data_dir.as_deref().ok_or("no data directory")?;
            let tmp = dir.join("Tmp");
            std::fs::create_dir_all(&tmp).map_err(|err| err.to_string())?;
            let name = map_save_file_name(
                self.settings.band,
                &self.settings.my_call,
                &self.settings.dx_call,
                self.current_time(now),
            );
            let path = tmp.join(name);
            std::fs::write(&path, encode_png(image)).map_err(|err| err.to_string())?;
            Ok::<_, String>(path)
        })();
        result.map_err(|err| {
            let message = format!("Map save failed: {err}");
            self.status = message.clone();
            message
        })
    }

    /// `Pause` (MapDlg.cs:4063): stop the feed; the inputs are enabled again.
    pub fn pause(&mut self) {
        self.services.stop_feed();
        self.services.stop_speclab();
        self.spectrum.record.store(false, Ordering::Relaxed);
        self.alarm_beeps.clear();
        self.mode = RunMode::Paused;
        self.track_stop();
        self.feeds.clear();
        self.feed_status = "off".into();
    }

    /// One `starting` entry per distinct feed slot, after a successful `start_feed`.
    fn reset_feed_status(&mut self) {
        self.feeds = self
            .settings
            .distinct_feeds()
            .into_iter()
            .map(|n| {
                (
                    n.to_string(),
                    FeedState {
                        phase: FeedPhase::Starting,
                        planes: None,
                    },
                )
            })
            .collect();
        self.refresh_feed_status();
    }

    /// Render `feed_status` from the per-feed states.
    fn refresh_feed_status(&mut self) {
        if self.feeds.is_empty() {
            self.feed_status = "off".into();
        } else {
            self.feed_status = self
                .feeds
                .iter()
                .map(|(n, f)| f.line(n))
                .collect::<Vec<_>>()
                .join(" | ");
        }
    }

    pub fn is_playing(&self) -> bool {
        self.mode == RunMode::Playing
    }

    /// Exit: stop the workers and save the settings, except while the wizard is open (an abort
    /// writes no settings file).
    pub fn on_exit(&mut self) {
        self.restore_time_mode(); // HISTORY must not leave `online = false` in the file
        self.pause();
        self.stop_background();
        // waits for the CAT worker to restore the rig, at most `EXIT_WAIT`
        self.services
            .stop_integrations_and_wait(crate::cat_service::EXIT_WAIT);
        self.reset_integration_state();
        // Closing the window ends the wizard too: its catalogue stops (the C# `FormClosing`,
        // `FirstRunWizard.cs:1632-1644`).
        self.cancel_view_jobs();
        if self.wizard.is_some() {
            return;
        }
        if let Some(path) = self.settings_path.clone() {
            if let Err(e) = self.save_settings(&path) {
                eprintln!("cannot save settings: {e}");
            }
        }
    }

    /// Start the background updaters; the one place that does it (the wizard can defer it).
    pub fn start_background(&mut self) {
        self.sync_services();
        let generation = self.reset_background_state();
        self.services.start_background(&self.settings, generation);
    }

    /// Give the services the settings they do not get in a request: the near-field suppression
    /// and My.
    fn sync_services(&mut self) {
        self.services
            .set_near_field_suppression(self.settings.path_near_field_suppression_m);
        self.my_synced = None;
        self.sync_my();
    }

    /// Tell the services My when its call or coordinates change.
    pub fn sync_my(&mut self) {
        if self.wizard.is_some() {
            return; // the services have not started
        }
        let s = &self.settings;
        // Compare the stored bits so an unchanged invalid (NaN) position syncs only once.
        let now = (s.my_call.clone(), s.my_lat.to_bits(), s.my_lon.to_bits());
        if self.my_synced.as_ref() != Some(&now) {
            self.services.set_my(&now.0, s.my_lat, s.my_lon);
            self.my_synced = Some(now);
        }
    }

    /// New generation, LEDs back to unknown, no job idle. Returns the generation.
    fn reset_background_state(&mut self) -> u64 {
        self.background_gen += 1;
        self.background_idle.clear();
        self.calculations.clear();
        for l in &mut self.leds {
            l.1 = LedState::Unknown;
            l.2 = crate::background::led_text(LedState::Unknown).into();
        }
        self.background_gen
    }

    /// Load the airports once they are shown and resolve the watchlist locations when the
    /// watchlist changed (`UpdateAirports`/`UpdateWatchlistInMap`); off the UI thread, answered
    /// by [`ServiceEvent::Airports`] and [`ServiceEvent::WatchMarks`]. Cheap; called every frame.
    pub fn sync_map_layers(&mut self) {
        if self.wizard.is_some() {
            return; // the services have not started
        }
        let gui = &self.settings.gui;
        let r = &mut self.map_layers;
        if gui.map_show_airports && !r.airports_requested {
            r.airports_requested = true;
            let id = r.next_id();
            r.airports_id = Some(id);
            self.services.load_airports(id);
        }
        let list = &self.settings.watchlist.0;
        if gui.map_show_watchlist && !r.watch_key_is(list) {
            let key: Vec<crate::services::WatchItem> = list
                .iter()
                .map(|i| (i.call.clone(), i.loc.clone(), i.checked))
                .collect();
            let id = r.next_id();
            r.watch_id = Some(id);
            r.watch_key = Some(key.clone());
            self.services.resolve_watchlist(id, key);
        }
    }

    /// Resolve the watchlist locations again on the next [`Self::sync_map_layers`] (the station
    /// database may have changed).
    pub(crate) fn refresh_watch_marks(&mut self) {
        self.map_layers.watch_key = None;
    }

    /// Cancel the background updaters (exit).
    pub fn stop_background(&mut self) {
        self.services.stop_background();
    }

    /// A service event from the shell. While the wizard is open only its own answers (jobs,
    /// QRZ lookups and the key checks of its dark maps) are handled; every other event is kept, in arrival order, until the
    /// wizard closed. Without the wizard the kept events go first.
    pub fn deliver(&mut self, e: ServiceEvent) {
        if self.wizard.is_some() {
            match e {
                ServiceEvent::Job { .. }
                | ServiceEvent::QrzLookup { .. }
                | ServiceEvent::DarkTilesChecked { .. } => self.on_event(e),
                _ => self.deferred.push(e),
            }
            return;
        }
        self.flush_deferred();
        self.on_event(e);
    }

    /// Hand the events kept while the wizard was open to [`Self::on_event`], in arrival order;
    /// nothing while it is still open.
    pub fn flush_deferred(&mut self) {
        if self.wizard.is_some() {
            return;
        }
        for e in std::mem::take(&mut self.deferred) {
            self.on_event(e);
        }
    }

    /// Number of events kept for after the wizard. Test hook.
    #[doc(hidden)]
    pub fn deferred_len(&self) -> usize {
        self.deferred.len()
    }

    pub fn on_event(&mut self, e: ServiceEvent) {
        match e {
            ServiceEvent::Led { generation, .. }
            | ServiceEvent::BackgroundIdle { generation, .. }
            | ServiceEvent::Calculations { generation, .. }
                if generation != self.background_gen => {}
            ServiceEvent::Led {
                led, state, text, ..
            } => {
                if let Some(slot) = self.leds.iter_mut().find(|l| l.0 == led) {
                    slot.1 = state;
                    slot.2 = text;
                }
            }
            ServiceEvent::BackgroundIdle { led, .. } => {
                self.background_idle.insert(led);
            }
            ServiceEvent::Calculations { text, .. } => self.calculations = text,
            ServiceEvent::Status(s) => self.status = s,
            ServiceEvent::Error(s) => self.status = format!("error: {s}"),
            ServiceEvent::DarkTilesChecked { key_id, result } => {
                // The stored key may have changed since the last pass: an answer for the old
                // key is dropped, and so is its status.
                self.sync_tile_policy();
                let taken = self
                    .tile_policy
                    .dark_checked(key_id, result, Instant::now());
                // A refused key is not checked again in the session: this shows once per key.
                if taken && result == crate::tiles::DarkTilesCheck::Refused {
                    self.status = DARK_KEY_REFUSED.into();
                } else if taken
                    && result == crate::tiles::DarkTilesCheck::Ok
                    && self.status == DARK_KEY_REFUSED
                {
                    // A newer key was accepted: the refusal of the old one no longer holds.
                    self.status.clear();
                }
            }
            ServiceEvent::News(result) => {
                let Some(url) = self.news_request_url.take() else {
                    return;
                };
                if url != self.settings.gui.news_url || !self.settings.gui.news_feed_enabled {
                    return;
                }
                match result {
                    Ok(dt) if dt > self.settings.gui.news_last_update => {
                        self.news_prompt = Some(dt);
                    }
                    Ok(_) => {}
                    Err(e) => {
                        self.status = format!(
                            "[{}] Error while reading the website {url}: {e}",
                            Utc::now().format("%H:%M:%S"),
                        );
                    }
                }
            }
            ServiceEvent::PathNote { id, text } => {
                if id == self.path_gen {
                    self.path_note = Some(text);
                }
            }
            ServiceEvent::PathReady { id, .. }
            | ServiceEvent::PathFailed { id, .. }
            | ServiceEvent::PathsDone { id }
                if id != self.path_gen => {}
            ServiceEvent::PathReady {
                index,
                call,
                path,
                terrain,
                my_gain_dbi,
                dx_gain_dbi,
                ..
            } => {
                let entry = PathEntry {
                    index,
                    call,
                    path,
                    terrain,
                    my_gain_dbi,
                    dx_gain_dbi,
                };
                // keep the entries ordered by target index
                let at = self.paths.partition_point(|e| e.index < index);
                self.paths.insert(at, entry);
                self.status = "path ready".into();
            }
            ServiceEvent::PathFailed { error, .. } => self.status = error,
            ServiceEvent::PathsDone { id } => self.paths_done_id = Some(id),
            ServiceEvent::OptionsStationDetails {
                id,
                who,
                elevation_m,
                obstruction,
            } => {
                if let Some(dlg) = &mut self.options_dlg {
                    let key = crate::ui::options::stations::details_key(&dlg.draft, who);
                    let edit = dlg.stations.edit_mut(who);
                    if edit.details_id == Some(id) && edit.details_key == key {
                        edit.details_id = None;
                        edit.elevation_m = elevation_m;
                        edit.obstruction = obstruction;
                    }
                }
            }
            ServiceEvent::QrzLookup { id, who, position } => {
                // The wizard asks for My station only; Options is not open meanwhile.
                if let Some(w) = &mut self.wizard {
                    if who == Who::My {
                        w.finish_qrz(id, position);
                    }
                } else if let Some(dlg) = &mut self.options_dlg {
                    dlg.stations.finish_qrz(&mut dlg.draft, who, id, position);
                    dlg.refresh_qrvs(&mut |call, loc| self.services.qrv_get_all(call, loc));
                }
            }
            ServiceEvent::CallsignImport { id, result } => {
                // The station database may have changed, also for an answer the dialog no
                // longer waits for.
                if result.is_ok() {
                    self.refresh_watch_marks();
                }
                match &mut self.options_dlg {
                    // The awaited answer goes to the Options status strip.
                    Some(dlg) if dlg.import_pending() == Some(id) => dlg.set_import_result(&result),
                    Some(_) => {}
                    // Options was closed with OK or Cancel while the import ran: the C# shows
                    // its `MessageBox` anyway, so the text goes to the main status strip, on
                    // one line.
                    None => {
                        self.status =
                            crate::services::callsign_import_status(&result).replace('\n', " ");
                    }
                }
            }
            ServiceEvent::TrackHeights { id, my_m, dx_m } => self.on_track_heights(id, my_m, dx_m),
            ServiceEvent::PointElevation(a) => self.on_point_elevation(a),
            ServiceEvent::Job { id, event } => self.on_job_event(id, event),
            ServiceEvent::Airports { id, result } => {
                if self.map_layers.airports_id == Some(id) {
                    self.map_layers.airports_id = None;
                    match result {
                        Ok(list) => self.airports = list,
                        Err(e) => self.status = format!("error: {e}"),
                    }
                }
            }
            ServiceEvent::WatchMarks { id, marks } => {
                if self.map_layers.watch_id == Some(id) {
                    self.map_layers.watch_id = None;
                    self.watch_marks = marks;
                }
            }
            ServiceEvent::Stations(list) => {
                // The main window's dialog and the Options dialog's Manage child.
                let options = self
                    .options_dlg
                    .as_mut()
                    .filter(|dlg| dlg.watchlist_dlg_open());
                match (&mut self.watchlist_dlg, options) {
                    (Some(d), Some(o)) => {
                        o.set_watchlist_stations(list.clone());
                        d.set_all(list);
                    }
                    (Some(d), None) => d.set_all(list),
                    (None, Some(o)) => o.set_watchlist_stations(list),
                    (None, None) => {}
                }
            }
            ServiceEvent::HorizonPoint { id, az, point } => {
                if let Some(d) = &mut self.horizon_dlg {
                    d.on_point(id, az, point);
                }
            }
            ServiceEvent::HorizonDone { id, horizon } => {
                if let Some(d) = &mut self.horizon_dlg {
                    d.on_done(id, *horizon);
                }
            }
            ServiceEvent::HorizonFailed { id, error } => {
                if let Some(d) = &mut self.horizon_dlg {
                    d.on_failed(id, error);
                }
            }
            // a poller that was just stopped can still have an event in the queue
            ServiceEvent::Spectrum { .. } | ServiceEvent::SpectrumError(_)
                if !self.is_playing() => {}
            ServiceEvent::Spectrum { at, level } => self.spectrum.on_level(at, level),
            ServiceEvent::SpectrumError(e) => self.spectrum.on_error(e),
            ServiceEvent::Track { generation, event } => self.on_track_event(generation, event),
            ServiceEvent::WinTest { generation, cmd } => {
                if generation == self.integration_gen {
                    self.on_wintest(cmd);
                }
            }
            ServiceEvent::Cat { generation, event } => self.on_cat_event(generation, event),
            ServiceEvent::Feed { id, .. } if id != self.feed_gen => {}
            ServiceEvent::Feed { name, event, .. } => {
                if let Some(f) = self.feeds.get_mut(&name) {
                    match event {
                        FeedEvent::Started => f.phase = FeedPhase::Running,
                        FeedEvent::Planes(p) => {
                            f.phase = FeedPhase::Running;
                            f.planes = Some(p.len());
                        }
                        FeedEvent::RejectedRecords(count) => {
                            self.status = format!("feed {name}: skipped {count} invalid records");
                        }
                        FeedEvent::DroppedRecords(count) => {
                            self.status =
                                format!("feed {name}: dropped {count} pending observations");
                        }
                        FeedEvent::Error(s) => {
                            f.phase = FeedPhase::Error;
                            self.status = format!("feed {name}: {s}");
                        }
                        FeedEvent::Warning(s) => eprintln!("feed {name}: warning: {s}"),
                        FeedEvent::Stopped => f.phase = FeedPhase::Stopped,
                    }
                    self.refresh_feed_status();
                }
            }
        }
    }

    /// When the last due tick ran; `None` until the first [`Self::tick_due`] that returned true
    /// (and again after Play). Test hook.
    #[doc(hidden)]
    pub fn last_tick(&self) -> Option<Instant> {
        self.last_tick
    }

    /// True once per `map_update_s` while playing (`ti_Progress`); the first call after Play is
    /// due at once.
    pub fn tick_due(&mut self, at: Instant) -> bool {
        if !self.ticking() {
            return false;
        }
        let every = Duration::from_secs(self.settings.gui.map_update_s.max(1));
        let due = self.last_tick.is_none_or(|t| at.duration_since(t) >= every);
        if due {
            self.last_tick = Some(at);
        }
        due
    }

    /// `ti_Progress_Tick`, LIFE branch (MapDlg.cs:5353-5372): only while playing, and planes
    /// update only with the online time (`Time_Mode_Online`); offline LIFE shows no updates.
    pub fn on_tick(&mut self, now: DateTime<Utc>, cache: &PlaneInfoCache) {
        if self.life_mode == LifeMode::History {
            self.history_tick(true);
            return;
        }
        if !self.is_playing() || !self.settings.time.online {
            return;
        }
        self.resend_watch_paths();
        let planes = cache.get_all(now, self.settings.planes_position_ttl_min);
        self.run_tick(planes, now, true);
        self.track_unselected();
    }

    /// `UpdatePlanes` on `planes` read at a single analysis instant.
    /// `alarm` is false in HISTORY (no sound, no window to the front).
    fn run_tick(&mut self, planes: Vec<PlaneInfo>, at: DateTime<Utc>, alarm: bool) {
        let paths: Vec<PropagationPath> = self.paths.iter().map(|e| e.path.clone()).collect();
        self.tick = tick(TickInput {
            at,
            paths: &paths,
            planes,
            settings: &self.settings,
            mode: self.path_mode(),
        });
        self.spectrum
            .record
            .store(self.tick.nearest.is_some(), Ordering::Relaxed);
        if self.path_mode() == PathMode::Multi {
            self.watch_potential = self
                .paths
                .iter()
                .zip(&self.tick.per_path_potential)
                .map(|(e, p)| (e.call.clone(), *p))
                .collect();
        }
        if !alarm {
            return;
        }
        self.alarm_beeps.update(
            &self.tick.alarm_hexes,
            self.settings.gui.alarm_play_sound,
            self.beeper.as_mut(),
        );
        if self.tick.alarm.is_some() && self.settings.gui.alarm_bring_to_front {
            self.alarm_focus = true;
        }
    }

    /// Set the theme from the menu (View → Theme, D-067): in the stored settings and in an
    /// open Options draft, so OK there keeps it; saved at once like Options OK.
    pub fn set_theme(&mut self, t: Theme) {
        self.settings.gui.pick_theme(t);
        if let Some(dlg) = self.options_dlg.as_mut() {
            dlg.draft.gui.pick_theme(t);
        }
        if let Some(path) = self.settings_path.clone() {
            if let Err(e) = self.save_settings(&path) {
                self.status = format!("cannot save settings: {e}");
            }
        }
    }

    /// Save the settings, unless loading them failed (the broken file is kept).
    pub fn save_settings(&self, path: &Path) -> Result<(), String> {
        if self.settings_error.is_some() {
            return Ok(());
        }
        self.settings.save(path).map_err(|e| e.to_string())
    }
}
