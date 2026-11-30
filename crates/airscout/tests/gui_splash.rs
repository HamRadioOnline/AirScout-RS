//! Splash fidelity and the startup gate: the splash against `Splash.json`, its fade-in, click and
//! close timer, and that the main window, its events and the services wait for the fade, as
//! `MapDlg_Load` waits until the splash is opaque (`MapDlg.cs:1713-1724`).

mod gui_ref;

use airscout::app::{AirScoutApp, AppState, Services, SplashPhase};
use airscout::services::{PathRequest, ServiceEvent};
use airscout::ui::dialogs::splash::{Splash, SplashTexts};
use airscout::ui::forms::trace::{self, Entry, Kind};
use as_aircraft::PlaneInfoCache;
use as_settings::Settings;
use eframe::egui::{self, pos2, vec2, Color32, Rect};
use egui_kittest::Harness;
use gui_ref::fidelity::assert_window;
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
    fn bg(&self) -> usize {
        self.0.borrow().bg_starts
    }
    fn integrations(&self) -> usize {
        self.0.borrow().integration_starts
    }
}

/// A first run: the default settings.
fn first_run() -> Settings {
    Settings::default()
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

fn app(settings: Settings, rec: &Rec) -> AppState {
    AppState::new(
        settings,
        None,
        Box::new(rec.clone()),
        Arc::new(PlaneInfoCache::new()),
    )
}

/// `AirScoutApp::new` after `with_settings`: the splash, then the startup.
fn with_splash(settings: Settings, rec: &Rec) -> AppState {
    let mut s = app(settings, rec);
    s.splash = Some(Splash::new());
    s.startup();
    s
}

/// A harness that ticks and shows `splash` alone, as the `Alone` frames do.
fn splash_harness(size: egui::Vec2) -> Harness<'static, Splash> {
    Harness::builder()
        .with_size(size)
        .with_step_dt(0.01)
        .build_ui_state(
            |ui, s: &mut Splash| {
                trace::enable(ui.ctx());
                let now = ui.input(|i| i.time);
                s.tick(now);
                s.show(ui.ctx());
            },
            Splash::new(),
        )
}

/// Queue a left click at `pos`: one `step` runs a frame for the move, the press and the release.
fn click_at<S>(h: &Harness<'_, S>, pos: egui::Pos2) {
    h.hover_at(pos);
    h.drag_at(pos);
    h.event(egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: egui::Modifiers::NONE,
    });
}

fn window_entry(trace: &[Entry]) -> &Entry {
    let windows: Vec<_> = trace.iter().filter(|e| e.name == "$this").collect();
    assert_eq!(windows.len(), 1, "one window entry: {trace:#?}");
    windows[0]
}

#[test]
fn splash_matches_reference() {
    for size in [vec2(1366.0, 768.0), vec2(900.0, 600.0)] {
        let mut h = splash_harness(size);
        h.step();
        trace::take(&h.ctx);
        h.step();
        let trace = trace::take(&h.ctx);
        assert_window("Splash", &trace);
        // `assert_window` alone passes on an empty trace (`PictureBox` is not a checked kind,
        // `pb_Main` has no text and `Dock::Fill` is not a checked dock side)
        let window = window_entry(&trace);
        assert_eq!(window.kind, Kind::Container);
        assert_eq!(window.rect.size(), vec2(522.0, 394.0), "at {size:?}");
        // centred in the window
        let centre = Rect::from_min_size(egui::Pos2::ZERO, size).center();
        assert!(
            (window.rect.center() - centre).length() <= 1.0,
            "at {size:?}"
        );
        let pb: Vec<_> = trace.iter().filter(|e| e.name == "pb_Main").collect();
        assert_eq!(pb.len(), 1, "one pb_Main: {trace:#?}");
        assert_eq!(pb[0].kind, Kind::Container);
        assert!(pb[0].path.is_empty(), "pb_Main path: {:?}", pb[0].path);
        assert_eq!(pb[0].rect, window.rect);
        // the painted texts are not Designer controls
        assert_eq!(trace.len(), 2, "{trace:#?}");
    }
}

#[test]
fn splash_layout_matches_csharp() {
    let client = Rect::from_min_size(pos2(100.0, 50.0), Splash::SIZE);
    assert_eq!(Splash::SIZE, vec2(522.0, 394.0));
    let l = Splash::layout(client);
    // `Splash.cs:115-116`
    assert_eq!(l.shadow, pos2(240.0, 60.0));
    assert_eq!(l.version, pos2(238.0, 58.0));
    // `Splash.cs:52-54`: (84, Height - 20), 350×14
    assert_eq!(
        l.status,
        Rect::from_min_size(pos2(184.0, 50.0 + 374.0), vec2(350.0, 14.0))
    );
}

/// The render settings of the fit checks (as in `gui_firstrunwizard.rs`).
const RENDER_SETTINGS: [(egui::Vec2, f32); 3] = [
    (egui::vec2(1366.0, 768.0), 1.0),
    (egui::vec2(900.0, 600.0), 1.0),
    (egui::vec2(900.0, 600.0), 2.0),
];

/// The painted text rects of a splash showing "Loading Map...", laid out with the real fonts.
fn painted_texts(size: egui::Vec2, ppp: f32) -> (Rect, SplashTexts) {
    let mut splash = Splash::new();
    splash.set_status("Loading Map...", Color32::WHITE);
    let client = Rect::from_min_size(pos2(10.0, 20.0), Splash::SIZE);
    let mut h = Harness::builder()
        .with_size(size)
        .with_pixels_per_point(ppp)
        .build_ui_state(
            |ui, s: &mut (Splash, Option<SplashTexts>)| {
                s.1 = Some(s.0.texts(ui, client));
            },
            (splash, None),
        );
    h.step();
    (client, h.state().1.expect("texts laid out"))
}

/// The two rects share an area (touching edges do not count).
fn overlap(a: Rect, b: Rect) -> bool {
    a.intersect(b).is_positive()
}

/// The painted texts fit the 522×394 client and do not overlap (the render review stays an
/// owner item: the harness has no pixel renderer).
#[test]
fn splash_texts_fit() {
    for (size, ppp) in RENDER_SETTINGS {
        let at = format!("{size:?} ppp {ppp}");
        let (client, t) = painted_texts(size, ppp);
        let status_label = Splash::layout(client).status;
        let status = t.status.expect("status text painted");
        let mut all = vec![t.shadow, t.version, status];
        all.extend(t.lettering);
        for r in all {
            assert!(client.contains_rect(r), "{r:?} outside {client:?} at {at}");
        }
        for (i, a) in t.lettering.iter().enumerate() {
            assert!(a.width() > 0.0 && a.height() > 0.0, "line {i} at {at}");
            for b in &t.lettering[i + 1..] {
                assert!(!overlap(*a, *b), "lettering {a:?} / {b:?} at {at}");
            }
            for r in [status_label, status] {
                assert!(!overlap(*a, r), "lettering {a:?} / status {r:?} at {at}");
            }
            for v in [t.shadow, t.version] {
                assert!(!overlap(*a, v), "lettering {a:?} / version {v:?} at {at}");
            }
        }
        // top to bottom: "AIRSCOUT", the subtitle, the copyright, then the status
        assert!(t.lettering[0].max.y <= t.lettering[1].min.y, "at {at}");
        assert!(t.lettering[1].max.y <= t.lettering[2].min.y, "at {at}");
        // the version and the status keep their C# anchors
        let l = Splash::layout(client);
        assert_eq!(t.shadow.min, l.shadow, "at {at}");
        assert_eq!(t.version.min, l.version, "at {at}");
        assert!(status_label.contains(status.center()), "at {at}");
    }
}

#[test]
fn new_splash_is_transparent_with_an_empty_white_status() {
    let s = Splash::new();
    assert_eq!(s.opacity(), 0.0);
    assert!(!s.faded_in());
    assert!(!s.hidden());
    assert_eq!(s.status(), ("", Color32::WHITE));
}

#[test]
fn set_status_keeps_text_and_colour() {
    let mut s = Splash::new();
    s.set_status("Loading Map...", Color32::YELLOW);
    assert_eq!(s.status(), ("Loading Map...", Color32::YELLOW));
}

#[test]
fn fades_in_over_two_seconds() {
    let mut s = Splash::new();
    // the first tick starts the clock, whatever the time
    s.tick(10.0);
    assert_eq!(s.opacity(), 0.0);
    s.tick(11.0);
    assert!((s.opacity() - 0.5).abs() <= 0.01, "{}", s.opacity());
    assert!(!s.faded_in());
    s.tick(12.0);
    assert!(s.faded_in());
    assert_eq!(s.opacity(), 1.0);
    s.tick(13.0);
    assert_eq!(s.opacity(), 1.0);
    assert!(!s.hidden());
}

#[test]
fn click_hides_splash() {
    let size = vec2(900.0, 600.0);
    let mut h = splash_harness(size);
    assert!(!h.state().hidden());
    click_at(&h, pos2(450.0, 300.0));
    h.step();
    assert!(h.state().hidden());
}

#[test]
fn click_outside_keeps_splash() {
    let mut h = splash_harness(vec2(900.0, 600.0));
    click_at(&h, pos2(10.0, 10.0));
    h.step();
    assert!(!h.state().hidden());
}

#[test]
fn closes_after_sixty_seconds() {
    let mut s = Splash::new();
    s.tick(0.0);
    s.tick(59.9);
    assert!(!s.hidden());
    s.tick(60.0);
    assert!(s.hidden());
}

#[test]
fn first_run_drops_splash_before_wizard() {
    let rec = Rec::default();
    let mut s = with_splash(first_run(), &rec);
    assert!(s.wizard.is_some());
    assert_eq!(s.splash_phase(0.0), SplashPhase::Alone);
    assert!(s.splash.is_some());
    assert_eq!(s.splash_phase(2.0), SplashPhase::Gone);
    assert!(s.splash.is_none());
    assert!(s.wizard.is_some());
    assert_eq!(rec.bg(), 0);
    assert_eq!(rec.integrations(), 0);
    // later frames start nothing either: the services wait for Finish
    assert_eq!(s.splash_phase(3.0), SplashPhase::Gone);
    assert_eq!(rec.bg(), 0);
}

#[test]
fn normal_start_shows_splash_on_top_once() {
    let rec = Rec::default();
    let mut s = with_splash(normal(), &rec);
    assert_eq!(rec.bg(), 0);
    assert_eq!(rec.integrations(), 0);
    assert_eq!(s.splash_phase(0.0), SplashPhase::Alone);
    assert_eq!(s.splash_phase(1.0), SplashPhase::Alone);
    assert_eq!(rec.bg(), 0);
    assert_eq!(s.splash_phase(2.0), SplashPhase::OnTop);
    let splash = s.splash.as_ref().expect("the splash stays on top");
    assert_eq!(splash.status().0, "Loading Map...");
    assert_eq!(rec.bg(), 1);
    assert_eq!(rec.integrations(), 1);
    assert_eq!(s.splash_phase(2.02), SplashPhase::Gone);
    assert!(s.splash.is_none());
    assert_eq!(s.splash_phase(3.0), SplashPhase::Gone);
    assert_eq!(rec.bg(), 1);
    assert_eq!(rec.integrations(), 1);
}

#[test]
fn hidden_splash_starts_at_once() {
    let rec = Rec::default();
    let mut s = with_splash(normal(), &rec);
    assert_eq!(s.splash_phase(0.0), SplashPhase::Alone);
    // hidden before the fade ends (here by the 60 s timer; a click sets the same flag):
    // the app continues at once (Decision 6)
    assert_eq!(s.splash_phase(60.0), SplashPhase::Gone);
    assert!(s.splash.is_none());
    assert_eq!(rec.bg(), 1);
    assert_eq!(rec.integrations(), 1);
    assert_eq!(s.splash_phase(61.0), SplashPhase::Gone);
    assert_eq!(rec.bg(), 1);
}

#[test]
fn dropped_splash_still_starts() {
    let rec = Rec::default();
    let mut s = with_splash(normal(), &rec);
    s.splash = None;
    assert_eq!(s.splash_phase(0.0), SplashPhase::Gone);
    assert_eq!(rec.bg(), 1);
    assert_eq!(rec.integrations(), 1);
    assert_eq!(s.splash_phase(0.1), SplashPhase::Gone);
    assert_eq!(rec.bg(), 1);
}

#[test]
fn startup_without_splash_is_unchanged() {
    let rec = Rec::default();
    let mut s = app(normal(), &rec);
    assert!(s.splash.is_none());
    s.startup();
    assert_eq!(rec.bg(), 1);
    assert_eq!(rec.integrations(), 1);
    assert_eq!(s.splash_phase(0.0), SplashPhase::Gone);
    assert_eq!(rec.bg(), 1);
    assert_eq!(rec.integrations(), 1);
}

/// The real shell with fake services and a test channel, the splash on a normal start, playing.
fn shell(rec: &Rec) -> (Harness<'static, AirScoutApp>, Sender<ServiceEvent>) {
    let mut state = with_splash(normal(), rec);
    state.set_my_loc_text("JO50AA");
    state.set_dx_loc_text("JO60AA");
    // an untouched app starts paused: playing, the first tick is due at once
    state.play().expect("play");
    let (tx, rx) = std::sync::mpsc::channel();
    let app = AirScoutApp::for_test(state, rx);
    let h = Harness::builder()
        .with_size(vec2(1366.0, 768.0))
        .with_step_dt(0.01)
        .build_ui_state(|ui, app: &mut AirScoutApp| app.frame(ui), app);
    (h, tx)
}

#[test]
fn no_main_work_while_alone() {
    let rec = Rec::default();
    let (mut h, tx) = shell(&rec);
    let before = h.state().state.status.clone();
    assert_ne!(before, "x");
    tx.send(ServiceEvent::Status("x".into())).unwrap();
    h.step();
    assert!(h.state().state.splash.is_some());
    // the unchanged status shows the event was not handled
    assert_eq!(h.state().state.status, before);
    assert!(h.state().state.last_tick().is_none());
    assert_eq!(rec.bg(), 0);
    assert_eq!(rec.integrations(), 0);
    // the click is seen while the splash is drawn alone; the next frame drops it
    click_at(&h, pos2(683.0, 384.0));
    h.step();
    assert_eq!(rec.bg(), 0);
    h.step();
    assert!(h.state().state.splash.is_none());
    assert_eq!(h.state().state.status, "x");
    assert!(h.state().state.last_tick().is_some());
    assert_eq!(rec.bg(), 1);
    assert_eq!(rec.integrations(), 1);
}

#[test]
fn shell_shows_splash_on_top_after_fade() {
    let rec = Rec::default();
    let (mut h, _tx) = shell(&rec);
    // 2 s of 10 ms frames: the fade ends, the main window draws under the splash once
    for _ in 0..200 {
        h.step();
        if rec.bg() > 0 {
            break;
        }
    }
    assert_eq!(rec.bg(), 1);
    let splash = h
        .state()
        .state
        .splash
        .as_ref()
        .expect("on top for one frame");
    assert_eq!(splash.status().0, "Loading Map...");
    assert!(h.state().state.last_tick().is_some());
    h.step();
    assert!(h.state().state.splash.is_none());
    assert_eq!(rec.bg(), 1);
    assert_eq!(rec.integrations(), 1);
}
