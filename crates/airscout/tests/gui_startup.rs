//! The first frame of the production start ([`AirScoutApp::start`]): no splash screen (D-050),
//! the wizard on a first run, else the main window with the services already started.

use airscout::app::{AirScoutApp, AppState, Services};
use airscout::services::{PathRequest, ServiceEvent};
use airscout::ui::forms::trace::{self, Entry};
use as_aircraft::PlaneInfoCache;
use as_settings::Settings;
use eframe::egui::vec2;
use egui_kittest::Harness;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::mpsc::Sender;
use std::sync::Arc;

#[derive(Default)]
struct Log {
    bg_starts: usize,
    integration_starts: usize,
}

/// Fake services that count the background and integration starts.
#[derive(Clone, Default)]
struct Rec(Rc<RefCell<Log>>);

impl Services for Rec {
    fn request_path(&mut self, _req: PathRequest) {}
    fn start_feed(&mut self, _: u64, _: &Settings, _: Arc<PlaneInfoCache>) -> Result<(), String> {
        Ok(())
    }
    fn stop_feed(&mut self) {}
    fn start_background(&mut self, _: &Settings, _: u64) {
        self.0.borrow_mut().bg_starts += 1;
    }
    fn start_integrations(&mut self, _: &Settings, _: u64, _: Arc<PlaneInfoCache>) {
        self.0.borrow_mut().integration_starts += 1;
    }
}

impl Rec {
    fn starts(&self) -> (usize, usize) {
        let l = self.0.borrow();
        (l.bg_starts, l.integration_starts)
    }
}

/// A normal start: first run done, My TE1ST and DX TE2ST.
fn normal() -> Settings {
    Settings {
        first_run: false,
        my_call: "TE1ST".into(),
        dx_call: "TE2ST".into(),
        ..Settings::default()
    }
}

/// The production startup on fake services and a test channel, offline mode stored, and a
/// harness that records the trace of each frame.
fn start(
    settings: Settings,
    rec: &Rec,
) -> (
    Harness<'static, AirScoutApp>,
    Sender<ServiceEvent>,
    Rc<RefCell<Vec<Entry>>>,
) {
    let mut state = AppState::new(
        Settings {
            time: as_settings::TimeSettings {
                online: false,
                ..settings.time.clone()
            },
            ..settings
        },
        None,
        Box::new(rec.clone()),
        Arc::new(PlaneInfoCache::new()),
    );
    state.set_my_loc_text("JO50AA");
    state.set_dx_loc_text("JO60AA");
    let (tx, rx) = std::sync::mpsc::channel();
    let app = AirScoutApp::for_test(state, rx).start();
    let traced = Rc::new(RefCell::new(Vec::new()));
    let sink = traced.clone();
    let h = Harness::builder()
        .with_size(vec2(1366.0, 768.0))
        .with_step_dt(0.01)
        .build_ui_state(
            move |ui, app: &mut AirScoutApp| {
                trace::enable(ui.ctx());
                app.frame(ui);
                *sink.borrow_mut() = trace::take(ui.ctx());
            },
            app,
        );
    (h, tx, traced)
}

/// `pb_Main` is the only control of the C# `Splash` (`Splash.json`).
fn assert_no_splash(trace: &[Entry]) {
    assert!(!trace.is_empty(), "the frame recorded nothing");
    assert!(
        trace.iter().all(|e| e.name != "pb_Main"),
        "the Splash window is drawn: {trace:#?}"
    );
}

#[test]
fn normal_start_shows_the_main_window_first() {
    let rec = Rec::default();
    let (mut h, tx, traced) = start(normal(), &rec);
    // `MapDlg_Load` work: online mode on every start, the services started before any frame
    assert!(h.state().state.settings.time.online);
    assert_eq!(rec.starts(), (1, 1));
    tx.send(ServiceEvent::Status("x".into())).unwrap();
    h.step();
    assert_no_splash(&traced.borrow());
    assert!(h.state().state.wizard.is_none());
    // the main window ran in the first frame: it handled the waiting event and drew
    assert_eq!(h.state().state.status, "x");
    assert!(traced.borrow().iter().any(|e| e.name == "sc_Main"));
    // later frames start nothing again
    for _ in 0..300 {
        h.step();
    }
    assert_no_splash(&traced.borrow());
    assert_eq!(rec.starts(), (1, 1));
}

#[test]
fn first_run_shows_the_wizard_first() {
    let rec = Rec::default();
    let (mut h, _tx, traced) = start(Settings::default(), &rec);
    assert!(h.state().state.settings.time.online);
    h.step();
    assert_no_splash(&traced.borrow());
    assert!(h.state().state.wizard.is_some());
    assert!(traced.borrow().iter().any(|e| e.name == "sw_FirstRun"));
    // the services wait for Finish
    assert_eq!(rec.starts(), (0, 0));
}

#[test]
fn splash_window_is_not_ported() {
    // the frozen `Splash.json` stays; its one row is `not ported` in the gap inventory
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/gui-reference/gaps.md");
    let body = std::fs::read_to_string(path).expect("gaps.md");
    let row = body
        .lines()
        .skip_while(|l| *l != "## Splash")
        .find(|l| l.starts_with("| pb_Main "))
        .expect("the pb_Main row of Splash");
    assert_eq!(
        row.split('|').nth(5).map(str::trim),
        Some("not ported: no splash"),
        "{row}"
    );
}
