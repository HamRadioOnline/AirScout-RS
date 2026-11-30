//! The eframe app shell.

use super::*;
use crate::ui::dialogs::splash::Splash;
use eframe::egui::{self, Color32, ColorImage};
use std::sync::mpsc::TryRecvError;

pub struct AirScoutApp {
    pub state: AppState,
    pub maps: crate::ui::Maps,
    rx: Receiver<ServiceEvent>,
    map_capture: Option<Receiver<Arc<ColorImage>>>,
}

impl AirScoutApp {
    /// Load the settings, open the data directory, wire the services.
    pub fn new(settings_path: PathBuf, data_dir: &Path) -> Self {
        let (settings, settings_error) = load_settings(&settings_path);
        let mut app = Self::with_settings(settings, settings_error, settings_path, data_dir);
        // the splash shows first; a normal start waits for its fade (`MapDlg.cs:1713-1724`)
        app.state.splash = Some(Splash::new());
        app.state.startup();
        app
    }

    /// The shell around `state` with fake services and a test channel: no data directory, no
    /// tile store, no capture. Test seam for the frame gate ([`Self::frame`]).
    #[doc(hidden)]
    pub fn for_test(state: AppState, rx: Receiver<ServiceEvent>) -> Self {
        Self {
            state,
            maps: crate::ui::Maps::new(),
            rx,
            map_capture: None,
        }
    }

    pub fn with_settings(
        settings: Settings,
        settings_error: Option<String>,
        settings_path: PathBuf,
        data_dir: &Path,
    ) -> Self {
        let (tx, rx) = std::sync::mpsc::channel();
        let (services, open_error): (Box<dyn Services>, Option<String>) = match open_data(data_dir)
        {
            Ok(paths) => (Box::new(RealServices::new(paths, tx)), None),
            Err(e) => {
                let msg = format!("data directory {}: {e}", data_dir.display());
                (Box::new(FailedServices(msg.clone())), Some(msg))
            }
        };
        let mut state = AppState::new(
            settings,
            settings_error,
            services,
            Arc::new(PlaneInfoCache::new()),
        );
        if let Some(e) = open_error {
            state.status = e;
        }
        let (beeper, note) = crate::sound::default_beeper();
        state.set_beeper(beeper);
        if let Some(n) = note {
            state.status = n;
        }
        state.settings_path = Some(settings_path.clone());
        // The one switch of the main map, the Spectrum map and the dialog maps.
        state
            .tile_policy
            .set_http_cache(Some(crate::tiles::tiles_cache_dir(data_dir)));
        state.data_dir = Some(data_dir.to_path_buf());
        // Without the store the map loads every tile over HTTP, as before.
        let (map_store, store_error) = crate::tiles::open_store(data_dir);
        state.map_store = map_store;
        if let Some(msg) = store_error {
            state.status = if state.status.is_empty() {
                msg
            } else {
                format!("{}; {msg}", state.status)
            };
        }
        Self {
            state,
            maps: crate::ui::Maps::new(),
            rx,
            map_capture: None,
        }
    }

    /// Window geometry for the next start, if saved.
    pub fn window_geometry(&self) -> (Option<[f32; 2]>, Option<[f32; 2]>) {
        let g = &self.state.settings.gui;
        (g.window_size, g.window_pos)
    }

    fn request_map_capture(&mut self, ctx: &egui::Context) {
        if !self.state.map_save_pending || self.map_capture.is_some() {
            return;
        }
        let (send, image) = std::sync::mpsc::channel();
        self.map_capture = Some(image);
        let repaint = ctx.clone();
        ctx.request_screenshot(move |image| {
            let _ = send.send(image);
            repaint.request_repaint();
        });
    }

    fn finish_map_capture(&mut self) {
        let Some(capture) = &self.map_capture else {
            return;
        };
        match capture.try_recv() {
            Ok(image) => {
                let _ = self.state.save_map_image(&image, Utc::now());
            }
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => {
                self.state.status = "Map save failed: screenshot capture failed".into();
            }
        }
        self.state.map_save_pending = false;
        self.map_capture = None;
    }
}

impl AirScoutApp {
    /// One frame of the window: the splash alone while it fades in, then the wizard or the main
    /// window (with the splash on top for one frame on a normal start).
    #[doc(hidden)]
    pub fn frame(&mut self, ui: &mut eframe::egui::Ui) {
        let ctx = ui.ctx().clone();
        let now = ui.input(|i| i.time);
        if self.state.splash_phase(now) == SplashPhase::Alone {
            // nothing else yet: no events, ticks or map (the C# loads once it is opaque)
            egui::CentralPanel::default().show(ui, |_| {});
            if let Some(splash) = self.state.splash.as_mut() {
                splash.show(&ctx);
            }
            ctx.request_repaint_after(Duration::from_millis(20));
            return;
        }
        self.window(ui);
        // `OnTop`: the main window loaded under the splash; the next frame drops it
        if let Some(splash) = self.state.splash.as_mut() {
            splash.show(&ctx);
            ctx.request_repaint();
        }
    }

    /// The wizard or the main window.
    fn window(&mut self, ui: &mut eframe::egui::Ui) {
        let ctx = ui.ctx().clone();
        if self.state.wizard.is_some() {
            // Only the wizard is drawn: no main map, no ticks. The wizard's own jobs run and
            // answer; every other event waits for the end of the wizard (`deliver`).
            use crate::ui::dialogs::wizard::WizardAction;
            if std::mem::take(&mut self.state.wizard_title_pending) {
                ctx.send_viewport_cmd(eframe::egui::ViewportCommand::Title(
                    crate::ui::dialogs::wizard::wizard_title(),
                ));
            }
            let action = match self.state.wizard.as_mut() {
                Some(w) => w.show_with(
                    ui,
                    self.state.map_store.as_ref(),
                    self.state.tile_policy.provider_override(),
                ),
                None => WizardAction::None,
            };
            if self.state.wizard_requests() {
                // the looked-up position recentres the user page map on the next frame
                ctx.request_repaint();
            }
            while let Ok(e) = self.rx.try_recv() {
                self.state.deliver(e);
            }
            // a catalogue that still loads shows its progress
            let pending = self
                .state
                .wizard
                .as_ref()
                .is_some_and(|w| w.coverage_pending.is_some());
            match action {
                WizardAction::None => {}
                WizardAction::Finish => {
                    self.state.finish_wizard();
                    // the `run_native` title (`main.rs`)
                    ctx.send_viewport_cmd(eframe::egui::ViewportCommand::Title(
                        "AirScout-RS".into(),
                    ));
                }
                WizardAction::Cancel => {
                    self.state.cancel_wizard();
                    ctx.send_viewport_cmd(eframe::egui::ViewportCommand::Close);
                }
            }
            if pending {
                ctx.request_repaint_after(Duration::from_millis(50));
            }
            ctx.request_repaint_after(Duration::from_millis(250));
            return;
        }
        // the events kept while the wizard was open come first
        self.state.flush_deferred();
        while let Ok(e) = self.rx.try_recv() {
            self.state.deliver(e);
        }
        let now = Instant::now();
        self.state.poll_news(now);
        if self.state.tick_due(now) {
            let cache = self.state.cache.clone();
            self.state.on_tick(Utc::now(), &cache);
        }
        self.state.track_sync();
        if std::mem::take(&mut self.state.alarm_focus) {
            ctx.send_viewport_cmd(eframe::egui::ViewportCommand::Focus);
        }
        self.finish_map_capture();
        self.state.sync_tile_policy();
        crate::ui::show(ui, &mut self.state, &mut self.maps);
        self.request_map_capture(&ctx);
        self.state.sync_my();
        self.state.sync_map_layers();
        self.state.sync_integrations();
        if self.state.settings.track.activate {
            // display only: the Track worker steps on its own clock, also while the window is
            // minimised; this repaint shows its values once a second
            ctx.request_repaint_after(Duration::from_secs(1));
        }

        ctx.input(|i| {
            let vp = i.viewport();
            let g = &mut self.state.settings.gui;
            if let Some(r) = vp.inner_rect {
                g.window_size = Some([r.width(), r.height()]);
            }
            if let Some(r) = vp.outer_rect {
                g.window_pos = Some([r.min.x, r.min.y]);
            }
        });
        // The services cannot wake the UI: poll their events a few times per second.
        ctx.request_repaint_after(Duration::from_millis(250));
    }
}

impl eframe::App for AirScoutApp {
    fn ui(&mut self, ui: &mut eframe::egui::Ui, _frame: &mut eframe::Frame) {
        self.frame(ui);
    }

    fn on_exit(&mut self) {
        self.state.on_exit();
    }
}

/// What a frame draws while the splash shows ([`AppState::splash_phase`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SplashPhase {
    /// The splash fades in: only the splash is drawn; no events, ticks or map.
    Alone,
    /// The splash faded in on a normal start: the services started and the main window draws
    /// with the splash on top, for this one frame ("Loading Map...", `MapDlg.cs:1746`).
    OnTop,
    /// No splash: the wizard or the main window draws.
    Gone,
}

impl AppState {
    /// Advance the splash to `now` and say what this frame draws. The deferred start of a normal
    /// start runs when the splash faded in (`MapDlg_Load`, `MapDlg.cs:1720-1724`) or was hidden
    /// by a click or its close timer (Decision 6); on a first run the splash closes before the
    /// wizard (`MapDlg.cs:1849-1851`), after one `OnTop` frame on a normal start
    /// (`FinishStartup`, `MapDlg.cs:2093-2097`).
    pub fn splash_phase(&mut self, now: f64) -> SplashPhase {
        let Some(splash) = self.splash.as_mut() else {
            // a pending start is never lost
            self.start_pending();
            return SplashPhase::Gone;
        };
        splash.tick(now);
        if splash.hidden() {
            self.splash = None;
            self.start_pending();
            return SplashPhase::Gone;
        }
        if !splash.faded_in() {
            return SplashPhase::Alone;
        }
        if self.wizard.is_some() {
            // the services wait for Finish
            self.splash = None;
            return SplashPhase::Gone;
        }
        if splash.take_on_top() {
            splash.set_status("Loading Map...", Color32::WHITE);
            self.start_pending();
            return SplashPhase::OnTop;
        }
        self.splash = None;
        SplashPhase::Gone
    }
}

/// The window root: with `--clean` the cleanup dialog comes first, and the app (which opens the
/// databases) is built only after the dialog ended with "Continue" (`MapDlg.cs:632-646`).
pub struct RootApp {
    cleanup: Option<crate::cleanup::CleanupDlg>,
    app: Option<AirScoutApp>,
    settings_path: PathBuf,
    data_dir: PathBuf,
}

impl RootApp {
    pub fn new(app: AirScoutApp) -> Self {
        Self {
            cleanup: None,
            app: Some(app),
            settings_path: PathBuf::new(),
            data_dir: PathBuf::new(),
        }
    }

    /// Show the cleanup dialog first; no database is opened until it ends.
    pub fn with_cleanup(settings_path: PathBuf, data_dir: PathBuf) -> Self {
        Self {
            cleanup: Some(crate::cleanup::CleanupDlg::new(
                settings_path.clone(),
                data_dir.clone(),
            )),
            app: None,
            settings_path,
            data_dir,
        }
    }
}

impl RootApp {
    /// One frame of the window root: the cleanup dialog while it shows, else the app. Returns
    /// how the cleanup dialog ended in this frame (`None` while it shows, and once the app
    /// draws). [`eframe::App::ui`] exits on `Abort`; this does not, so a test can draw the
    /// startup path.
    #[doc(hidden)]
    pub fn frame(&mut self, ui: &mut eframe::egui::Ui) -> Option<crate::cleanup::CleanupOutcome> {
        use crate::cleanup::CleanupOutcome;
        if let Some(dlg) = self.cleanup.as_mut() {
            let ctx = ui.ctx().clone();
            if ctx.input(|i| i.viewport().close_requested()) {
                if dlg.busy() {
                    // never leave a half-done delete: keep the window until it ends
                    ctx.send_viewport_cmd(eframe::egui::ViewportCommand::CancelClose);
                } else {
                    dlg.close();
                }
            }
            crate::ui::dialogs::cleanup::show(&ctx, dlg);
            match dlg.outcome {
                // C# `Abort`: the caller exits at once, nothing was deleted by this action.
                Some(CleanupOutcome::Abort) => return Some(CleanupOutcome::Abort),
                Some(CleanupOutcome::Proceed) => {
                    self.cleanup = None;
                    let app = AirScoutApp::new(self.settings_path.clone(), &self.data_dir);
                    let size = app.window_geometry().0.unwrap_or([1280.0, 800.0]);
                    ctx.send_viewport_cmd(eframe::egui::ViewportCommand::InnerSize(size.into()));
                    self.app = Some(app);
                    return Some(CleanupOutcome::Proceed);
                }
                None => return None,
            }
        }
        if let Some(app) = self.app.as_mut() {
            app.frame(ui);
        }
        None
    }
}

impl eframe::App for RootApp {
    fn ui(&mut self, ui: &mut eframe::egui::Ui, _frame: &mut eframe::Frame) {
        if self.frame(ui) == Some(crate::cleanup::CleanupOutcome::Abort) {
            // C# `Abort`: exit immediately, nothing was deleted by this action.
            std::process::exit(-1);
        }
    }

    fn on_exit(&mut self) {
        if let Some(app) = self.app.as_mut() {
            app.on_exit();
        }
    }
}
