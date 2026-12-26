//! First-run wizard: page rules, finish/abort, and that no service starts before Finish.
use airscout::app::{AppState, Services};
use airscout::jobs::JobEvent;
use airscout::maintenance::MaintenanceJob;
use airscout::services::{PathRequest, ServiceEvent};
use airscout::ui::dialogs::wizard::{
    port_terms_text, terms_page_text, terms_text, wizard_title, WizardPage, WizardState,
};
use airscout::ui::options::stations::Who;
use as_aircraft::PlaneInfoCache;
use as_elevation::ElevationModel;
use as_geo::latlon::GPoint;
use as_settings::Settings;
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

#[derive(Default)]
struct Log {
    bg_starts: usize,
    bg_stops: usize,
    feed_starts: usize,
    nfs: Vec<f64>,
    my: Vec<(String, f64, f64)>,
    speclab: usize,
    stations: usize,
    maint: Vec<(u64, MaintenanceJob)>,
    cancelled: Vec<u64>,
    free_space_asks: usize,
    lookups: Vec<String>,
    qrz: Vec<(u64, Who, String)>,
}

#[derive(Clone, Default)]
struct Rec(Rc<RefCell<Log>>);

impl Services for Rec {
    fn request_path(&mut self, _req: PathRequest) {}
    fn start_feed(&mut self, _: u64, _: &Settings, _: Arc<PlaneInfoCache>) -> Result<(), String> {
        self.0.borrow_mut().feed_starts += 1;
        Ok(())
    }
    fn stop_feed(&mut self) {}
    fn start_background(&mut self, _: &Settings, _: u64) {
        self.0.borrow_mut().bg_starts += 1;
    }
    fn stop_background(&mut self) {
        self.0.borrow_mut().bg_stops += 1;
    }
    fn set_near_field_suppression(&mut self, m: f64) {
        self.0.borrow_mut().nfs.push(m);
    }
    fn set_my(&mut self, call: &str, lat: f64, lon: f64) {
        self.0.borrow_mut().my.push((call.into(), lat, lon));
    }
    fn start_speclab(&mut self, _: &Settings, _: Arc<std::sync::atomic::AtomicBool>) {
        self.0.borrow_mut().speclab += 1;
    }
    fn load_stations(&mut self, _: Option<as_geo::latlon::GRect>) {
        self.0.borrow_mut().stations += 1;
    }
    fn run_maintenance(&mut self, id: u64, job: MaintenanceJob) {
        self.0.borrow_mut().maint.push((id, job));
    }
    fn cancel_maintenance(&mut self, id: u64) {
        self.0.borrow_mut().cancelled.push(id);
    }
    fn location_find(&self, call: &str) -> Option<GPoint> {
        let mut l = self.0.borrow_mut();
        l.lookups.push(call.to_owned());
        (call == "TE1ST").then(|| GPoint::new(50.020_833_333_333_336, 10.041_666_666_666_666))
    }
    fn elevation_free_space(&self) -> Option<u64> {
        self.0.borrow_mut().free_space_asks += 1;
        Some(1)
    }
    fn request_qrz_lookup(&mut self, id: u64, who: Who, url: String) {
        self.0.borrow_mut().qrz.push((id, who, url));
    }
}

fn app(settings: Settings, rec: &Rec, path: &std::path::Path) -> AppState {
    let mut s = AppState::new(
        settings,
        None,
        Box::new(rec.clone()),
        Arc::new(PlaneInfoCache::new()),
    );
    s.settings_path = Some(path.to_path_buf());
    s
}

fn fresh() -> WizardState {
    WizardState::new(&Settings::default())
}

#[test]
fn terms_must_be_accepted() {
    let mut w = fresh();
    assert_eq!(w.page, WizardPage::Terms);
    assert!(!w.allow_next());
    let e = w.next().unwrap_err();
    assert_eq!(e, "Accept the terms and conditions to continue");
    // a refused Next says why in the status strip
    assert_eq!(w.status, e);
    assert_eq!(w.page, WizardPage::Terms);
    w.terms_accepted = true;
    assert!(w.allow_next());
    assert!(w.next().is_ok());
    assert_eq!(w.page, WizardPage::Coverage);
    assert!(w.status.is_empty());
    w.back();
    assert_eq!(w.page, WizardPage::Terms);
    w.back();
    assert_eq!(w.page, WizardPage::Terms);
}

#[test]
fn terms_text_has_no_bom() {
    let t = terms_text();
    assert!(!t.starts_with('\u{feff}'));
    assert!(!t.trim().is_empty());
}

/// DL2ALF's terms file, byte for byte as taken from upstream.
const UPSTREAM_TERMS: &[u8] = include_bytes!("../assets/TERMSANDCONDITIONS");

/// FNV-1a (64 bit): a fixed checksum without a hashing crate.
fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// The upstream terms stay frozen: the addendum is shown in addition, never edited into them.
#[test]
fn upstream_terms_file_is_unchanged() {
    assert_eq!(UPSTREAM_TERMS.len(), 7132);
    assert_eq!(fnv1a(UPSTREAM_TERMS), 0xff61_5372_974b_57f2);
    assert!(UPSTREAM_TERMS.starts_with("\u{feff}+++ TERMS AND CONDITIONS +++".as_bytes()));
}

/// The Terms page text: the upstream terms unchanged, then the addendum under its own heading.
#[test]
fn terms_page_text_appends_the_port_addendum() {
    let page = terms_page_text();
    let upstream = terms_text();
    assert!(page.starts_with(&upstream));
    let rest = &page[upstream.len()..];
    assert!(rest.starts_with("\n\n\n+++ AIRSCOUT-RS"), "{rest:?}");
    assert_eq!(rest.trim(), port_terms_text().trim());
    let addendum = port_terms_text();
    assert!(!addendum.contains('\r') && !addendum.starts_with('\u{feff}'));
    assert!(addendum.ends_with('\n') && !addendum.ends_with("\n\n"));
}

/// Every server AirScout-RS contacts on its own or by a preset address (the plane feeds' preset
/// URLs included); user-configured servers are described, not named.
const CONTACTED_HOSTS: [&str; 15] = [
    "tile.openstreetmap.org",
    "tile.opentopomap.org",
    "tile.thunderforest.com",
    "www.airscout.eu",
    "airscout.eu",
    "opensky-network.org",
    "auth.opensky-network.org",
    "api.adsb.one",
    "airscout.hamradio4.me",
    "44.149.131.185",
    "www.qrz.com",
    "api.rainviewer.com",
    "tilecache.rainviewer.com",
    "maps.dwd.de",
    "view.eumetsat.int",
];

/// Hosts in the code that AirScout-RS never contacts itself: attribution and information links
/// that open in the browser on a click, and texts naming a source.
const NOT_CONTACTED: [(&str, &str); 13] = [
    ("www.openstreetmap.org", "map attribution link"),
    ("www.opentopomap.org", "web page map attribution text"),
    ("www.thunderforest.com", "map attribution link"),
    ("github.com", "Info tab link"),
    (
        "www.ngdc.noaa.gov",
        "Info tab link, elevation-tile-gen header text",
    ),
    ("srtm.usgs.gov", "Info tab link"),
    ("asterweb.jpl.nasa.gov", "Info tab link"),
    ("www.movable-type.co.uk", "Info tab link"),
    ("greatmaps.codeplex.com", "map provider dialog text"),
    ("lpdaac.usgs.gov", "elevation-tile-gen header text"),
    ("www.adsbsupport.com", "ADSBSupport feed info text"),
    ("www.rainviewer.com", "RainScout radar attribution link"),
    ("www.dwd.de", "RainScout weather attribution link"),
];

/// Hosts that stay on this machine, are test placeholders or a runtime `format!` argument
/// (the PlaneServer's own listen address in its start message).
fn is_local(host: &str) -> bool {
    matches!(host, "localhost" | "127.0.0.1" | "0.0.0.0" | "")
        || host.starts_with('{')
        || host.ends_with(".invalid")
        || host.ends_with(".test")
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// The hosts of the `http://` and `https://` addresses in the non-test, non-comment source of
/// every workspace crate, with the first file naming each. A leading `{s}.` subdomain
/// placeholder and a trailing `{}` path placeholder are dropped.
fn source_hosts() -> Vec<(String, PathBuf)> {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut files = Vec::new();
    for krate in std::fs::read_dir(&crates).unwrap() {
        let src = krate.unwrap().path().join("src");
        if src.is_dir() {
            rust_files(&src, &mut files);
        }
    }
    files.sort();
    let mut hosts: Vec<(String, PathBuf)> = Vec::new();
    for file in files {
        let text = std::fs::read_to_string(&file).unwrap();
        let code = text.split("#[cfg(test)]").next().unwrap_or_default();
        for line in code.lines().filter(|l| !l.trim_start().starts_with("//")) {
            for (i, _) in line.match_indices("://") {
                if !(line[..i].ends_with("http") || line[..i].ends_with("https")) {
                    continue;
                }
                let rest = &line[i + 3..];
                let end = rest
                    .find(|c: char| !(c.is_ascii_alphanumeric() || ".-{}".contains(c)))
                    .unwrap_or(rest.len());
                let host = rest[..end]
                    .trim_start_matches("{s}.")
                    .trim_end_matches("{}")
                    .to_ascii_lowercase();
                if !is_local(&host) && !hosts.iter().any(|(h, _)| *h == host) {
                    hosts.push((host, file.clone()));
                }
            }
        }
    }
    hosts
}

/// The addendum names every server the port contacts (the scan finds them all), and a new
/// address in the code fails until the addendum names it or it is listed as not contacted.
#[test]
fn port_terms_name_every_contacted_host() {
    let addendum = port_terms_text();
    let found = source_hosts();
    for host in CONTACTED_HOSTS {
        assert!(addendum.contains(host), "the addendum does not name {host}");
        assert!(
            found.iter().any(|(h, _)| h == host),
            "{host} is no longer in the code; drop it from CONTACTED_HOSTS"
        );
    }
    for (host, file) in &found {
        assert!(
            addendum.contains(host.as_str()) || NOT_CONTACTED.iter().any(|(h, _)| h == host),
            "{host} ({}) is neither named in assets/TERMS-AIRSCOUT-RS nor listed as not \
             contacted",
            file.display()
        );
    }
    for (host, why) in NOT_CONTACTED {
        assert!(
            found.iter().any(|(h, _)| h == host),
            "{host} ({why}) is no longer in the code; drop it from NOT_CONTACTED"
        );
    }
}

#[test]
fn invalid_area_blocks_next() {
    let mut w = fresh();
    w.terms_accepted = true;
    w.next().unwrap();
    w.draft.area.min_lat = 60.0;
    w.draft.area.max_lat = 50.0;
    assert!(w.next().is_err());
    assert_eq!(w.page, WizardPage::Coverage);
}

#[test]
fn no_model_blocks_next() {
    let mut w = fresh();
    w.terms_accepted = true;
    w.next().unwrap();
    w.next().unwrap();
    assert_eq!(w.page, WizardPage::Elevation);
    w.draft.elevation_enabled = Default::default();
    w.draft.elevation_enabled.globe = false;
    assert!(!w.allow_next());
    assert_eq!(w.next().unwrap_err(), "Enable at least one elevation model");
    assert_eq!(w.status, "Enable at least one elevation model");
    assert_eq!(w.page, WizardPage::Elevation);
    // the GLOBE page is suppressed: Next goes to the SRTM3 page
    w.draft.elevation_enabled.srtm3 = true;
    assert!(w.next().is_ok());
    assert_eq!(w.page, WizardPage::Srtm3);
    assert!(w.status.is_empty());
}

#[test]
fn invalid_call_blocks_next() {
    let mut w = fresh();
    w.terms_accepted = true;
    w.next().unwrap();
    w.next().unwrap();
    assert_eq!(w.page, WizardPage::Elevation);
    // default settings: GLOBE only
    w.next().unwrap();
    assert_eq!(w.page, WizardPage::Globe);
    w.next().unwrap();
    assert_eq!(w.page, WizardPage::User);
    w.draft.my_call = "!!".into();
    assert!(w.next().is_err());
    assert_eq!(w.page, WizardPage::User);
    w.draft.my_call = " te1st ".into();
    assert!(w.next().is_ok());
    assert_eq!(w.draft.my_call, "TE1ST");
    assert_eq!(w.page, WizardPage::Feed);
}

#[test]
fn back_and_next_clear_the_status() {
    let mut w = fresh();
    assert!(w.next().is_err());
    assert!(!w.status.is_empty());
    w.terms_accepted = true;
    w.next().unwrap();
    w.draft.area.min_lat = 60.0;
    w.draft.area.max_lat = 50.0;
    assert!(w.next().is_err());
    assert!(!w.status.is_empty());
    w.back();
    assert_eq!(w.page, WizardPage::Terms);
    assert!(w.status.is_empty());
}

#[test]
fn startup_asks_for_the_wizard_title() {
    let dir = tempfile::tempdir().unwrap();
    let rec = Rec::default();
    let mut st = app(Settings::default(), &rec, &dir.path().join("s.toml"));
    assert!(!st.wizard_title_pending);
    st.startup();
    assert!(st.wizard_title_pending);
    assert_eq!(
        wizard_title(),
        format!(
            "Welcome to AirScout - Aircraft Scatter Prediction V{} (c) 2013-2020 DL2ALF",
            env!("AIRSCOUT_VERSION")
        )
    );
    // a normal start shows no wizard and keeps the window title
    let s = Settings {
        first_run: false,
        ..Settings::default()
    };
    let mut st = app(s, &rec, &dir.path().join("s2.toml"));
    st.startup();
    assert!(!st.wizard_title_pending);
}

/// A wizard on the User page, TE1ST at the default position, drawn by a harness.
fn user_page(setup: impl FnOnce(&mut WizardState)) -> egui_kittest::Harness<'static, WizardState> {
    use eframe::egui;
    let mut w = fresh();
    w.page = WizardPage::User;
    w.draft.my_call = "TE1ST".into();
    setup(&mut w);
    let mut h = egui_kittest::Harness::builder()
        .with_size(egui::vec2(1366.0, 768.0))
        .build_ui_state(
            |ui, w: &mut WizardState| {
                let _ = w.show(ui, None);
            },
            w,
        );
    h.run();
    h
}

/// Replace the text of the text box labelled `caption` with `text`.
fn type_into_text(h: &mut egui_kittest::Harness<'static, WizardState>, caption: &str, text: &str) {
    use eframe::egui;
    use egui_kittest::kittest::Queryable;
    h.get_by_role_and_label(egui::accesskit::Role::TextInput, caption)
        .click();
    h.run();
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.run();
    h.get_by_role_and_label(egui::accesskit::Role::TextInput, caption)
        .type_text(text);
    h.run();
}

/// Replace the value of the number box labelled `caption` with `text` and confirm it.
fn type_into_number(
    h: &mut egui_kittest::Harness<'static, WizardState>,
    caption: &str,
    text: &str,
) {
    use eframe::egui;
    use egui_kittest::kittest::{NodeT, Queryable};
    h.get_by_role_and_label(egui::accesskit::Role::SpinButton, caption)
        .click();
    h.run();
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.run();
    h.get_all_by_role(egui::accesskit::Role::SpinButton)
        .find(|n| n.accesskit_node().is_focused())
        .unwrap_or_else(|| panic!("{caption} has focus"))
        .type_text(text);
    h.run();
    h.key_press(egui::Key::Enter);
    h.run();
}

fn my_loc(w: &WizardState) -> &str {
    &w.user.edit(Who::My).loc
}

#[test]
fn locator_and_position_follow_each_other() {
    let mut h = user_page(|_| {});
    type_into_text(&mut h, "Locator:", "JO50AA");
    assert!((h.state().draft.my_lat - 50.02).abs() < 0.05);
    type_into_number(&mut h, "Latitude:", "48");
    type_into_number(&mut h, "Longitude:", "11");
    assert!(
        my_loc(h.state()).starts_with("JN58"),
        "{}",
        my_loc(h.state())
    );
    // an incomplete locator gives no position
    type_into_text(&mut h, "Locator:", "zz");
    assert!(h.state().draft.my_lat.is_nan());
    assert_eq!(my_loc(h.state()), "zz");
}

#[test]
fn finish_clears_first_run_and_saves() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.toml");
    let rec = Rec::default();
    let mut st = app(Settings::default(), &rec, &path);
    assert!(st.settings.first_run);
    st.startup();
    let w = st.wizard.as_mut().expect("wizard shows on first run");
    w.draft.my_call = "TE1ST".into();
    st.finish_wizard();
    assert!(st.wizard.is_none());
    assert!(!st.settings.first_run);
    assert_eq!(st.settings.my_call, "TE1ST");
    let saved = Settings::load_or_default(&path).unwrap();
    assert!(!saved.first_run);
    assert_eq!(saved.my_call, "TE1ST");
    assert_eq!(rec.0.borrow().bg_starts, 1);
}

#[test]
fn abort_writes_no_settings() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.toml");
    let rec = Rec::default();
    let mut st = app(Settings::default(), &rec, &path);
    st.startup();
    assert!(st.wizard.is_some());
    st.on_exit();
    assert!(!path.exists());
    assert!(!dir.path().join("settings.toml.tmp").exists());
}

#[test]
fn no_services_before_finish() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.toml");
    let rec = Rec::default();
    let mut st = app(Settings::default(), &rec, &path);
    st.startup();
    st.sync_my();
    {
        let l = rec.0.borrow();
        assert_eq!(l.bg_starts, 0);
        assert_eq!(l.feed_starts, 0);
        assert_eq!(l.speclab, 0);
        assert_eq!(l.stations, 0);
        assert!(l.nfs.is_empty());
        assert!(l.my.is_empty());
    }
    st.finish_wizard();
    assert_eq!(rec.0.borrow().bg_starts, 1);
}

#[test]
fn services_get_nfs_and_my_before_play_after_finish() {
    let dir = tempfile::tempdir().unwrap();
    let rec = Rec::default();
    let mut st = app(Settings::default(), &rec, &dir.path().join("s.toml"));
    st.startup();
    let w = st.wizard.as_mut().unwrap();
    w.draft.my_call = "TE1ST".into();
    w.draft.path_near_field_suppression_m = 1234.0;
    st.finish_wizard();
    let l = rec.0.borrow();
    assert_eq!(l.nfs, vec![1234.0]);
    assert_eq!(l.my.len(), 1);
    assert_eq!(l.my[0].0, "TE1ST");
}

#[test]
fn normal_start_syncs_services_without_wizard() {
    let dir = tempfile::tempdir().unwrap();
    let rec = Rec::default();
    let s = Settings {
        first_run: false,
        path_near_field_suppression_m: 777.0,
        ..Settings::default()
    };
    let mut st = app(s, &rec, &dir.path().join("s.toml"));
    st.startup();
    assert!(st.wizard.is_none());
    let l = rec.0.borrow();
    assert_eq!(l.bg_starts, 1);
    assert_eq!(l.nfs, vec![777.0]);
    assert_eq!(l.my.len(), 1);
}

#[test]
fn broken_settings_file_shows_no_wizard() {
    let dir = tempfile::tempdir().unwrap();
    let rec = Rec::default();
    let mut st = AppState::new(
        Settings::default(),
        Some("parse error".into()),
        Box::new(rec.clone()),
        Arc::new(PlaneInfoCache::new()),
    );
    st.settings_path = Some(dir.path().join("s.toml"));
    st.startup();
    assert!(st.wizard.is_none());
    assert_eq!(rec.0.borrow().bg_starts, 1);
}

#[test]
fn invalid_locator_blocks_next() {
    let mut w = fresh();
    w.terms_accepted = true;
    w.next().unwrap();
    w.next().unwrap();
    assert_eq!(w.page, WizardPage::Elevation);
    // default settings: GLOBE only
    w.next().unwrap();
    assert_eq!(w.page, WizardPage::Globe);
    w.next().unwrap();
    assert_eq!(w.page, WizardPage::User);
    w.draft.my_call = "TE1ST".into();
    // a typo gives no position: Next must refuse and say why
    let mut h = egui_kittest::Harness::builder()
        .with_size(eframe::egui::vec2(1366.0, 768.0))
        .build_ui_state(
            |ui, w: &mut WizardState| {
                let _ = w.show(ui, None);
            },
            w,
        );
    h.run();
    type_into_text(&mut h, "Locator:", "JO5XAA");
    let e = h.state_mut().next().unwrap_err();
    assert_eq!(e, "The locator is not valid (e.g. JO50AA)");
    assert_eq!(h.state().status, e);
    assert_eq!(h.state().page, WizardPage::User);
    type_into_text(&mut h, "Locator:", "JN58TD");
    assert!(h.state_mut().next().is_ok());
    assert_eq!(h.state().page, WizardPage::Feed);
}

#[test]
fn stored_out_of_range_values_are_not_rewritten() {
    // Drawing the Coverage page (its `ud_*` boxes, "Max. Latitude (-90 ... + 90):" and
    // "Min. Longitude (-180 ...  +180):") and the User page leaves stored values outside the
    // field ranges as they are; only an edit clamps.
    use eframe::egui;
    use egui_kittest::Harness;
    let mut s = Settings::default();
    s.area.max_lat = 95.0;
    s.area.min_lon = -200.0;
    s.my_lat = 91.5;
    s.my_lon = 181.25;
    for page in [WizardPage::Coverage, WizardPage::User] {
        let mut w = WizardState::new(&s);
        w.page = page;
        let mut h = Harness::builder()
            .with_size(egui::vec2(1024.0, 768.0))
            .build_ui_state(
                |ui, w: &mut WizardState| {
                    let _ = w.show(ui, None);
                },
                w,
            );
        h.run();
        h.run();
        if page == WizardPage::Coverage {
            use egui_kittest::kittest::{NodeT, Queryable};
            for (caption, stored) in [
                ("Max. Latitude (-90 ... + 90):", 95.0),
                ("Min. Longitude (-180 ...  +180):", -200.0),
            ] {
                let shown = h
                    .get_by_role_and_label(egui::accesskit::Role::SpinButton, caption)
                    .accesskit_node()
                    .numeric_value();
                assert_eq!(shown, Some(stored), "{caption}");
            }
        }
        let d = &h.state().draft;
        assert_eq!(
            (d.area.max_lat, d.area.min_lon, d.my_lat, d.my_lon),
            (95.0, -200.0, 91.5, 181.25),
            "{page:?}"
        );
    }
}

#[test]
fn passing_over_number_fields_keeps_stored_values() {
    // A click into a number field and out again is no edit: a stored value outside the range,
    // or with more decimals than shown, is kept.
    use eframe::egui;
    use egui_kittest::kittest::Queryable;
    use egui_kittest::Harness;
    let mut s = Settings::default();
    s.area.max_lat = 95.5;
    s.my_lat = 50.123_456_789_012;
    for (page, labels) in [
        (
            WizardPage::Coverage,
            [
                "Max. Latitude (-90 ... + 90):",
                "Min. Latitude (-90 ... +90):",
            ],
        ),
        (WizardPage::User, ["Latitude:", "Longitude:"]),
    ] {
        let mut w = WizardState::new(&s);
        w.page = page;
        let mut h = Harness::new_ui_state(
            |ui, w: &mut WizardState| {
                let _ = w.show(ui, None);
            },
            w,
        );
        h.run();
        for label in labels {
            h.get_by_role_and_label(egui::accesskit::Role::SpinButton, label)
                .click();
            h.run();
        }
        h.get_by_label(labels[1]).click();
        h.run();
        h.run();
        let d = &h.state().draft;
        assert_eq!(d.area.max_lat, 95.5, "{page:?}");
        assert_eq!(d.my_lat, 50.123_456_789_012, "{page:?}");
    }
}

/// An app on its first run with the wizard open on the GLOBE page, its settings file in `dir`.
fn wizard_on_globe(rec: &Rec, dir: &std::path::Path) -> AppState {
    let mut st = app(Settings::default(), rec, &dir.join("settings.toml"));
    st.startup();
    st.wizard.as_mut().expect("first run").page = WizardPage::Globe;
    st
}

/// "Show coverage" on the wizard page, through the app: the id of the catalogue job.
fn start_catalogue(st: &mut AppState, rec: &Rec) -> u64 {
    st.wizard.as_mut().unwrap().show_coverage();
    st.wizard_requests();
    let l = rec.0.borrow();
    assert_eq!(l.maint.len(), 1, "one job");
    assert!(
        matches!(
            l.maint[0].1,
            MaintenanceJob::Coverage {
                model: ElevationModel::Globe,
                ..
            }
        ),
        "{:?}",
        l.maint[0].1
    );
    l.maint[0].0
}

#[test]
fn wizard_catalogue_runs_through_app() {
    let dir = tempfile::tempdir().unwrap();
    let rec = Rec::default();
    let mut st = wizard_on_globe(&rec, dir.path());
    // nothing is asked before the click
    st.wizard_requests();
    assert!(rec.0.borrow().maint.is_empty());
    let id = start_catalogue(&mut st, &rec);
    // the request is taken once
    st.wizard_requests();
    assert_eq!(rec.0.borrow().maint.len(), 1);
    // the job's progress reaches the wizard, not the main status
    let before = st.status.clone();
    st.deliver(ServiceEvent::Job {
        id,
        event: JobEvent::Progress("GLOBE: Processing tiles...".into()),
    });
    assert_eq!(st.status, before);
    assert_eq!(
        st.wizard.as_ref().unwrap().model_status,
        "Processing tiles..."
    );
    // the answer reaches the wizard with the free space of the services
    st.deliver(ServiceEvent::Job {
        id,
        event: JobEvent::Coverage {
            found: vec!["JO50AA".into()],
            missing: vec!["JO60AA".into()],
        },
    });
    let w = st.wizard.as_ref().unwrap();
    assert_eq!(w.coverage_tile_count(), 2);
    assert_eq!(rec.0.borrow().free_space_asks, 1);
    // 1 byte free, 375 needed: Next is blocked
    assert_eq!(w.space_blocked, Some(ElevationModel::Globe));
    assert!(!w.allow_next());
    // a failure of a later job shows in the wizard
    let id = {
        st.wizard.as_mut().unwrap().show_coverage();
        st.wizard_requests();
        rec.0.borrow().maint.last().unwrap().0
    };
    st.deliver(ServiceEvent::Job {
        id,
        event: JobEvent::Failed("request failed".into()),
    });
    assert_eq!(
        st.wizard.as_ref().unwrap().model_status,
        "error: request failed"
    );
    assert_eq!(st.status, before);
}

#[test]
fn cancel_cancels_catalogue() {
    let dir = tempfile::tempdir().unwrap();
    let rec = Rec::default();
    let mut st = wizard_on_globe(&rec, dir.path());
    let id = start_catalogue(&mut st, &rec);
    st.cancel_wizard();
    assert_eq!(rec.0.borrow().cancelled, vec![id]);
    // the shell closes the window next: still no settings file, nothing cancelled twice
    st.on_exit();
    assert_eq!(rec.0.borrow().cancelled, vec![id]);
    assert!(!dir.path().join("settings.toml").exists());
}

#[test]
fn close_cancels_catalogue() {
    let dir = tempfile::tempdir().unwrap();
    let rec = Rec::default();
    let mut st = wizard_on_globe(&rec, dir.path());
    let id = start_catalogue(&mut st, &rec);
    st.on_exit();
    assert_eq!(rec.0.borrow().cancelled, vec![id]);
    assert!(!dir.path().join("settings.toml").exists());
}

#[test]
fn finish_cancels_catalogue() {
    let dir = tempfile::tempdir().unwrap();
    let rec = Rec::default();
    let mut st = wizard_on_globe(&rec, dir.path());
    let id = start_catalogue(&mut st, &rec);
    st.finish_wizard();
    assert_eq!(rec.0.borrow().cancelled, vec![id]);
    assert!(dir.path().join("settings.toml").exists());
    assert_eq!(rec.0.borrow().bg_starts, 1);
}

#[test]
fn events_during_wizard_are_kept_for_after_finish() {
    let dir = tempfile::tempdir().unwrap();
    let rec = Rec::default();
    let mut st = wizard_on_globe(&rec, dir.path());
    let before = st.status.clone();
    st.deliver(ServiceEvent::Status("a".into()));
    st.deliver(ServiceEvent::Status("b".into()));
    assert_eq!(st.status, before);
    assert_eq!(st.deferred_len(), 2);
    // flushing while the wizard is open hands nothing over
    st.flush_deferred();
    assert_eq!(st.deferred_len(), 2);
    assert_eq!(st.status, before);
    // the catalogue answer reaches the wizard at once
    let id = start_catalogue(&mut st, &rec);
    st.deliver(ServiceEvent::Job {
        id,
        event: JobEvent::Coverage {
            found: vec!["JO50AA".into()],
            missing: vec![],
        },
    });
    assert_eq!(st.wizard.as_ref().unwrap().coverage_tile_count(), 1);
    assert_eq!(st.deferred_len(), 2);
    st.finish_wizard();
    st.flush_deferred();
    assert_eq!(st.status, "b");
    assert_eq!(st.deferred_len(), 0);
    st.status = "c".into();
    st.flush_deferred();
    assert_eq!(st.status, "c");
    // without the wizard an event goes straight through
    st.deliver(ServiceEvent::Status("d".into()));
    assert_eq!(st.status, "d");
    assert_eq!(st.deferred_len(), 0);
}

#[test]
fn call_lookup_runs_through_app() {
    let dir = tempfile::tempdir().unwrap();
    let rec = Rec::default();
    let mut st = app(Settings::default(), &rec, &dir.path().join("settings.toml"));
    st.startup();
    // nothing is asked before a call is typed
    st.wizard_requests();
    assert!(rec.0.borrow().lookups.is_empty());
    let w = st.wizard.as_mut().unwrap();
    w.page = WizardPage::User;
    w.draft.my_call = String::new();
    w.draft.my_lat = f64::NAN;
    w.draft.my_lon = f64::NAN;
    // the page's call edit asks for the lookup; the app answers it from the station database
    let mut h = egui_kittest::Harness::builder()
        .with_size(eframe::egui::vec2(1366.0, 768.0))
        .build_ui_state(
            |ui, st: &mut AppState| {
                if let Some(w) = st.wizard.as_mut() {
                    let _ = w.show(ui, None);
                }
                st.wizard_requests();
            },
            st,
        );
    h.run();
    type_into_app_call(&mut h, "te1st");
    assert_eq!(rec.0.borrow().lookups, ["TE1ST"]);
    let w = h.state().wizard.as_ref().unwrap();
    assert_eq!(w.user.edit(Who::My).loc, "JO50AA");
    assert!((w.draft.my_lat - 50.020_833).abs() < 1e-5);
    // no worker or service started for it
    let l = rec.0.borrow();
    assert_eq!((l.bg_starts, l.feed_starts, l.stations), (0, 0, 0));
    assert!(l.maint.is_empty());
}

/// Type `text` into the wizard's call box of the app harness `h`.
fn type_into_app_call(h: &mut egui_kittest::Harness<'static, AppState>, text: &str) {
    use eframe::egui;
    use egui_kittest::kittest::Queryable;
    h.get_by_role_and_label(egui::accesskit::Role::TextInput, "Callsign:")
        .click();
    h.run();
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.run();
    h.get_by_role_and_label(egui::accesskit::Role::TextInput, "Callsign:")
        .type_text(text);
    h.run();
}

// --- btn_QRZ ---

/// The QRZ base URL of the tests: a local address, never a real server.
const QRZ_URL: &str = "http://localhost/qrz?call=";

/// `btn_QRZ_Click` success text (`FirstRunWizard.cs:1364`).
const QRZ_SUCCESS: &str = "Position update from QRZ.com was performed succesfully.";

/// `btn_QRZ_Click` failure text on one line (`FirstRunWizard.cs:1372`, plan Decision 3).
const QRZ_FAILURE: &str = "Position query at QRZ.com failed or does not match with current locator. No update was performed.";

/// An app on its first run with the wizard open on the User page, no call and no position,
/// drawn by a harness that runs the wizard's requests every frame.
fn qrz_app(rec: &Rec, dir: &std::path::Path) -> egui_kittest::Harness<'static, AppState> {
    let mut st = app(Settings::default(), rec, &dir.join("settings.toml"));
    st.startup();
    let w = st.wizard.as_mut().unwrap();
    w.page = WizardPage::User;
    w.draft.gui.qrz_url_database = QRZ_URL.into();
    w.draft.my_call = String::new();
    w.draft.my_lat = f64::NAN;
    w.draft.my_lon = f64::NAN;
    let mut h = egui_kittest::Harness::builder()
        .with_size(eframe::egui::vec2(1366.0, 768.0))
        .build_ui_state(
            |ui, st: &mut AppState| {
                if let Some(w) = st.wizard.as_mut() {
                    let _ = w.show(ui, None);
                }
                st.wizard_requests();
            },
            st,
        );
    h.run();
    h
}

/// Type `text` into the wizard's text box labelled `caption` of the app harness `h`.
fn type_into_app_text(h: &mut egui_kittest::Harness<'static, AppState>, caption: &str, text: &str) {
    use eframe::egui;
    use egui_kittest::kittest::Queryable;
    h.get_by_role_and_label(egui::accesskit::Role::TextInput, caption)
        .click();
    h.run();
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.run();
    h.get_by_role_and_label(egui::accesskit::Role::TextInput, caption)
        .type_text(text);
    h.run();
}

/// The `btn_QRZ` node is disabled.
fn qrz_disabled(h: &egui_kittest::Harness<'static, AppState>) -> bool {
    use egui_kittest::kittest::{NodeT, Queryable};
    h.get_by_role_and_label(eframe::egui::accesskit::Role::Button, "QRZ lookup")
        .accesskit_node()
        .is_disabled()
}

fn click_qrz(h: &mut egui_kittest::Harness<'static, AppState>) {
    use egui_kittest::kittest::Queryable;
    h.get_by_role_and_label(eframe::egui::accesskit::Role::Button, "QRZ lookup")
        .click();
    h.run();
}

/// TE1ST typed (the station database puts it in JO50AA) and the locator JO50AA typed.
fn qrz_ready(h: &mut egui_kittest::Harness<'static, AppState>) {
    type_into_app_text(h, "Callsign:", "te1st");
    type_into_app_text(h, "Locator:", "JO50AA");
    let w = h.state().wizard.as_ref().unwrap();
    assert_eq!(w.user.edit(Who::My).loc, "JO50AA");
}

/// The one QRZ request of the log: its id.
fn the_qrz_request(rec: &Rec) -> u64 {
    let l = rec.0.borrow();
    assert_eq!(l.qrz.len(), 1, "one request");
    assert_eq!(l.qrz[0].1, Who::My);
    l.qrz[0].0
}

fn deliver_qrz(
    h: &mut egui_kittest::Harness<'static, AppState>,
    id: u64,
    position: Result<GPoint, String>,
) {
    h.state_mut().deliver(ServiceEvent::QrzLookup {
        id,
        who: Who::My,
        position,
    });
    h.run();
}

#[test]
fn qrz_only_on_click() {
    let dir = tempfile::tempdir().unwrap();
    let rec = Rec::default();
    let mut h = qrz_app(&rec, dir.path());
    // entering the page and typing ask nothing
    qrz_ready(&mut h);
    assert!(rec.0.borrow().qrz.is_empty(), "no request before the click");
    // Next and Back ask nothing
    h.state_mut().wizard.as_mut().unwrap().next().unwrap();
    h.run();
    h.state_mut().wizard.as_mut().unwrap().back();
    h.run();
    assert!(
        rec.0.borrow().qrz.is_empty(),
        "no request from Next or Back"
    );
    // one click: one request with the call in the URL
    click_qrz(&mut h);
    {
        let l = rec.0.borrow();
        assert_eq!(l.qrz.len(), 1, "one request");
        assert_eq!(l.qrz[0].2, format!("{QRZ_URL}TE1ST"));
    }
    // no worker or service started for it
    let l = rec.0.borrow();
    assert_eq!((l.bg_starts, l.feed_starts, l.stations), (0, 0, 0));
    drop(l);
    // Next from the User page and Finish ask nothing more
    let mut st = h.into_state();
    let w = st.wizard.as_mut().unwrap();
    w.next().unwrap();
    w.page = WizardPage::Finish;
    assert_eq!(
        w.next(),
        Ok(airscout::ui::dialogs::wizard::WizardAction::Finish)
    );
    st.wizard_requests();
    st.finish_wizard();
    assert_eq!(
        rec.0.borrow().qrz.len(),
        1,
        "no request from Next or Finish"
    );
}

#[test]
fn qrz_success_sets_position() {
    let dir = tempfile::tempdir().unwrap();
    let rec = Rec::default();
    let mut h = qrz_app(&rec, dir.path());
    qrz_ready(&mut h);
    click_qrz(&mut h);
    let id = the_qrz_request(&rec);
    deliver_qrz(&mut h, id, Ok(GPoint::new(50.01, 10.02)));
    let w = h.state().wizard.as_ref().unwrap();
    assert_eq!((w.draft.my_lat, w.draft.my_lon), (50.01, 10.02));
    assert!(w.user.edit(Who::My).loc.starts_with("JO50AA"));
    assert_eq!(w.status, QRZ_SUCCESS);
    assert!(!w.qrz_pending());
}

#[test]
fn qrz_mismatch_reports_failure() {
    let dir = tempfile::tempdir().unwrap();
    let rec = Rec::default();
    let mut h = qrz_app(&rec, dir.path());
    qrz_ready(&mut h);
    let before = {
        let w = h.state().wizard.as_ref().unwrap();
        (w.draft.my_lat, w.draft.my_lon)
    };
    click_qrz(&mut h);
    let id = the_qrz_request(&rec);
    // a position inside JO60AA does not match the locator box
    deliver_qrz(&mut h, id, Ok(GPoint::new(50.02, 12.04)));
    let w = h.state().wizard.as_ref().unwrap();
    assert_eq!((w.draft.my_lat, w.draft.my_lon), before);
    assert_eq!(w.user.edit(Who::My).loc, "JO50AA");
    assert_eq!(w.status, QRZ_FAILURE);
    // a failed request gives the same fixed text
    click_qrz(&mut h);
    let id = rec.0.borrow().qrz[1].0;
    deliver_qrz(&mut h, id, Err("QRZ request failed".into()));
    let w = h.state().wizard.as_ref().unwrap();
    assert_eq!((w.draft.my_lat, w.draft.my_lon), before);
    assert_eq!(w.status, QRZ_FAILURE);
}

#[test]
fn stale_qrz_reply_is_dropped() {
    let dir = tempfile::tempdir().unwrap();
    let rec = Rec::default();
    let mut h = qrz_app(&rec, dir.path());
    qrz_ready(&mut h);
    click_qrz(&mut h);
    let id = the_qrz_request(&rec);
    // the locator is edited before the reply arrives
    type_into_app_text(&mut h, "Locator:", "JO60AA");
    let before = {
        let w = h.state().wizard.as_ref().unwrap();
        (w.draft.my_lat, w.draft.my_lon)
    };
    deliver_qrz(&mut h, id, Ok(GPoint::new(50.01, 10.02)));
    let w = h.state().wizard.as_ref().unwrap();
    assert_eq!((w.draft.my_lat, w.draft.my_lon), before);
    assert_eq!(w.user.edit(Who::My).loc, "JO60AA");
    assert_eq!(w.status, "");
    assert!(
        !w.qrz_pending(),
        "the dropped reply clears the pending lookup"
    );
    assert!(!qrz_disabled(&h), "btn_QRZ is enabled again");
}

/// Only an accepted QRZ position recentres `gm_Callsign`: a failed, mismatching or stale reply
/// leaves a camera the user moved while waiting.
#[test]
fn only_an_accepted_qrz_reply_recentres_the_map() {
    let dir = tempfile::tempdir().unwrap();
    let rec = Rec::default();
    let mut h = qrz_app(&rec, dir.path());
    qrz_ready(&mut h);
    let moved = (Some((1.5, 2.5)), 3.0);
    let replies: [(usize, Result<GPoint, String>); 2] = [
        (0, Err("QRZ request failed".into())),
        (1, Ok(GPoint::new(50.02, 12.04))),
    ];
    for (n, reply) in replies {
        click_qrz(&mut h);
        let id = rec.0.borrow().qrz[n].0;
        h.state_mut()
            .wizard
            .as_mut()
            .unwrap()
            .move_user_camera(1.5, 2.5, 3.0);
        deliver_qrz(&mut h, id, reply);
        let w = h.state().wizard.as_ref().unwrap();
        assert_eq!(w.status, QRZ_FAILURE, "reply {n}");
        assert_eq!(w.user_camera(), moved, "reply {n} keeps the camera");
    }
    // a stale reply (the call changed meanwhile) is dropped and keeps the camera too
    click_qrz(&mut h);
    let id = rec.0.borrow().qrz[2].0;
    type_into_app_text(&mut h, "Callsign:", "te2st");
    h.state_mut()
        .wizard
        .as_mut()
        .unwrap()
        .move_user_camera(1.5, 2.5, 3.0);
    deliver_qrz(&mut h, id, Ok(GPoint::new(50.01, 10.02)));
    assert_eq!(h.state().wizard.as_ref().unwrap().user_camera(), moved);
    // the accepted position recentres
    type_into_app_text(&mut h, "Callsign:", "te1st");
    type_into_app_text(&mut h, "Locator:", "JO50AA");
    click_qrz(&mut h);
    let id = rec.0.borrow().qrz[3].0;
    h.state_mut()
        .wizard
        .as_mut()
        .unwrap()
        .move_user_camera(1.5, 2.5, 3.0);
    deliver_qrz(&mut h, id, Ok(GPoint::new(50.01, 10.02)));
    let w = h.state().wizard.as_ref().unwrap();
    assert_eq!(w.status, QRZ_SUCCESS);
    assert_ne!(w.user_camera(), moved, "recentred");
}

/// A lookup still waiting when the user leaves the User page is dropped (the C# lookup blocks the
/// page, so it never ends elsewhere): its reply changes nothing on a later page.
#[test]
fn qrz_reply_after_leaving_the_user_page_is_dropped() {
    for forward in [true, false] {
        let dir = tempfile::tempdir().unwrap();
        let rec = Rec::default();
        let mut h = qrz_app(&rec, dir.path());
        qrz_ready(&mut h);
        click_qrz(&mut h);
        let id = the_qrz_request(&rec);
        let w = h.state_mut().wizard.as_mut().unwrap();
        if forward {
            w.next().unwrap();
        } else {
            w.back();
        }
        assert_ne!(w.page, WizardPage::User);
        assert!(!w.qrz_pending(), "leaving the page drops the lookup");
        w.status = "a later page's text".into();
        let before = (w.draft.my_lat, w.draft.my_lon);
        h.run();
        deliver_qrz(&mut h, id, Ok(GPoint::new(50.01, 10.02)));
        let w = h.state_mut().wizard.as_mut().unwrap();
        assert_eq!(
            (w.draft.my_lat, w.draft.my_lon),
            before,
            "forward {forward}"
        );
        assert_eq!(w.status, "a later page's text", "forward {forward}");
        // back on the User page btn_QRZ is enabled
        w.page = WizardPage::User;
        h.run();
        assert!(!qrz_disabled(&h), "forward {forward}");
    }
}

#[test]
fn qrz_disabled_without_valid_call() {
    let dir = tempfile::tempdir().unwrap();
    let rec = Rec::default();
    let mut h = qrz_app(&rec, dir.path());
    assert!(qrz_disabled(&h), "no call");
    type_into_app_text(&mut h, "Callsign:", "x");
    assert!(qrz_disabled(&h), "an invalid call");
    click_qrz(&mut h);
    assert!(rec.0.borrow().qrz.is_empty());
    type_into_app_text(&mut h, "Callsign:", "te1st");
    assert!(!qrz_disabled(&h), "a valid call");
}

#[test]
fn qrz_disabled_while_pending() {
    let dir = tempfile::tempdir().unwrap();
    let rec = Rec::default();
    let mut h = qrz_app(&rec, dir.path());
    qrz_ready(&mut h);
    click_qrz(&mut h);
    let id = the_qrz_request(&rec);
    assert!(h.state().wizard.as_ref().unwrap().qrz_pending());
    assert!(qrz_disabled(&h), "pending");
    click_qrz(&mut h);
    assert_eq!(rec.0.borrow().qrz.len(), 1, "a second click starts nothing");
    deliver_qrz(&mut h, id, Ok(GPoint::new(50.01, 10.02)));
    assert!(!h.state().wizard.as_ref().unwrap().qrz_pending());
    assert!(!qrz_disabled(&h), "the reply clears it");
}

#[test]
fn qrz_reply_after_finish_is_dropped() {
    let dir = tempfile::tempdir().unwrap();
    let rec = Rec::default();
    let mut h = qrz_app(&rec, dir.path());
    qrz_ready(&mut h);
    click_qrz(&mut h);
    let id = the_qrz_request(&rec);
    let mut st = h.into_state();
    st.wizard.as_mut().unwrap().page = WizardPage::Finish;
    st.finish_wizard();
    let before = (st.settings.my_lat, st.settings.my_lon);
    st.deliver(ServiceEvent::QrzLookup {
        id,
        who: Who::My,
        position: Ok(GPoint::new(50.01, 10.02)),
    });
    assert_eq!((st.settings.my_lat, st.settings.my_lon), before);
}

/// The wizard on `wp_PlaneFeeds` after `setup`, drawn at 1366×768.
fn feeds_harness(
    setup: impl FnOnce(&mut WizardState),
) -> egui_kittest::Harness<'static, WizardState> {
    let mut w = fresh();
    w.page = WizardPage::Feed;
    setup(&mut w);
    let mut h = egui_kittest::Harness::builder()
        .with_size(eframe::egui::vec2(1366.0, 768.0))
        .build_ui_state(
            |ui, w: &mut WizardState| {
                let _ = w.show(ui, None);
            },
            w,
        );
    h.run();
    h
}

/// Pick `name` (a feed, or `[none]`) in the wizard combo of `slot`. The dropdown scrolls, so
/// the item is scrolled into view before it is clicked.
fn pick_wizard_feed(h: &mut egui_kittest::Harness<'static, WizardState>, slot: usize, name: &str) {
    use eframe::egui::accesskit::Role;
    use egui_kittest::kittest::Queryable;
    h.get_by_role_and_label(Role::ComboBox, &format!("Plane Feed {slot}:"))
        .click();
    h.run();
    h.get_by_role_and_label(Role::Button, name).scroll_to_me();
    h.run();
    h.get_by_role_and_label(Role::Button, name).click();
    h.run();
}

fn click_label(h: &mut egui_kittest::Harness<'static, WizardState>, text: &str) {
    use egui_kittest::kittest::Queryable;
    h.get_by_label(text).click();
    h.run();
}

fn slots(w: &WizardState) -> [String; 3] {
    [
        w.draft.feed.clone(),
        w.draft.feed2.clone(),
        w.draft.feed3.clone(),
    ]
}

#[test]
fn none_in_all_slots_blocks_next() {
    for empty in ["", "[none]"] {
        let mut w = fresh();
        w.page = WizardPage::Feed;
        w.draft.feed = empty.into();
        w.draft.feed2 = String::new();
        w.draft.feed3 = "[none]".into();
        assert!(!w.allow_next(), "{empty:?}");
        let e = w.next().unwrap_err();
        assert_eq!(e, "Select at least one plane feed");
        assert_eq!(w.status, e);
        assert_eq!(w.page, WizardPage::Feed);
    }
    // A name that is no registry feed does not count.
    let mut w = fresh();
    w.page = WizardPage::Feed;
    w.draft.feed = "NoSuchFeed".into();
    assert!(!w.allow_next());
    // Any one slot with a registry feed allows Next.
    for slot in 1..=3 {
        let mut w = fresh();
        w.page = WizardPage::Feed;
        w.draft.feed = String::new();
        w.draft.set_feed_slot(slot, "VRSWebServer".into());
        assert!(w.allow_next(), "slot {slot}");
        assert!(w.next().is_ok(), "slot {slot}");
        assert_eq!(w.page, WizardPage::Finish);
    }
}

#[test]
fn none_clears_slot() {
    let mut h = feeds_harness(|w| {
        w.draft.feed2 = "VRSWebServer".into();
    });
    pick_wizard_feed(&mut h, 1, "[none]");
    assert_eq!(slots(h.state()), ["", "VRSWebServer", ""]);
    pick_wizard_feed(&mut h, 2, "[none]");
    assert_eq!(slots(h.state()), ["", "", ""]);
    let e = h.state_mut().next().unwrap_err();
    assert_eq!(e, "Select at least one plane feed");
    pick_wizard_feed(&mut h, 3, "Readsb");
    assert_eq!(slots(h.state()), ["", "", "Readsb"]);
    assert!(h.state().allow_next());
}

#[test]
fn slot_two_disclaimer_sets_slot_two() {
    let mut h = feeds_harness(|_| {});
    pick_wizard_feed(&mut h, 2, "ADSBSupport");
    assert!(h.state().disclaimer_dlg.is_some(), "the disclaimer is open");
    assert_eq!(
        slots(h.state()),
        ["OpenSky", "", ""],
        "not set before Accept"
    );
    click_label(&mut h, "Accept");
    assert!(h.state().disclaimer_dlg.is_none());
    assert_eq!(slots(h.state()), ["OpenSky", "ADSBSupport", ""]);
    assert_eq!(h.state().draft.feeds_disclaimer_accepted, ["ADSBSupport"]);
    // Accepted once: slot 3 takes it at once.
    pick_wizard_feed(&mut h, 3, "ADSBSupport");
    assert!(h.state().disclaimer_dlg.is_none());
    assert_eq!(slots(h.state()), ["OpenSky", "ADSBSupport", "ADSBSupport"]);
}

#[test]
fn decline_keeps_slot() {
    let mut h = feeds_harness(|w| {
        w.draft.feed3 = "VRSWebServer".into();
    });
    pick_wizard_feed(&mut h, 3, "PublicBinCraft");
    assert!(h.state().disclaimer_dlg.is_some(), "the disclaimer is open");
    click_label(&mut h, "Decline");
    assert!(h.state().disclaimer_dlg.is_none());
    assert_eq!(slots(h.state()), ["OpenSky", "", "VRSWebServer"]);
    assert!(h.state().draft.feeds_disclaimer_accepted.is_empty());
    // Slot 1 too.
    pick_wizard_feed(&mut h, 1, "FlexJSON");
    click_label(&mut h, "Decline");
    assert_eq!(slots(h.state()), ["OpenSky", "", "VRSWebServer"]);
}

/// Walking every wizard page forward and back, all five models on, the elevation download off
/// and no tile store, makes no
/// request: no maintenance job (catalogue), no QRZ lookup, and no map gets a tile layer (plan
/// Review Focus 1).
#[test]
fn no_wizard_page_makes_network_requests() {
    use eframe::egui;
    use egui_kittest::kittest::Queryable;
    let dir = tempfile::tempdir().unwrap();
    let rec = Rec::default();
    let settings = Settings {
        elevation_enabled: as_settings::ElevationEnabled {
            globe: true,
            srtm3: true,
            srtm1: true,
            aster3: true,
            aster1: true,
        },
        ..Settings::default()
    };
    let mut st = app(settings, &rec, &dir.path().join("settings.toml"));
    st.startup();
    {
        // What Next needs on every page: the terms accepted, TE1ST in JO50AA, one feed.
        let w = st.wizard.as_mut().expect("first run");
        assert_eq!(w.page, WizardPage::Terms);
        w.terms_accepted = true;
        // the model pages load their catalogue while the elevation download is on
        w.draft.gui.elevation_download = false;
        w.draft.my_call = "TE1ST".into();
        (w.draft.my_lat, w.draft.my_lon) = (50.020_833_333_333_336, 10.041_666_666_666_666);
        w.draft.feed = "OpenSky".into();
    }
    let mut h = egui_kittest::Harness::builder()
        .with_size(egui::vec2(1366.0, 768.0))
        .build_ui_state(
            |ui, st: &mut AppState| {
                if let Some(w) = st.wizard.as_mut() {
                    let _ = w.show(ui, None);
                }
                st.wizard_requests();
            },
            st,
        );
    let assert_quiet = |h: &egui_kittest::Harness<'static, AppState>, at: &str| {
        let l = rec.0.borrow();
        assert!(l.maint.is_empty(), "a job at {at}: {:?}", l.maint);
        assert!(l.qrz.is_empty(), "a QRZ lookup at {at}");
        let w = h.state().wizard.as_ref().expect("the wizard is open");
        assert!(!w.area_has_tile_layer(), "gm_Coverage has a layer at {at}");
        assert!(!w.coverage_has_tile_layer(), "gm_<M> has a layer at {at}");
        assert!(!w.user_has_tile_layer(), "gm_Callsign has a layer at {at}");
    };
    let page =
        |h: &egui_kittest::Harness<'static, AppState>| h.state().wizard.as_ref().unwrap().page;
    h.run();
    let mut seen = vec![page(&h)];
    assert_quiet(&h, "Terms");
    while page(&h) != WizardPage::Finish {
        h.get_by_role_and_label(egui::accesskit::Role::Button, "Next")
            .click();
        h.run();
        let p = page(&h);
        assert!(!seen.contains(&p), "Next did not move from {p:?}");
        seen.push(p);
        assert_quiet(&h, &format!("{p:?} forward"));
    }
    assert_eq!(seen.len(), WizardPage::ALL.len(), "{seen:?}");
    // Back retraces the forward pages in reverse, one click each (bounded: a cycle fails).
    for &want in seen.iter().rev().skip(1) {
        let before = page(&h);
        h.get_by_role_and_label(egui::accesskit::Role::Button, "Back")
            .click();
        h.run();
        assert_eq!(page(&h), want, "Back from {before:?}");
        assert_quiet(&h, &format!("{want:?} back"));
    }
    assert_eq!(page(&h), WizardPage::Terms);
}
