//! The app shell with counting fake services, for the routes that open a dialog through its
//! normal opener, and a localhost tile server that counts its connections.
//!
//! The fakes only record: every job a route depends on is answered through
//! [`Shell::answer`], never assumed.

use airscout::analysis::AnalysisJob;
use airscout::app::{AirScoutApp, AppState, ElevationQuery, RootApp, Services};
use airscout::cleanup::CleanupOutcome;
use airscout::horizon_service::HorizonRequest;
use airscout::jobs::JobEvent;
use airscout::maintenance::{DbId, MaintenanceJob};
use airscout::services::{PathRequest, ServiceEvent, WatchItem};
use airscout::station_edits::{QrvEdit, Who};
use airscout::tiles::{self, TileProvider};
use airscout::tracker::{TrackInput, TrackShown};
use airscout::ui::options::OptionsTab;
use airscout::web_service::WebState;
use airscout::wintest_nearest::NearestSettings;
use as_aircraft::PlaneInfoCache;
use as_elevation::{ElevationModel, LocalObstruction};
use as_geo::latlon::{GPoint, GRect};
use as_settings::{ElevationEnabled, Secret, Settings};
use as_stations::{Location, Qrv};
use eframe::egui::{self, Vec2};
use egui_kittest::Harness;
use std::cell::RefCell;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::time::Duration;
use tempfile::TempDir;

/// The service calls that open a network connection (or let workers open one). Besides these,
/// `run_analysis` with [`AnalysisJob::Download`] and `run_maintenance` with a job that
/// downloads ([`maintenance_downloads`]) count.
pub const NETWORK: &[&str] = &[
    "start_feed",
    "check_news",
    "check_dark_tiles",
    "request_qrz_lookup",
    "start_background",
    "restart_background",
    "start_integrations",
    "set_web_settings",
];

/// The service calls that start a local job (local files and databases only), unless the job
/// downloads. `request_point_elevation` reads the local elevation database.
pub const LOCAL_JOBS: &[&str] = &[
    "run_analysis",
    "run_maintenance",
    "load_stations",
    "request_options_station_details",
    "request_point_elevation",
];

/// Whether an analysis job downloads. Exhaustive without a wildcard arm, so a new variant
/// must be classified.
pub fn analysis_downloads(job: &AnalysisJob) -> bool {
    match job {
        AnalysisJob::Download(_) => true,
        AnalysisJob::LoadHistory { .. }
        | AnalysisJob::SavePositions { .. }
        | AnalysisJob::LoadFiles(_)
        | AnalysisJob::ClearPositions
        | AnalysisJob::ExportPath { .. }
        | AnalysisJob::PlaneLists { .. }
        | AnalysisJob::ExportPlane { .. }
        | AnalysisJob::Crossings { .. }
        | AnalysisJob::Traffic { .. }
        | AnalysisJob::ExportCrossings { .. } => false,
    }
}

/// Whether a maintenance job downloads (the coverage catalogue, the area preload of map tiles
/// and elevation squares). Exhaustive without a wildcard arm, so a new variant must be
/// classified.
pub fn maintenance_downloads(job: &MaintenanceJob) -> bool {
    match job {
        MaintenanceJob::Coverage { .. } | MaintenanceJob::DownloadArea { .. } => true,
        MaintenanceJob::Sizes
        | MaintenanceJob::Tables(_)
        | MaintenanceJob::ClearTable(..)
        | MaintenanceJob::View(..)
        | MaintenanceJob::DeleteElevationPaths
        | MaintenanceJob::DeletePropagationPaths
        | MaintenanceJob::DeleteMapTiles
        | MaintenanceJob::DeleteStation { .. }
        | MaintenanceJob::Locations(_)
        | MaintenanceJob::ElevationGrid { .. }
        | MaintenanceJob::ExportElevationPath(_) => false,
    }
}

/// The arguments of one recorded service call, kept for the assertions. Caches, flags and the
/// returned values are not kept. Its `Debug` names the variant only, so no call sign, position,
/// URL or setting reaches a test diagnostic.
#[derive(Clone)]
pub enum Args {
    /// A call without arguments besides its id.
    None,
    /// `request_path`.
    Path(Box<PathRequest>),
    /// The settings of `start_feed`, `start_background`, `restart_background`,
    /// `start_speclab`, `start_integrations` and `set_web_settings`.
    Settings(Box<Settings>),
    /// `load_stations`.
    Area(Option<GRect>),
    /// `resolve_watchlist`.
    Watchlist(Vec<WatchItem>),
    /// `check_news`; the URL template of `check_dark_tiles`.
    Url(String),
    /// `set_near_field_suppression` [m].
    Meters(f64),
    /// `set_my`.
    My { call: String, lat: f64, lon: f64 },
    /// `write_options_station_edits`.
    StationEdits {
        locations: Vec<Location>,
        edits: Vec<QrvEdit>,
    },
    /// `request_options_station_details`.
    StationDetails {
        who: Who,
        enabled: ElevationEnabled,
        pos: GPoint,
    },
    /// `import_callsigns`.
    File(PathBuf),
    /// `request_qrz_lookup`.
    Qrz { who: Who, url: String },
    /// `qrv_write`.
    Qrvs(Vec<Qrv>),
    /// `obstruction_store`.
    Obstruction {
        model: ElevationModel,
        obstruction: Box<LocalObstruction>,
    },
    /// `start_horizon`.
    Horizon(Box<HorizonRequest>),
    /// `run_analysis`.
    Analysis(Box<AnalysisJob>),
    /// `run_maintenance`.
    Maintenance(Box<MaintenanceJob>),
    /// `request_ground_elevations`.
    Elevations { my: GPoint, dx: GPoint },
    /// `request_point_elevation`.
    PointElevation(Box<ElevationQuery>),
    /// `stop_integrations_and_wait`.
    Wait(Duration),
    /// `track_input`.
    Track(Box<TrackInput>),
    /// `set_nearest_settings`.
    Nearest(Box<NearestSettings>),
    /// The station reads `station_position` and `qrv_get_all`.
    Station { call: String, loc: String },
    /// The call sign reads `location_find` and `location_find_all`.
    Callsign(String),
    /// `obstruction_load`.
    ObstructionAt {
        model: ElevationModel,
        lat: f64,
        lon: f64,
    },
}

impl Args {
    /// The variant name, the only part `Debug` shows.
    pub fn kind(&self) -> &'static str {
        match self {
            Args::None => "None",
            Args::Path(_) => "Path",
            Args::Settings(_) => "Settings",
            Args::Area(_) => "Area",
            Args::Watchlist(_) => "Watchlist",
            Args::Url(_) => "Url",
            Args::Meters(_) => "Meters",
            Args::My { .. } => "My",
            Args::StationEdits { .. } => "StationEdits",
            Args::StationDetails { .. } => "StationDetails",
            Args::File(_) => "File",
            Args::Qrz { .. } => "Qrz",
            Args::Qrvs(_) => "Qrvs",
            Args::Obstruction { .. } => "Obstruction",
            Args::Horizon(_) => "Horizon",
            Args::Analysis(_) => "Analysis",
            Args::Maintenance(_) => "Maintenance",
            Args::Elevations { .. } => "Elevations",
            Args::PointElevation(_) => "PointElevation",
            Args::Wait(_) => "Wait",
            Args::Track(_) => "Track",
            Args::Nearest(_) => "Nearest",
            Args::Station { .. } => "Station",
            Args::Callsign(_) => "Callsign",
            Args::ObstructionAt { .. } => "ObstructionAt",
        }
    }
}

impl std::fmt::Debug for Args {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}(..)", self.kind())
    }
}

/// One recorded service call.
#[derive(Clone, Debug)]
pub struct Call {
    /// The `Services` method.
    pub name: &'static str,
    /// The job or request id, where the method takes one.
    pub id: Option<u64>,
    /// The other arguments (redacted in `Debug`).
    pub args: Args,
}

impl Call {
    fn new(name: &'static str, id: Option<u64>, args: Args) -> Self {
        Self { name, id, args }
    }

    /// The job of a `run_maintenance` call.
    pub fn maintenance(&self) -> Option<&MaintenanceJob> {
        match &self.args {
            Args::Maintenance(job) => Some(job),
            _ => None,
        }
    }

    /// The job of a `run_analysis` call.
    pub fn analysis(&self) -> Option<&AnalysisJob> {
        match &self.args {
            Args::Analysis(job) => Some(job),
            _ => None,
        }
    }

    /// Whether the call opens a network connection ([`NETWORK`]).
    pub fn is_network(&self) -> bool {
        NETWORK.contains(&self.name)
            || self.analysis().is_some_and(analysis_downloads)
            || self.maintenance().is_some_and(maintenance_downloads)
    }

    /// Whether the call starts a local job ([`LOCAL_JOBS`]).
    pub fn is_local_job(&self) -> bool {
        LOCAL_JOBS.contains(&self.name) && !self.is_network()
    }
}

/// The recorded service calls, in order, with the action boundary ([`Calls::mark`]).
#[derive(Clone, Debug, Default)]
pub struct Calls {
    /// Every work request (a `&mut self` method), in order.
    pub all: Vec<Call>,
    /// Every cheap read (a `&self` method), in order. Several run every frame; [`Self::network`]
    /// and [`Self::local_jobs`] ignore them.
    pub reads: Vec<Call>,
    mark: usize,
    read_mark: usize,
}

impl Calls {
    /// Set the action boundary after the calls so far.
    pub fn mark(&mut self) {
        self.mark = self.all.len();
        self.read_mark = self.reads.len();
    }

    /// The calls after the last [`Self::mark`].
    pub fn since_mark(&self) -> Calls {
        Calls {
            all: self.all[self.mark..].to_vec(),
            reads: self.reads[self.read_mark..].to_vec(),
            mark: 0,
            read_mark: 0,
        }
    }

    /// How many work requests open a network connection.
    pub fn network(&self) -> usize {
        self.all.iter().filter(|c| c.is_network()).count()
    }

    /// The work requests that start a local job, in order.
    pub fn local_jobs(&self) -> Vec<Call> {
        self.all
            .iter()
            .filter(|c| c.is_local_job())
            .cloned()
            .collect()
    }

    /// The work requests of method `name`, in order.
    pub fn named(&self, name: &str) -> Vec<Call> {
        self.all
            .iter()
            .filter(|c| c.name == name)
            .cloned()
            .collect()
    }

    /// The reads of method `name`, in order.
    pub fn reads_named(&self, name: &str) -> Vec<Call> {
        self.reads
            .iter()
            .filter(|c| c.name == name)
            .cloned()
            .collect()
    }

    /// The id of the last `run_maintenance` job that matches `f`.
    pub fn last_maintenance(&self, f: impl Fn(&MaintenanceJob) -> bool) -> Option<u64> {
        self.all
            .iter()
            .rev()
            .find(|c| c.maintenance().is_some_and(&f))
            .and_then(|c| c.id)
    }

    /// The id of the last `run_analysis` job that matches `f`.
    pub fn last_analysis(&self, f: impl Fn(&AnalysisJob) -> bool) -> Option<u64> {
        self.all
            .iter()
            .rev()
            .find(|c| c.analysis().is_some_and(&f))
            .and_then(|c| c.id)
    }
}

/// Fake services that record every call with its arguments into `calls` and do nothing else:
/// the work requests (`&mut self`) into [`Calls::all`], the cheap reads (`&self`: `web_state`,
/// `background_jobs`, the station lookups, …) into [`Calls::reads`]. Every method returns the
/// trait default (`start_feed` returns `Ok`).
#[derive(Clone, Default)]
pub struct CountingServices {
    pub calls: Rc<RefCell<Calls>>,
    /// What `obstruction_load` returns: this obstruction (at the asked position) when set, else
    /// the error "no elevation database".
    pub obstruction: Rc<RefCell<Option<LocalObstruction>>>,
}

impl CountingServices {
    fn record(&self, name: &'static str, id: Option<u64>, args: Args) {
        self.calls.borrow_mut().all.push(Call::new(name, id, args));
    }

    fn read(&self, name: &'static str, args: Args) {
        self.calls
            .borrow_mut()
            .reads
            .push(Call::new(name, None, args));
    }

    fn settings(s: &Settings) -> Args {
        Args::Settings(Box::new(s.clone()))
    }
}

impl Services for CountingServices {
    fn request_path(&mut self, req: PathRequest) {
        self.record("request_path", Some(req.id), Args::Path(Box::new(req)));
    }
    fn start_feed(
        &mut self,
        feed_id: u64,
        settings: &Settings,
        _cache: Arc<PlaneInfoCache>,
    ) -> Result<(), String> {
        self.record("start_feed", Some(feed_id), Self::settings(settings));
        Ok(())
    }
    fn stop_feed(&mut self) {
        self.record("stop_feed", None, Args::None);
    }
    fn station_position(&self, call: &str, loc: &str) -> Option<GPoint> {
        self.read(
            "station_position",
            Args::Station {
                call: call.to_owned(),
                loc: loc.to_owned(),
            },
        );
        None
    }
    fn location_find(&self, call: &str) -> Option<GPoint> {
        self.read("location_find", Args::Callsign(call.to_owned()));
        None
    }
    fn location_find_all(&self, call: &str) -> Vec<GPoint> {
        self.read("location_find_all", Args::Callsign(call.to_owned()));
        Vec::new()
    }
    fn load_stations(&mut self, area: Option<GRect>) {
        self.record("load_stations", None, Args::Area(area));
    }
    fn load_airports(&mut self, id: u64) {
        self.record("load_airports", Some(id), Args::None);
    }
    fn resolve_watchlist(&mut self, id: u64, items: Vec<WatchItem>) {
        self.record("resolve_watchlist", Some(id), Args::Watchlist(items));
    }
    fn check_news(&mut self, url: &str) {
        self.record("check_news", None, Args::Url(url.to_owned()));
    }
    fn check_dark_tiles(&mut self, key_id: u64, provider: TileProvider) {
        self.record("check_dark_tiles", Some(key_id), Args::Url(provider.url));
    }
    fn restart_background(&mut self, settings: &Settings, generation: u64) {
        self.record(
            "restart_background",
            Some(generation),
            Self::settings(settings),
        );
    }
    fn start_background(&mut self, settings: &Settings, generation: u64) {
        self.record(
            "start_background",
            Some(generation),
            Self::settings(settings),
        );
    }
    fn stop_background(&mut self) {
        self.record("stop_background", None, Args::None);
    }
    fn background_jobs(&self) -> usize {
        self.read("background_jobs", Args::None);
        0
    }
    fn set_near_field_suppression(&mut self, m: f64) {
        self.record("set_near_field_suppression", None, Args::Meters(m));
    }
    fn set_my(&mut self, call: &str, lat: f64, lon: f64) {
        self.record(
            "set_my",
            None,
            Args::My {
                call: call.to_owned(),
                lat,
                lon,
            },
        );
    }
    fn write_options_station_edits(
        &mut self,
        locations: &[Location],
        edits: &[QrvEdit],
    ) -> Result<(), String> {
        self.record(
            "write_options_station_edits",
            None,
            Args::StationEdits {
                locations: locations.to_vec(),
                edits: edits.to_vec(),
            },
        );
        Err("Station database unavailable".into())
    }
    fn request_options_station_details(
        &mut self,
        id: u64,
        who: Who,
        enabled: ElevationEnabled,
        pos: GPoint,
    ) {
        self.record(
            "request_options_station_details",
            Some(id),
            Args::StationDetails { who, enabled, pos },
        );
    }
    fn import_callsigns(&mut self, id: u64, path: PathBuf) {
        self.record("import_callsigns", Some(id), Args::File(path));
    }
    fn request_qrz_lookup(&mut self, id: u64, who: Who, url: String) {
        self.record("request_qrz_lookup", Some(id), Args::Qrz { who, url });
    }
    fn qrv_get_all(&self, call: &str, loc: &str) -> Vec<Qrv> {
        self.read(
            "qrv_get_all",
            Args::Station {
                call: call.to_owned(),
                loc: loc.to_owned(),
            },
        );
        Vec::new()
    }
    fn qrv_write(&mut self, qrvs: &[Qrv]) -> Result<usize, String> {
        self.record("qrv_write", None, Args::Qrvs(qrvs.to_vec()));
        Ok(0)
    }
    fn obstruction_load(
        &self,
        model: ElevationModel,
        lat: f64,
        lon: f64,
    ) -> Result<LocalObstruction, String> {
        self.read("obstruction_load", Args::ObstructionAt { model, lat, lon });
        match &*self.obstruction.borrow() {
            Some(o) => Ok(LocalObstruction {
                lat,
                lon,
                ..o.clone()
            }),
            None => Err("no elevation database".into()),
        }
    }
    fn obstruction_store(
        &mut self,
        model: ElevationModel,
        o: &LocalObstruction,
    ) -> Result<bool, String> {
        self.record(
            "obstruction_store",
            None,
            Args::Obstruction {
                model,
                obstruction: Box::new(o.clone()),
            },
        );
        Err("no elevation database".into())
    }
    fn start_horizon(&mut self, req: HorizonRequest) -> Result<(), String> {
        self.record("start_horizon", Some(req.id), Args::Horizon(Box::new(req)));
        Err("no elevation database".into())
    }
    fn cancel_horizon(&mut self) {
        self.record("cancel_horizon", None, Args::None);
    }
    fn start_speclab(&mut self, settings: &Settings, _record: Arc<AtomicBool>) {
        self.record("start_speclab", None, Self::settings(settings));
    }
    fn stop_speclab(&mut self) {
        self.record("stop_speclab", None, Args::None);
    }
    fn run_analysis(&mut self, id: u64, job: AnalysisJob) {
        self.record("run_analysis", Some(id), Args::Analysis(Box::new(job)));
    }
    fn cancel_analysis(&mut self) {
        self.record("cancel_analysis", None, Args::None);
    }
    fn run_maintenance(&mut self, id: u64, job: MaintenanceJob) {
        self.record(
            "run_maintenance",
            Some(id),
            Args::Maintenance(Box::new(job)),
        );
    }
    fn cancel_maintenance(&mut self, id: u64) {
        self.record("cancel_maintenance", Some(id), Args::None);
    }
    fn elevation_free_space(&self) -> Option<u64> {
        self.read("elevation_free_space", Args::None);
        None
    }
    fn request_ground_elevations(&mut self, id: u64, my: GPoint, dx: GPoint) {
        self.record(
            "request_ground_elevations",
            Some(id),
            Args::Elevations { my, dx },
        );
    }
    fn request_point_elevation(&mut self, q: ElevationQuery) {
        let seq = q.seq;
        self.record(
            "request_point_elevation",
            Some(seq),
            Args::PointElevation(Box::new(q)),
        );
    }
    fn start_integrations(&mut self, s: &Settings, generation: u64, _cache: Arc<PlaneInfoCache>) {
        self.record("start_integrations", Some(generation), Self::settings(s));
    }
    fn stop_integrations(&mut self) {
        self.record("stop_integrations", None, Args::None);
    }
    fn stop_integrations_and_wait(&mut self, max: Duration) {
        self.record("stop_integrations_and_wait", None, Args::Wait(max));
    }
    fn track_input(&mut self, i: TrackInput) {
        self.record("track_input", None, Args::Track(Box::new(i)));
    }
    fn track_shown(&self) -> Option<TrackShown> {
        self.read("track_shown", Args::None);
        None
    }
    fn set_nearest_settings(&mut self, n: NearestSettings) {
        self.record("set_nearest_settings", None, Args::Nearest(Box::new(n)));
    }
    fn wintest_local_addr(&self) -> Option<SocketAddr> {
        self.read("wintest_local_addr", Args::None);
        None
    }
    fn set_web_settings(&mut self, s: &Settings) {
        self.record("set_web_settings", None, Self::settings(s));
    }
    fn web_local_addr(&self) -> Option<SocketAddr> {
        self.read("web_local_addr", Args::None);
        None
    }
    fn web_state(&self) -> WebState {
        self.read("web_state", Args::None);
        WebState::Off
    }
}

/// The most passes [`Shell::settle`] runs.
const MAX_PASSES: usize = 32;

/// The app shell drawn through `egui_kittest`.
pub struct Shell {
    pub harness: Harness<'static, AirScoutApp>,
    pub calls: Rc<RefCell<Calls>>,
    /// What the services' `obstruction_load` returns ([`CountingServices::obstruction`]).
    pub obstruction: Rc<RefCell<Option<LocalObstruction>>>,
    /// The service event channel the shell drains every frame.
    pub events: Sender<ServiceEvent>,
    /// The data directory, with the tile cache directory and the (cold) tile store.
    pub data_dir: TempDir,
}

/// The app shell around `settings` at a window of `size` points: an [`AirScoutApp::for_test`]
/// with [`CountingServices`], a temp data directory with its tile cache directory, and a cold
/// tile store as `map_store`, drawn with [`AirScoutApp::frame`] and the forms trace on. As in
/// [`AirScoutApp::for_test`], the maps may not download (`state.tile_policy` has no HTTP cache),
/// so the dialog maps are cache-only; a test that sets one lets them download like the main
/// map.
pub fn shell(settings: Settings, size: Vec2) -> Shell {
    let data_dir = tempfile::tempdir().expect("temp data dir");
    let tile_dir = tiles::tiles_cache_dir(data_dir.path());
    std::fs::create_dir_all(&tile_dir).expect("tile cache dir");
    let services = CountingServices::default();
    let calls = services.calls.clone();
    let obstruction = services.obstruction.clone();
    let mut state = AppState::new(
        settings,
        None,
        Box::new(services),
        Arc::new(PlaneInfoCache::new()),
    );
    state.data_dir = Some(data_dir.path().to_path_buf());
    let (store, error) = tiles::open_store(data_dir.path());
    assert!(error.is_none(), "tile store: {error:?}");
    state.map_store = store;
    let (events, rx) = std::sync::mpsc::channel();
    let app = AirScoutApp::for_test(state, rx);
    let harness = Harness::builder()
        .with_size(size)
        .with_step_dt(0.01)
        .build_ui_state(
            |ui, app: &mut AirScoutApp| {
                super::dialog::begin_pass(ui.ctx());
                app.frame(ui);
            },
            app,
        );
    Shell {
        harness,
        calls,
        obstruction,
        events,
        data_dir,
    }
}

impl Shell {
    /// The app state.
    pub fn state(&mut self) -> &mut AppState {
        &mut self.harness.state_mut().state
    }

    /// Run passes until none asks for an immediate repaint (at most [`MAX_PASSES`]). The trace
    /// and the fits hold the last draw pass only: every pass clears them first
    /// ([`super::dialog::begin_pass`]).
    pub fn settle(&mut self) {
        for _ in 0..MAX_PASSES {
            self.harness.step();
            let idle = self
                .harness
                .output()
                .viewport_output
                .get(&egui::ViewportId::ROOT)
                .is_none_or(|v| v.repaint_delay > Duration::ZERO);
            if idle {
                break;
            }
        }
    }

    /// Answer job `id` with `event`, as a worker would, and settle.
    pub fn answer(&mut self, id: u64, event: JobEvent) {
        self.events
            .send(ServiceEvent::Job { id, event })
            .expect("the shell holds the receiver");
        self.settle();
    }

    /// Open Options through its opener, answer the sizes job it queues (which frees the
    /// maintenance slot), switch to `tab` and settle, so the requests `tab` makes on entry are
    /// part of the setup. Call `calls.borrow_mut().mark()` after it.
    pub fn open_options(&mut self, tab: OptionsTab) {
        assert!(self.state().open_options_dlg(), "Options opens");
        self.settle();
        let id = self
            .calls
            .borrow()
            .last_maintenance(|j| matches!(j, MaintenanceJob::Sizes))
            .expect("opening Options reads the database sizes");
        let sizes = DbId::all()
            .into_iter()
            .map(|d| (d, format!("/data/{}", d.file_name()), 1.0))
            .collect();
        self.answer(id, JobEvent::Sizes(sizes));
        self.state()
            .options_dlg
            .as_mut()
            .expect("Options is open")
            .tab = tab;
        self.settle();
    }
}

/// The key under which [`root_shell`] keeps the last return of [`RootApp::frame`].
const ROOT_OUTCOME: &str = "gui_ref.shell.root_outcome";

/// The window root with the cleanup dialog first ([`RootApp::with_cleanup`]) at a window of
/// `size` points, drawn with [`RootApp::frame`]. It reaches the startup path only.
pub fn root_shell(
    settings_path: PathBuf,
    data_dir: PathBuf,
    size: Vec2,
) -> Harness<'static, RootApp> {
    Harness::builder()
        .with_size(size)
        .with_step_dt(0.01)
        .build_ui_state(
            |ui, root: &mut RootApp| {
                super::dialog::begin_pass(ui.ctx());
                let outcome = root.frame(ui);
                ui.ctx().data_mut(|d| {
                    d.insert_temp(egui::Id::unique(ROOT_OUTCOME), outcome);
                });
            },
            RootApp::with_cleanup(settings_path, data_dir),
        )
}

/// What [`RootApp::frame`] returned in the last pass of a [`root_shell`].
pub fn root_outcome(h: &Harness<'static, RootApp>) -> Option<CleanupOutcome> {
    h.ctx
        .data(|d| d.get_temp::<Option<CleanupOutcome>>(egui::Id::unique(ROOT_OUTCOME)))
        .flatten()
}

/// A tile server on localhost that counts accepted connections and answers each with 404
/// (or the status of [`tile_server_answering`]).
pub struct TileServer {
    /// The URL template, `http://127.0.0.1:<port>/{z}/{x}/{y}.png`.
    pub url: String,
    pub hits: Arc<AtomicUsize>,
}

/// Start a [`TileServer`] on `127.0.0.1:0`. Its thread runs until the test process ends.
pub fn tile_server() -> TileServer {
    tile_server_answering("404 Not Found")
}

/// [`tile_server`] answering each request with the HTTP `status` (`"403 Forbidden"`) and no
/// body.
pub fn tile_server_answering(status: &'static str) -> TileServer {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind localhost");
    let port = listener.local_addr().expect("local addr").port();
    let hits = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&hits);
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else {
                continue;
            };
            counter.fetch_add(1, Ordering::SeqCst);
            let _ = stream.set_read_timeout(Some(Duration::from_millis(200)));
            let mut request = [0u8; 2048];
            let _ = stream.read(&mut request);
            let _ = stream.write_all(
                format!("HTTP/1.1 {status}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                    .as_bytes(),
            );
        }
    });
    TileServer {
        url: format!("http://127.0.0.1:{port}/{{z}}/{{x}}/{{y}}.png"),
        hits,
    }
}

impl TileServer {
    /// A tile provider that names this server, for `TilePolicy::set_provider_override`.
    pub fn provider(&self) -> TileProvider {
        TileProvider {
            name: "Localhost",
            url: self.url.clone(),
            attribution: "localhost",
            attribution_url: "http://127.0.0.1/",
            max_zoom: 19,
            api_key: Secret::default(),
        }
    }

    /// The connections accepted so far.
    pub fn hits(&self) -> usize {
        self.hits.load(Ordering::SeqCst)
    }
}
