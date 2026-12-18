//! The eframe app shell.

use super::*;
use eframe::egui::{self, ColorImage};
use std::sync::mpsc::TryRecvError;

pub struct AirScoutApp {
    pub state: AppState,
    pub maps: crate::ui::Maps,
    rx: Receiver<ServiceEvent>,
    map_capture: Option<Receiver<Arc<ColorImage>>>,
    theme: AppliedTheme,
}

/// The egui theme preference of a stored theme.
pub fn theme_preference(t: Theme) -> egui::ThemePreference {
    match t {
        Theme::System => egui::ThemePreference::System,
        Theme::Light => egui::ThemePreference::Light,
        Theme::Dark => egui::ThemePreference::Dark,
    }
}

/// The vertical item spacing the dialogs were laid out with. egui 0.38 raised its default from 3
/// to 4, which pushes rows of the fixed-size forms out of their groups and combo popups.
pub const ITEM_SPACING_Y: f32 = 3.0;

/// The table cell margin that gives the egui_extras 0.37 geometry back: 0.38 puts a margin round
/// every cell where 0.37 left the item spacing between cells (8 between columns, 3 between
/// rows, nothing after the last row). With `edge_margin(false)` on the tables, the first
/// column and the first row start at the table edge, as before.
pub const TABLE_CELL_MARGIN: egui::Margin = egui::Margin {
    left: 4,
    right: 4,
    top: 3,
    bottom: 0,
};

/// Keep the layout the dialogs were built for in the light and the dark style:
/// [`ITEM_SPACING_Y`], [`TABLE_CELL_MARGIN`] and unstriped tables (egui 0.38 stripes tables by
/// default; the ones that want stripes ask for them). Test harnesses that draw the UI without
/// the shell call this too, so they lay out as the app does.
pub fn pin_layout(ctx: &egui::Context) {
    ctx.all_styles_mut(|s| {
        s.spacing.item_spacing.y = ITEM_SPACING_Y;
        s.visuals.table.striped = false;
        s.visuals.table.cell_margin = TABLE_CELL_MARGIN;
    });
}

/// The theme last given to egui, so a frame sets it only when the setting changed.
#[derive(Default)]
struct AppliedTheme(Option<Theme>);

impl AppliedTheme {
    fn apply(&mut self, ctx: &egui::Context, theme: Theme) {
        if self.0 != Some(theme) {
            ctx.set_theme(theme_preference(theme));
            pin_layout(ctx);
            self.0 = Some(theme);
        }
    }
}

impl AirScoutApp {
    /// Load the settings, open the data directory, wire the services.
    pub fn new(settings_path: PathBuf, data_dir: &Path) -> Self {
        let (settings, settings_error) = load_settings(&settings_path);
        Self::with_settings(settings, settings_error, settings_path, data_dir).start()
    }

    /// The startup of [`Self::new`] on a built shell: no splash screen (D-050), the wizard or
    /// the services at once. Test seam for the first frame.
    #[doc(hidden)]
    pub fn start(mut self) -> Self {
        self.state.startup();
        self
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
            theme: AppliedTheme::default(),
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
                (Box::new(FailedServices::new(msg.clone(), tx)), Some(msg))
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
        // Release builds carry a Thunderforest key for the dark map; others have none.
        state
            .tile_policy
            .set_builtin_key(crate::tiles::builtin_key());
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
            theme: AppliedTheme::default(),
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
    /// One frame of the window: the wizard or the main window.
    #[doc(hidden)]
    pub fn frame(&mut self, ui: &mut eframe::egui::Ui) {
        self.frame_with_ui(ui, crate::ui::show);
    }

    /// Alternate layouts share the wizard, service events, map capture and tick loop.
    pub fn frame_with_ui(
        &mut self,
        ui: &mut egui::Ui,
        draw: impl FnOnce(&mut egui::Ui, &mut AppState, &mut crate::ui::Maps),
    ) {
        let ctx = ui.ctx().clone();
        // The stored theme; a change shows from the next pass on.
        self.theme.apply(&ctx, self.state.settings.gui.theme);
        if self.state.wizard.is_some() {
            // Only the wizard is drawn: no main map, no ticks. The wizard's own jobs run and
            // answer; every other event waits for the end of the wizard (`deliver`).
            use crate::ui::dialogs::wizard::WizardAction;
            if std::mem::take(&mut self.state.wizard_title_pending) {
                ctx.send_viewport_cmd(eframe::egui::ViewportCommand::Title(
                    crate::ui::dialogs::wizard::wizard_title(),
                ));
            }
            // The wizard maps load missing tiles like the main map (D-046).
            let tiles = self.state.map_tiles();
            let action = match self.state.wizard.as_mut() {
                Some(w) => w.show_with(ui, tiles),
                None => WizardAction::None,
            };
            // after drawing: only a dark wizard map drawn in this pass asks for a key check
            self.state.poll_dark_tiles(Instant::now());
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
        draw(ui, &mut self.state, &mut self.maps);
        // after drawing: only a dark map drawn in this pass asks for a key check
        self.state.poll_dark_tiles(now);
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

/// The colour the window is cleared with each frame: the panel colour of the active theme.
/// eframe's default is a near-black that shows wherever no panel paints its own fill, which
/// looks broken in the light theme (Windows in light mode).
pub fn window_background(visuals: &eframe::egui::Visuals) -> [f32; 4] {
    visuals.panel_fill.to_normalized_gamma_f32()
}

impl eframe::App for AirScoutApp {
    fn ui(&mut self, ui: &mut eframe::egui::Ui, _frame: &mut eframe::Frame) {
        self.frame(ui);
    }

    fn clear_color(&self, visuals: &eframe::egui::Visuals) -> [f32; 4] {
        window_background(visuals)
    }

    fn on_exit(&mut self) {
        self.state.on_exit();
    }
}

/// The window root: with `--clean` the cleanup dialog comes first, and the app (which opens the
/// databases) is built only after the dialog ended with "Continue" (`MapDlg.cs:632-646`).
pub struct RootApp {
    cleanup: Option<crate::cleanup::CleanupDlg>,
    app: Option<AirScoutApp>,
    glass: Option<crate::ui::glass::GlassDesktop>,
    settings_path: PathBuf,
    data_dir: PathBuf,
    /// The stored theme, read for the cleanup dialog before the app exists.
    cleanup_theme: Theme,
    theme: AppliedTheme,
}

impl RootApp {
    pub fn new(app: AirScoutApp) -> Self {
        Self {
            cleanup: None,
            app: Some(app),
            glass: None,
            settings_path: PathBuf::new(),
            data_dir: PathBuf::new(),
            cleanup_theme: Theme::System,
            theme: AppliedTheme::default(),
        }
    }

    /// Show the cleanup dialog first; no database is opened until it ends.
    pub fn with_cleanup(settings_path: PathBuf, data_dir: PathBuf) -> Self {
        // Read only: a broken file gives the default theme and is left to the app.
        let cleanup_theme = load_settings(&settings_path).0.gui.theme;
        Self {
            cleanup: Some(crate::cleanup::CleanupDlg::new(
                settings_path.clone(),
                data_dir.clone(),
            )),
            app: None,
            glass: None,
            settings_path,
            data_dir,
            cleanup_theme,
            theme: AppliedTheme::default(),
        }
    }

    /// Attach the Classic / Liquid Glass appearance controller (from `eframe`'s `CreationContext`).
    pub fn with_glass(mut self, glass: crate::ui::glass::GlassDesktop) -> Self {
        self.glass = Some(glass);
        self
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
            self.theme.apply(&ctx, self.cleanup_theme);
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
            if let Some(glass) = self.glass.as_mut() {
                app.frame_with_ui(ui, |ui, state, maps| glass.show(ui, state, maps));
            } else {
                app.frame(ui);
            }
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

    fn clear_color(&self, visuals: &eframe::egui::Visuals) -> [f32; 4] {
        if self
            .glass
            .as_ref()
            .is_some_and(crate::ui::glass::GlassDesktop::is_glass)
            && self.cleanup.is_none()
            && self
                .app
                .as_ref()
                .is_none_or(|app| app.state.wizard.is_none())
        {
            as_glass::style::CANVAS.to_normalized_gamma_f32()
        } else {
            window_background(visuals)
        }
    }

    fn on_exit(&mut self) {
        if let Some(app) = self.app.as_mut() {
            app.on_exit();
        }
    }
}

#[cfg(test)]
mod background_tests {
    use super::window_background;
    use eframe::egui::Visuals;

    /// Where no panel paints its own fill (the frame of the main window), the window shows the
    /// panel colour of the active theme, not eframe's near-black default.
    #[test]
    fn window_background_is_the_panel_fill_of_the_theme() {
        for visuals in [Visuals::light(), Visuals::dark()] {
            assert_eq!(
                window_background(&visuals),
                visuals.panel_fill.to_normalized_gamma_f32()
            );
        }
        let light = window_background(&Visuals::light());
        assert!(light[..3].iter().all(|&c| c > 0.9), "{light:?}");
        assert_eq!(light[3], 1.0);
    }
}
