//! The real and failed implementations of [`Services`].

use super::*;
use crate::analysis::AnalysisJob;
use crate::cat_service::CatIntegration;
use crate::jobs::JobRunner;
use crate::net_addrs::NetAddrs;
use crate::station_edits::QrvEdit;
use crate::track_outputs::TrackConfig;
use crate::track_service::{TrackCtx, TrackService};
use crate::tracker::{TrackInput, TrackInputCell, TrackShown};
use crate::web_api::WebCtx;
use crate::web_service::{keeps_server, web_config, WebService, WebState};
use crate::wintest_nearest::NearestSettings;
use crate::wintest_service::{WinTestConfig, WinTestCtx, WinTestService};
use as_web::server::WebConfig;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::RwLock;

/// The real services: path thread plus feed worker, events into one channel.
pub struct RealServices {
    paths: Paths,
    path_service: Option<PathService>,
    feed: Option<FeedService>,
    horizon: Option<HorizonHandle>,
    background: Option<BackgroundService>,
    /// Running-worker counter shared by every `BackgroundService` generation: it only decreases
    /// when a worker actually exits, so a restart never loses a still-running older worker (#155).
    background_running: Arc<AtomicUsize>,
    speclab: Option<SpecLabService>,
    /// Cancel flag of the running analysis job.
    analysis: Option<Arc<AtomicBool>>,
    /// Cancel flags of the maintenance jobs that may still run (see `run_maintenance`).
    maintenance: Vec<(u64, Arc<AtomicBool>)>,
    /// Signal level history, opened on the first Spectrum Lab start.
    signals: Option<Arc<SignalDb>>,
    /// Enabled elevation models of the settings the background workers got last.
    elevation: as_settings::ElevationEnabled,
    /// Win-Test receiver, while `server.activate`.
    wintest: Option<WinTestService>,
    /// Track worker, while `track.activate`.
    track: Option<TrackService>,
    /// The app's tracking input; one cell for the whole lifetime, so a restarted Track worker
    /// steps from the current input at once.
    track_input: TrackInputCell,
    /// CAT worker (while `cat.activate`) and the Doppler cell the Track worker writes.
    cat: CatIntegration,
    /// What the Win-Test receiver answers ASSETPATH with; the app updates it live.
    nearest: Arc<RwLock<NearestSettings>>,
    /// Web server with the config it was started for, while `server.activate`.
    web: Option<(WebConfig, WebService)>,
    /// The settings the web routes read; one for the whole lifetime.
    web_live: Arc<RwLock<Settings>>,
    /// Interface addresses of the integration sockets.
    net: NetAddrs,
    tx: Sender<ServiceEvent>,
}

impl RealServices {
    pub fn new(paths: Paths, tx: Sender<ServiceEvent>) -> Self {
        let path_service = PathService::spawn(paths.clone(), tx.clone());
        Self {
            paths,
            path_service: Some(path_service),
            feed: None,
            horizon: None,
            background: None,
            background_running: Arc::new(AtomicUsize::new(0)),
            speclab: None,
            analysis: None,
            maintenance: Vec::new(),
            signals: None,
            elevation: Default::default(),
            wintest: None,
            track: None,
            track_input: TrackInputCell::default(),
            cat: CatIntegration::default(),
            nearest: Arc::new(RwLock::new(NearestSettings::from_settings(
                &Settings::default(),
            ))),
            web: None,
            web_live: Arc::new(RwLock::new(Settings::default())),
            net: NetAddrs::default(),
            tx,
        }
    }

    /// Other interface addresses for the integration sockets (tests: loopback).
    pub fn with_net(mut self, net: NetAddrs) -> Self {
        self.net = net;
        self
    }

    /// Stops the web server and starts one for the settings, unless its config (activation,
    /// port, bind) is unchanged and it is bound: then it keeps its connections (D3). A
    /// server that is not bound yet is restarted, so each Options close makes a fresh bind
    /// attempt and reports a lasting bind error again. Each server gets a fresh stop flag;
    /// stopping sets the old one, which cancels its path calculations.
    fn restart_web_if_changed(&mut self, s: &Settings, cache: &Arc<PlaneInfoCache>) {
        let want = web_config(s, self.net);
        let keep = match &self.web {
            Some((c, w)) => keeps_server(c, &w.state(), want.as_ref()),
            None => want.is_none(),
        };
        if keep {
            return;
        }
        if let Some((_, mut w)) = self.web.take() {
            w.stop();
        }
        if let Some(cfg) = want {
            let ctx = WebCtx {
                paths: self.paths.clone(),
                cache: cache.clone(),
                live: self.web_live.clone(),
                aircraft: None,
                tmp_dir: self.paths.data_dir.join("tmp"),
                stop: Arc::new(AtomicBool::new(false)),
            };
            let svc = WebService::start(cfg.clone(), ctx, self.tx.clone());
            self.web = Some((cfg, svc));
        }
    }
}

impl Services for RealServices {
    fn check_news(&mut self, url: &str) {
        let url = url.to_owned();
        let tx = self.tx.clone();
        let worker = std::thread::Builder::new()
            .name("check-news".into())
            .spawn(move || {
                let _ = tx.send(ServiceEvent::News(crate::news::last_modified(&url)));
            });
        if let Err(error) = worker {
            let _ = self.tx.send(ServiceEvent::News(Err(error.to_string())));
        }
    }

    fn check_dark_tiles(&mut self, key_id: u64, provider: crate::tiles::TileProvider) {
        spawn_dark_check(&self.tx, key_id, provider);
    }

    fn request_path(&mut self, req: PathRequest) {
        if let Some(p) = &self.path_service {
            p.request(req);
        }
    }

    fn start_feed(
        &mut self,
        feed_id: u64,
        settings: &Settings,
        cache: Arc<PlaneInfoCache>,
    ) -> Result<(), String> {
        self.stop_feed();
        let listener = web_config(settings, self.net)
            .map(|config| self.web_local_addr().unwrap_or(config.bind));
        let f = FeedService::start_with_listener(
            &self.paths,
            settings,
            cache,
            self.tx.clone(),
            feed_id,
            listener,
        )
        .map_err(|e| e.to_string())?;
        self.feed = Some(f);
        Ok(())
    }

    fn stop_feed(&mut self) {
        if let Some(f) = self.feed.take() {
            f.stop();
        }
    }

    fn request_options_station_details(
        &mut self,
        id: u64,
        who: Who,
        enabled: as_settings::ElevationEnabled,
        pos: GPoint,
    ) {
        let store = self.paths.store.clone();
        let tx = self.tx.clone();
        let spawned = std::thread::Builder::new()
            .name("options-station-details".into())
            .spawn(move || {
                let model = enabled.effective_model();
                let elevation_m = (model != ElevationModel::None).then(|| {
                    crate::services::ground_elevation(&store, &enabled, pos.lat, pos.lon) as i16
                });
                let obstruction = if who != Who::My || model == ElevationModel::None {
                    None
                } else {
                    store
                        .local_obstruction_find(model, pos.lat, pos.lon)
                        .ok()
                        .map(|row| row.is_some())
                };
                let _ = tx.send(ServiceEvent::OptionsStationDetails {
                    id,
                    who,
                    elevation_m,
                    obstruction,
                });
            });
        answer_unstarted_options_station_details(&self.tx, id, who, spawned);
    }

    fn request_qrz_lookup(&mut self, id: u64, who: Who, url: String) {
        let tx = self.tx.clone();
        let spawned = std::thread::Builder::new()
            .name("qrz-lookup".into())
            .spawn(move || {
                let position = crate::services::qrz_lookup(&url);
                let _ = tx.send(ServiceEvent::QrzLookup { id, who, position });
            });
        answer_unstarted_qrz_lookup(&self.tx, id, who, spawned);
    }

    fn import_callsigns(&mut self, id: u64, path: PathBuf) {
        let db = self.paths.stations.clone();
        let tx = self.tx.clone();
        let r = std::thread::Builder::new()
            .name("import-callsigns".into())
            .spawn(move || {
                let result = crate::services::import_callsigns(&db, &path);
                let _ = tx.send(ServiceEvent::CallsignImport { id, result });
            });
        if r.is_err() {
            let _ = self.tx.send(ServiceEvent::CallsignImport {
                id,
                result: Err("Cannot import the callsign database: no worker thread.".into()),
            });
        }
    }

    fn request_ground_elevations(&mut self, id: u64, my: GPoint, dx: GPoint) {
        let store = self.paths.store.clone();
        let en = self.elevation;
        let tx = self.tx.clone();
        let spawned = std::thread::Builder::new()
            .name("ground-elevations".into())
            .spawn(move || {
                let at = |p: GPoint| crate::services::ground_elevation(&store, &en, p.lat, p.lon);
                let _ = tx.send(ServiceEvent::TrackHeights {
                    id,
                    my_m: at(my),
                    dx_m: at(dx),
                });
            });
        answer_unstarted_track_heights(&self.tx, id, spawned);
    }

    fn request_point_elevation(&mut self, q: ElevationQuery) {
        let store = self.paths.store.clone();
        let tx = self.tx.clone();
        // The sender and the seq stay here, so a worker that cannot start still answers.
        let seq = q.seq;
        let spawned = std::thread::Builder::new()
            .name("point-elevation".into())
            .spawn(move || {
                let m = crate::services::point_elevation_with(&q.enabled, &q.order, |model| {
                    store.elevation(model, q.lat, q.lon, false)
                });
                let _ = tx.send(ServiceEvent::PointElevation(ElevationAnswer {
                    seq: q.seq,
                    m,
                }));
            });
        answer_unstarted_point_elevation(&self.tx, seq, spawned);
    }

    fn start_background(&mut self, settings: &Settings, generation: u64) {
        self.elevation = settings.elevation_enabled;
        // the old service is cancelled and detached; a fresh flag keeps it silent for good. The
        // new generation shares `background_running`, so a worker of the old one that is still
        // inside a request stays counted until it exits (#155).
        self.stop_background();
        let svc = BackgroundService::start(
            self.paths.clone(),
            settings,
            self.tx.clone(),
            Arc::new(AtomicBool::new(false)),
            generation,
            self.background_running.clone(),
        );
        self.background = Some(svc);
    }

    fn stop_background(&mut self) {
        if let Some(b) = self.background.take() {
            b.stop();
        }
    }

    fn background_jobs(&self) -> usize {
        self.background_running.load(Ordering::SeqCst)
    }

    fn restart_background(&mut self, settings: &Settings, generation: u64) {
        self.start_background(settings, generation);
    }

    fn start_speclab(&mut self, settings: &Settings, record: Arc<AtomicBool>) {
        self.stop_speclab();
        let signals = match &self.signals {
            Some(s) => s.clone(),
            None => match SignalDb::open(&self.paths.data_dir) {
                Ok(s) => {
                    let s = Arc::new(s);
                    self.signals = Some(s.clone());
                    s
                }
                Err(e) => {
                    let _ = self
                        .tx
                        .send(ServiceEvent::SpectrumError(format!("signal database: {e}")));
                    return;
                }
            },
        };
        self.speclab = Some(SpecLabService::start(
            &settings.speclab,
            signals,
            record,
            self.tx.clone(),
            Arc::new(AtomicBool::new(false)),
        ));
    }

    fn stop_speclab(&mut self) {
        if let Some(s) = self.speclab.take() {
            s.stop();
        }
    }

    fn run_analysis(&mut self, id: u64, job: AnalysisJob) {
        self.cancel_analysis();
        let cancel = Arc::new(AtomicBool::new(false));
        self.analysis = Some(cancel.clone());
        let dir = self.paths.data_dir.clone();
        JobRunner::spawn("analysis", id, cancel, self.tx.clone(), move |ctx| {
            crate::analysis::run(ctx, &dir, job)
        });
    }

    fn cancel_analysis(&mut self) {
        if let Some(c) = self.analysis.take() {
            c.store(true, Ordering::Relaxed);
        }
    }

    fn run_maintenance(&mut self, id: u64, job: crate::maintenance::MaintenanceJob) {
        let paths = self.paths.clone();
        let cancel = Arc::new(AtomicBool::new(false));
        // a flag only the list holds belongs to a finished job (its thread dropped the other)
        self.maintenance.retain(|(_, c)| Arc::strong_count(c) > 1);
        self.maintenance.push((id, cancel.clone()));
        // The area download writes the tile store and elevation database like the background
        // updaters and calculators do: it counts as a background job while it runs, so a
        // destructive maintenance is refused until it ends (#155).
        let guard = match &job {
            crate::maintenance::MaintenanceJob::DownloadArea { .. } => {
                self.background_running.fetch_add(1, Ordering::SeqCst);
                Some(crate::background::RunningGuard(
                    self.background_running.clone(),
                ))
            }
            _ => None,
        };
        JobRunner::spawn("maintenance", id, cancel, self.tx.clone(), move |ctx| {
            let _guard = guard;
            crate::maintenance::run(ctx, &paths, job)
        });
    }

    fn cancel_maintenance(&mut self, id: u64) {
        if let Some((_, c)) = self.maintenance.iter().find(|(i, _)| *i == id) {
            c.store(true, Ordering::Relaxed);
        }
    }

    fn elevation_free_space(&self) -> Option<u64> {
        use crate::history_download::DiskSpace;
        crate::history_download::Fs4Disk
            .available(self.paths.store.dir())
            .ok()
    }

    fn set_near_field_suppression(&mut self, m: f64) {
        self.paths.engine.set_near_field_suppression_m(m);
    }

    fn set_my(&mut self, call: &str, lat: f64, lon: f64) {
        self.paths.set_my_station(MyStation {
            call: call.into(),
            lat,
            lon,
        });
    }

    fn station_position(&self, call: &str, loc: &str) -> Option<GPoint> {
        let l = self.paths.stations.location_find(call, Some(loc)).ok()??;
        Some(GPoint::new(l.lat, l.lon))
    }

    fn location_find(&self, call: &str) -> Option<GPoint> {
        let l = self.paths.stations.location_find(call, None).ok()??;
        Some(GPoint::new(l.lat, l.lon))
    }

    fn location_find_all(&self, call: &str) -> Vec<GPoint> {
        self.paths
            .stations
            .locations_by_call(call)
            .unwrap_or_default()
            .into_iter()
            .map(|l| GPoint::new(l.lat, l.lon))
            .collect()
    }

    fn write_options_station_edits(
        &mut self,
        locations: &[Location],
        edits: &[QrvEdit],
    ) -> Result<(), String> {
        let mut upserts = Vec::new();
        let mut deletes = Vec::new();
        for edit in edits {
            match edit {
                QrvEdit::Upsert(row) => upserts.push(row.clone()),
                QrvEdit::Delete {
                    key,
                    band,
                    expected_updated_at,
                } => {
                    deletes.push((key.0.as_str(), key.1.as_str(), *band, *expected_updated_at));
                }
            }
        }
        // The transaction also stamps the QRV user-edit marker if it changes any QRV rows.
        self.paths
            .stations
            .apply_station_edits(locations, &upserts, &deletes)
            .map(|_| ())
            .map_err(|_| "Station database write failed.".to_owned())
    }

    fn qrv_get_all(&self, call: &str, loc: &str) -> Vec<Qrv> {
        self.paths
            .stations
            .qrv_get_all(call, loc)
            .unwrap_or_default()
    }

    fn qrv_write(&mut self, qrvs: &[Qrv]) -> Result<usize, String> {
        let st = &self.paths.stations;
        let n = st
            .qrv_bulk_insert_or_update_if_newer(qrvs)
            .map_err(|e| e.to_string())?;
        if n > 0 {
            // the background calculator reruns on a user edit (antenna heights); own marker, as
            // "QRV" is the stations updater's last-import marker
            st.set_table_timestamp(as_stations::QRV_USER_EDIT_MARKER, Utc::now())
                .map_err(|e| e.to_string())?;
        }
        Ok(n)
    }

    fn obstruction_load(
        &self,
        model: ElevationModel,
        lat: f64,
        lon: f64,
    ) -> Result<LocalObstruction, String> {
        self.paths
            .store
            .local_obstruction_find_or_create_default(model, lat, lon, true)
            .map_err(|e| e.to_string())
    }

    fn obstruction_store(
        &mut self,
        model: ElevationModel,
        o: &LocalObstruction,
    ) -> Result<bool, String> {
        self.paths
            .store
            .local_obstruction_insert_or_update_if_newer(model, o, Utc::now())
            .map_err(|e| e.to_string())
    }

    fn start_horizon(&mut self, req: HorizonRequest) -> Result<(), String> {
        // dropping the old handle cancels its calculation
        self.horizon = Some(HorizonService::start(
            self.paths.clone(),
            req,
            self.tx.clone(),
        ));
        Ok(())
    }

    fn cancel_horizon(&mut self) {
        self.horizon = None;
    }

    fn start_integrations(&mut self, s: &Settings, generation: u64, cache: Arc<PlaneInfoCache>) {
        self.set_web_settings(s);
        self.restart_web_if_changed(s, &cache);
        self.stop_integrations();
        self.set_nearest_settings(NearestSettings::from_settings(s));
        // the services bind and connect on their own threads
        if s.server.activate {
            self.wintest = Some(WinTestService::start(
                WinTestConfig::from_settings(s, self.net),
                WinTestCtx {
                    paths: self.paths.clone(),
                    cache: cache.clone(),
                    live: self.nearest.clone(),
                    tx: self.tx.clone(),
                    generation,
                },
            ));
        }
        // CAT first: the Track worker pushes into the cell of this CAT start
        self.cat.start(s, &self.tx, generation);
        if s.track.activate {
            let cfg = TrackConfig::from_settings(s, &self.paths.data_dir, self.net);
            self.track = Some(TrackService::start(
                cfg,
                TrackCtx {
                    input: self.track_input.clone(),
                    cache,
                    doppler: self.cat.cell(),
                    tx: self.tx.clone(),
                    generation,
                },
            ));
        }
    }

    /// The web server is not in the C# stop list (`MapDlg.cs:2477-2503`): it keeps running
    /// in HISTORY and while Options is open. `Drop` stops it.
    fn stop_integrations(&mut self) {
        if let Some(w) = self.wintest.take() {
            w.stop();
        }
        if let Some(mut t) = self.track.take() {
            t.stop();
        }
        self.cat.stop();
    }

    fn stop_integrations_and_wait(&mut self, max: Duration) {
        // taken first: `stop_integrations` would drop the handle that `wait` needs
        let cat = self.cat.take_stopped();
        self.stop_integrations();
        if let Some(c) = cat {
            c.wait(max);
        }
    }

    fn track_input(&mut self, i: TrackInput) {
        *self
            .track_input
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = i;
    }

    fn track_shown(&self) -> Option<TrackShown> {
        self.track.as_ref().map(TrackService::shown)
    }

    fn set_nearest_settings(&mut self, n: NearestSettings) {
        *self.nearest.write().unwrap_or_else(|e| e.into_inner()) = n;
    }

    fn wintest_local_addr(&self) -> Option<SocketAddr> {
        self.wintest.as_ref().and_then(|w| w.local_addr())
    }

    fn set_web_settings(&mut self, s: &Settings) {
        *self.web_live.write().unwrap_or_else(|e| e.into_inner()) = s.clone();
    }

    fn web_local_addr(&self) -> Option<SocketAddr> {
        self.web.as_ref().and_then(|(_, w)| w.local_addr())
    }

    fn web_state(&self) -> WebState {
        self.web.as_ref().map_or(WebState::Off, |(_, w)| w.state())
    }

    fn load_airports(&mut self, id: u64) {
        let data_dir = self.paths.data_dir.clone();
        let tx = self.tx.clone();
        let r = std::thread::Builder::new()
            .name("load-airports".into())
            .spawn(move || {
                let result = as_aircraft::db::AircraftDb::open(&data_dir)
                    .and_then(|db| db.airport_get_all())
                    .map(crate::services::airport_marks)
                    .map_err(|e| format!("airports: {e}"));
                let _ = tx.send(ServiceEvent::Airports { id, result });
            });
        if let Err(e) = r {
            let _ = self.tx.send(ServiceEvent::Airports {
                id,
                result: Err(format!("airports: {e}")),
            });
        }
    }

    fn resolve_watchlist(&mut self, id: u64, items: Vec<crate::services::WatchItem>) {
        let db = self.paths.stations.clone();
        let tx = self.tx.clone();
        let r = std::thread::Builder::new()
            .name("resolve-watchlist".into())
            .spawn(move || {
                let marks = crate::services::watch_marks(&db, &items);
                let _ = tx.send(ServiceEvent::WatchMarks { id, marks });
            });
        if let Err(e) = r {
            let _ = self
                .tx
                .send(ServiceEvent::Error(format!("watchlist positions: {e}")));
        }
    }

    fn load_stations(&mut self, area: Option<GRect>) {
        let db = self.paths.stations.clone();
        let tx = self.tx.clone();
        let r = std::thread::Builder::new()
            .name("load-stations".into())
            .spawn(move || {
                let list = match db.location_get_all(area) {
                    Ok(v) => v.into_iter().map(|l| (l.call, l.loc)).collect(),
                    Err(e) => {
                        let _ = tx.send(ServiceEvent::Error(format!("station list: {e}")));
                        Vec::new()
                    }
                };
                let _ = tx.send(ServiceEvent::Stations(list));
            });
        if let Err(e) = r {
            let _ = self
                .tx
                .send(ServiceEvent::Error(format!("station list: {e}")));
            let _ = self.tx.send(ServiceEvent::Stations(Vec::new()));
        }
    }
}

impl Drop for RealServices {
    fn drop(&mut self) {
        self.stop_feed();
        self.stop_speclab();
        self.stop_background();
        self.stop_integrations();
        if let Some((_, mut w)) = self.web.take() {
            w.stop();
        }
        self.cancel_analysis();
        for (_, c) in &self.maintenance {
            c.store(true, Ordering::Relaxed);
        }
        // `PathService` joins its thread, which can take minutes during a download. Let a
        // detached thread do that; the process does not wait for it.
        if let Some(p) = self.path_service.take() {
            let _ = std::thread::Builder::new()
                .name("path-service-stop".into())
                .spawn(move || drop(p));
        }
    }
}

/// Services of an app whose data directory could not be opened: Play reports the reason.
pub struct FailedServices {
    reason: String,
    tx: Sender<ServiceEvent>,
}

impl FailedServices {
    /// Services that report `reason` and answer on `tx`.
    pub fn new(reason: impl Into<String>, tx: Sender<ServiceEvent>) -> Self {
        Self {
            reason: reason.into(),
            tx,
        }
    }
}

impl Services for FailedServices {
    fn request_path(&mut self, _req: PathRequest) {}
    fn start_feed(
        &mut self,
        _id: u64,
        _s: &Settings,
        _c: Arc<PlaneInfoCache>,
    ) -> Result<(), String> {
        Err(self.reason.clone())
    }
    fn stop_feed(&mut self) {}
    /// The tiles do not need the data directory, so the key check runs as with
    /// [`RealServices`].
    fn check_dark_tiles(&mut self, key_id: u64, provider: crate::tiles::TileProvider) {
        spawn_dark_check(&self.tx, key_id, provider);
    }
}

/// Check the key of `provider` on a worker thread ([`crate::tiles::run_dark_check`]) and answer
/// `ServiceEvent::DarkTilesChecked` for `key_id` on `tx`; Failed when the worker did not start.
fn spawn_dark_check(tx: &Sender<ServiceEvent>, key_id: u64, provider: crate::tiles::TileProvider) {
    let worker_tx = tx.clone();
    let worker = std::thread::Builder::new()
        .name("check-dark-tiles".into())
        .spawn(move || {
            // No status text here: the app tells only a refusal of the key in effect.
            let result = crate::tiles::run_dark_check(&provider);
            let _ = worker_tx.send(ServiceEvent::DarkTilesChecked { key_id, result });
        });
    if worker.is_err() {
        let _ = tx.send(ServiceEvent::DarkTilesChecked {
            key_id,
            result: crate::tiles::DarkTilesCheck::Failed,
        });
    }
}

/// Answer `seq` when its point elevation worker did not start: 0 m, the value of a lookup
/// without data, so the owning `ElevationRequests` accepts it and stops waiting.
fn answer_unstarted_point_elevation(
    tx: &Sender<ServiceEvent>,
    seq: u64,
    spawned: std::io::Result<std::thread::JoinHandle<()>>,
) {
    if spawned.is_err() {
        let _ = tx.send(ServiceEvent::PointElevation(ElevationAnswer {
            seq,
            m: 0.0,
        }));
    }
}

/// Answer Options station details request `id` without data (both fields `None`) when its
/// worker did not start, so the pending state clears.
fn answer_unstarted_options_station_details(
    tx: &Sender<ServiceEvent>,
    id: u64,
    who: Who,
    spawned: std::io::Result<std::thread::JoinHandle<()>>,
) {
    if spawned.is_err() {
        let _ = tx.send(ServiceEvent::OptionsStationDetails {
            id,
            who,
            elevation_m: None,
            obstruction: None,
        });
    }
}

/// Answer QRZ lookup `id` with a failure when its worker did not start.
fn answer_unstarted_qrz_lookup(
    tx: &Sender<ServiceEvent>,
    id: u64,
    who: Who,
    spawned: std::io::Result<std::thread::JoinHandle<()>>,
) {
    if spawned.is_err() {
        let _ = tx.send(ServiceEvent::QrzLookup {
            id,
            who,
            position: Err("Cannot look up the station: no worker thread.".into()),
        });
    }
}

/// Answer ground elevations request `id` with 0 m for both ends, the value of a lookup without
/// data, when its worker did not start.
fn answer_unstarted_track_heights(
    tx: &Sender<ServiceEvent>,
    id: u64,
    spawned: std::io::Result<std::thread::JoinHandle<()>>,
) {
    if spawned.is_err() {
        let _ = tx.send(ServiceEvent::TrackHeights {
            id,
            my_m: 0.0,
            dx_m: 0.0,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Review Minor 4: a startup whose data directory failed still answers the Transport Dark
    /// key check with the real verdict, so the key check does not stay in flight.
    #[test]
    fn failed_services_answer_the_key_check() {
        use std::io::{Read, Write};
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let _ = stream.read(&mut [0u8; 4096]);
            let mut png = std::io::Cursor::new(Vec::new());
            image::RgbaImage::new(1, 1)
                .write_to(&mut png, image::ImageFormat::Png)
                .unwrap();
            let png = png.into_inner();
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                png.len()
            );
            stream.write_all(head.as_bytes()).unwrap();
            stream.write_all(&png).unwrap();
        });
        let provider = crate::tiles::TileProvider {
            url: format!("http://127.0.0.1:{port}/{{z}}/{{x}}/{{y}}.png?apikey={{apikey}}"),
            ..crate::tiles::transport_dark(&as_settings::Secret::from("TE1STKEY"))
        };
        let (tx, rx) = std::sync::mpsc::channel();
        let mut services = FailedServices::new("data directory failed", tx);
        services.check_dark_tiles(9, provider);
        match rx.recv_timeout(Duration::from_secs(20)) {
            Ok(ServiceEvent::DarkTilesChecked { key_id, result }) => {
                assert_eq!(key_id, 9);
                assert_eq!(result, crate::tiles::DarkTilesCheck::Ok);
            }
            other => panic!("expected DarkTilesChecked for key 9, got {other:?}"),
        }
        server.join().unwrap();
    }

    #[test]
    fn point_elevation_spawn_failure_answers_the_same_seq() {
        let (tx, rx) = std::sync::mpsc::channel();
        answer_unstarted_point_elevation(&tx, 7, Err(std::io::Error::other("no thread")));
        match rx.try_recv() {
            Ok(ServiceEvent::PointElevation(a)) => {
                assert_eq!(a, ElevationAnswer { seq: 7, m: 0.0 })
            }
            other => panic!("expected PointElevation for seq 7, got {other:?}"),
        }
        assert!(rx.try_recv().is_err(), "answered once");
        // the answer clears the consumer's request
        let mut r = ElevationRequests::default();
        let seq = r.ask(50.0, 10.0, as_settings::ElevationEnabled::default(), &[]);
        answer_unstarted_point_elevation(&tx, seq, Err(std::io::Error::other("no thread")));
        let Ok(ServiceEvent::PointElevation(a)) = rx.try_recv() else {
            panic!("expected PointElevation for seq {seq}");
        };
        assert_eq!(r.accept(&a), Some(0.0));
        assert_eq!(r.accept(&a), None);
    }

    #[test]
    fn qrz_lookup_spawn_failure_answers_a_failure() {
        let (tx, rx) = std::sync::mpsc::channel();
        answer_unstarted_qrz_lookup(&tx, 3, Who::Dx, Err(std::io::Error::other("no thread")));
        match rx.try_recv() {
            Ok(ServiceEvent::QrzLookup { id, who, position }) => {
                assert_eq!((id, who), (3, Who::Dx));
                assert!(position.is_err(), "a failure, not a position");
            }
            other => panic!("expected QrzLookup for id 3, got {other:?}"),
        }
        assert!(rx.try_recv().is_err(), "answered once");
        answer_unstarted_qrz_lookup(&tx, 3, Who::Dx, Ok(std::thread::spawn(|| {})));
        assert!(rx.try_recv().is_err(), "a started worker answers itself");
    }

    #[test]
    fn options_station_details_spawn_failure_answers_without_data() {
        let (tx, rx) = std::sync::mpsc::channel();
        answer_unstarted_options_station_details(
            &tx,
            5,
            Who::My,
            Err(std::io::Error::other("no thread")),
        );
        match rx.try_recv() {
            Ok(ServiceEvent::OptionsStationDetails {
                id,
                who,
                elevation_m,
                obstruction,
            }) => {
                assert_eq!((id, who), (5, Who::My));
                assert_eq!((elevation_m, obstruction), (None, None), "no invented data");
            }
            other => panic!("expected OptionsStationDetails for id 5, got {other:?}"),
        }
        assert!(rx.try_recv().is_err(), "answered once");
        answer_unstarted_options_station_details(&tx, 5, Who::My, Ok(std::thread::spawn(|| {})));
        assert!(rx.try_recv().is_err(), "a started worker answers itself");
    }

    #[test]
    fn ground_elevations_spawn_failure_answers_zero() {
        let (tx, rx) = std::sync::mpsc::channel();
        answer_unstarted_track_heights(&tx, 4, Err(std::io::Error::other("no thread")));
        match rx.try_recv() {
            Ok(ServiceEvent::TrackHeights { id, my_m, dx_m }) => {
                assert_eq!((id, my_m, dx_m), (4, 0.0, 0.0))
            }
            other => panic!("expected TrackHeights for id 4, got {other:?}"),
        }
        assert!(rx.try_recv().is_err(), "answered once");
        answer_unstarted_track_heights(&tx, 4, Ok(std::thread::spawn(|| {})));
        assert!(rx.try_recv().is_err(), "a started worker answers itself");
    }

    #[test]
    fn point_elevation_started_worker_adds_no_answer() {
        let (tx, rx) = std::sync::mpsc::channel();
        let started = std::thread::spawn(|| {});
        answer_unstarted_point_elevation(&tx, 7, Ok(started));
        assert!(
            rx.try_recv().is_err(),
            "the worker answers, not the spawn check"
        );
    }
}
