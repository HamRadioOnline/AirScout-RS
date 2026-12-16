//! The whole-dialog gate of Phase 5 (Task 25): every ported dialog against its Designer
//! reference, its allowlist and the fit rules at every render setting, and every dialog opened
//! through its normal opener without a network request.
//!
//! The layout cases draw each dialog through its adapter (`gui_ref::adapters`); the route cases
//! open it in the app shell with `CountingServices` and a localhost tile server.
mod gui_ref;

use airscout::analysis::AnalysisJob;
use airscout::app::{BottomTab, ControlTab, MapTab};
use airscout::history::HistoryData;
use airscout::jobs::JobEvent;
use airscout::maintenance::{DbId, MaintenanceJob};
use airscout::ui::dialogs::{
    cleanup, db_maintenance, delete_station, disclaimer, history_url, map_provider, map_station,
    obstructions, plane_history, set_time, traffic, watchlist,
};
use airscout::ui::forms::trace;
use airscout::ui::options::OptionsTab;
use as_aircraft::{PlaneCategory, PlaneInfo};
use as_geo::maidenhead::{self, PositionInRectangle};
use as_settings::{ElevationEnabled, Settings, WatchlistItem};
use chrono::{TimeZone, Utc};
use eframe::egui::accesskit::Role;
use eframe::egui::{self, vec2, Event, Modifiers, Pos2, Vec2};
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::Harness;
use gui_ref::adapters::{self as ad, Adapter, DialogObservation, ThemedObservation};
use gui_ref::contrast::{low_contrast, LowText};
use gui_ref::dialog::{fit_failures, inside, rect_of, settled, RENDER_SETTINGS};
use gui_ref::fidelity::{assert_allowlist, assert_window};
use gui_ref::shell::{root_shell, shell, tile_server, Call, Shell, TileServer};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

/// One adapter per ported window: the twenty Phase 5 sections minus the two dead-code windows
/// (`AircraftDatabaseMaintenanceDlg`, `ScoutBaseDatabaseMaintenanceDlg`). `HorizonDlg` is drawn
/// in its stored plot view, a chart mode.
const DIALOGS: [(&str, Adapter); 18] = [
    ("LicenseDlg", ad::observe_license_dlg),
    ("ElevationCopyrightDlg", ad::observe_elevation_copyright_dlg),
    (
        "PlaneFeedDisclaimerDlg",
        ad::observe_plane_feed_disclaimer_dlg,
    ),
    ("MapProviderDlg", ad::observe_map_provider_dlg),
    ("SetTimeDlg", ad::observe_set_time_dlg),
    ("HistoryFromURLDlg", ad::observe_history_from_url_dlg),
    ("CleanupDlg", ad::observe_cleanup_dlg),
    ("LocalObstructionsDlg", ad::observe_local_obstructions_dlg),
    (
        "DatabaseMaintenanceDlg",
        ad::observe_database_maintenance_dlg,
    ),
    ("DatabaseEditDlg", ad::observe_database_edit_dlg),
    (
        "DeleteSingleStationDlg",
        ad::observe_delete_single_station_dlg,
    ),
    ("PlaneFeedSettingsDlg", ad::observe_plane_feed_settings_dlg),
    ("WatchlistDlg", ad::observe_watchlist_dlg),
    ("PlaneHistoryDlg", ad::observe_plane_history_dlg),
    ("CrossingHistoryDlg", ad::observe_crossing_history_dlg),
    ("TrafficDlg", ad::observe_traffic_dlg),
    ("MapStationDlg", ad::observe_map_station_dlg),
    ("HorizonDlg", ad::observe_horizon_dlg),
];

/// Overlaps the fit gate accepts: `(window, control, control)`. Empty under Decision 11
/// option 1: Traffic and Horizon correct their overlapping rectangles (D-062).
const FIT_EXCEPTIONS: &[(&str, &str, &str)] = &[];

/// The fit exceptions of `window`, as [`fit_failures`] takes them.
fn exceptions(window: &str) -> Vec<(&'static str, &'static str)> {
    FIT_EXCEPTIONS
        .iter()
        .filter(|(w, _, _)| *w == window)
        .map(|&(_, a, b)| (a, b))
        .collect()
}

/// Every adapter at every render setting, drawn once for all layout cases.
fn observations() -> &'static [(String, DialogObservation)] {
    static ALL: OnceLock<Vec<(String, DialogObservation)>> = OnceLock::new();
    ALL.get_or_init(|| {
        let mut out = Vec::new();
        for (window, adapter) in DIALOGS {
            for (size, ppp) in RENDER_SETTINGS {
                let o = adapter(size, ppp);
                assert_eq!(
                    o.window, window,
                    "the adapter of {window} observes {}",
                    o.window
                );
                out.push((format!("{window} at {size:?} ppp {ppp}"), o));
            }
        }
        out
    })
}

#[test]
fn every_dialog_matches_designer() {
    for (at, o) in observations() {
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            assert_window(o.window, &o.trace)
        }));
        assert!(result.is_ok(), "{at}: see the mismatches above");
    }
}

/// The low-contrast texts of `o` outside its maps (map content) and disabled widgets, against
/// the panel fill.
fn dialog_low(o: &ThemedObservation) -> Vec<LowText> {
    let mut skip = ad::map_rects(&o.observation.trace);
    skip.extend(o.disabled.iter().copied());
    low_contrast(&o.output, o.visuals.panel_fill, &skip)
}

#[test]
fn every_dialog_is_readable_in_dark_mode() {
    let mut low = Vec::new();
    for (window, adapter) in DIALOGS {
        let o = ad::observe_in(adapter, vec2(1366.0, 768.0), 1.0, egui::Theme::Dark);
        assert_eq!(o.observation.window, window);
        assert!(o.visuals.dark_mode, "{window}");
        low.extend(dialog_low(&o).into_iter().map(|l| (window, l)));
    }
    assert!(low.is_empty(), "{low:#?}");
}

/// The dialog states that draw colours the default observations do not: the enabled Delete
/// button with a failure text.
#[test]
fn dialog_states_are_readable_in_dark_mode() {
    fn delete_enabled(size: Vec2, ppp: f32) -> DialogObservation {
        ad::observe_delete_single_station_dlg_with(size, ppp, |d| {
            d.found = vec![("TE1ST".into(), "JO50AA".into())];
            d.call = "TE1ST".into();
            d.loc = "JO50AA".into();
            d.error = Some("a maintenance job is running".into());
        })
    }
    let o = ad::observe_in(delete_enabled, vec2(1366.0, 768.0), 1.0, egui::Theme::Dark);
    assert!(o.visuals.dark_mode);
    let delete = rect_of(&o.observation.trace, "btn_Delete");
    assert!(
        !o.disabled.iter().any(|r| r.contains(delete.center())),
        "the Delete button is enabled"
    );
    let low = dialog_low(&o);
    assert!(low.is_empty(), "{low:#?}");
}

thread_local! {
    /// The data scale of the populated plots of [`populated_plots_are_readable_in_dark_mode`].
    static PLOT_SCALE: std::cell::Cell<f64> = const { std::cell::Cell::new(1.0) };
}

/// Crossing counts over a span and a height that grow with `scale`.
fn scaled_crossings(scale: f64) -> airscout::crossing_history::CrossingResult {
    use as_propagation::{PathParams, PropagationPath};
    let path = PropagationPath::new(
        PathParams {
            lat1: 50.0,
            lon1: 8.0,
            h1: 300.0,
            lat2: 50.0,
            lon2: 9.0,
            h2: 300.0,
            qrg_ghz: 10.368,
            radius_km: 8000.0,
            f1_clearance: 0.6,
            step_width_m: 1000.0,
            local_obstruction: f64::MIN,
        },
        0.0,
        0.0,
        true,
    );
    let t0 = Utc.with_ymd_and_hms(2026, 11, 29, 12, 0, 0).unwrap();
    let at = |k: i64| t0 + chrono::Duration::seconds((k as f64 * 30.0 * scale) as i64);
    let n = |k: i64| (k as f64 * scale) as u32;
    airscout::crossing_history::CrossingResult {
        crossings: Vec::new(),
        count_hi: (0..20).map(|k| (at(k), n(k))).collect(),
        count_lo: (0..20).map(|k| (at(k), n(20 - k))).collect(),
        path,
    }
}

/// Review (Ruling E): the populated Crossing History and Cartesian Horizon plots keep their tick
/// labels readable in dark mode at two window sizes over a sweep of data scales, so some label
/// spacings fall in egui_plot's fade band.
#[test]
fn populated_plots_are_readable_in_dark_mode() {
    use airscout::ui::dialogs::horizon::{HorizonState, PlotMode};
    fn crossing(size: Vec2, ppp: f32) -> DialogObservation {
        let scale = PLOT_SCALE.get();
        ad::observe_crossing_history_dlg_with(size, ppp, |d, _| {
            d.set_result(scaled_crossings(scale));
            d.status = "Calculation done.".into();
        })
    }
    fn horizon(size: Vec2, ppp: f32) -> DialogObservation {
        let scale = PLOT_SCALE.get();
        ad::observe_horizon_dlg_with(PlotMode::Cartesian, size, ppp, |d| {
            d.state = HorizonState::Running;
            for az in 0..360usize {
                let a = (az as f64).to_radians();
                let point = as_propagation::HorizonPoint {
                    dist: scale * (2.0 + a.sin()),
                    eps_min: (scale / 50.0 * a.cos()).to_radians(),
                    elv: 5,
                };
                d.on_point(d.id, az, point);
            }
        })
    }
    let mut low = Vec::new();
    for size in [vec2(1366.0, 768.0), vec2(900.0, 600.0)] {
        for step in 0..12 {
            PLOT_SCALE.set(1.5 * 1.35f64.powi(step));
            for adapter in [crossing as Adapter, horizon] {
                let o = ad::observe_in(adapter, size, 1.0, egui::Theme::Dark);
                assert!(o.visuals.dark_mode);
                let window = o.observation.window;
                low.extend(dialog_low(&o).into_iter().map(|l| (window, size, step, l)));
            }
        }
    }
    assert!(low.is_empty(), "{low:#?}");
}

#[test]
fn every_dialog_keeps_its_layout_in_light_mode() {
    for (window, adapter) in DIALOGS {
        for (size, ppp) in RENDER_SETTINGS {
            let o = ad::observe_in(adapter, size, ppp, egui::Theme::Light);
            assert!(!o.visuals.dark_mode, "{window}");
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                assert_window(window, &o.observation.trace)
            }));
            assert!(
                result.is_ok(),
                "{window} at {size:?} ppp {ppp}: see the mismatches above"
            );
        }
    }
}

#[test]
fn every_dialog_allowlist_only_deviations() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/gui-reference");
    let mut checked = 0;
    for (window, _) in DIALOGS {
        if dir.join(format!("{window}.allow.json")).exists() {
            assert_allowlist(window);
            checked += 1;
        }
    }
    // The Phase 5 windows with an allowlist (Tasks 5-24).
    assert_eq!(checked, 13, "allowlists checked");
}

#[test]
fn every_dialog_fits_or_scrolls() {
    for (at, o) in observations() {
        let f = &o.frame;
        assert!(
            inside(f.outer, f.viewport),
            "{at}: the frame {:?} leaves the viewport {:?}",
            f.outer,
            f.viewport
        );
        // The bottom-right Designer control: the drawn control of the reference with the
        // lowest, then rightmost, bottom-right corner.
        let reference = gui_ref::load(o.window);
        let last = o
            .trace
            .iter()
            .filter(|e| {
                e.name != "$this"
                    && reference
                        .controls
                        .iter()
                        .any(|c| c.name == e.name && c.location.is_some())
            })
            .max_by(|a, b| {
                (a.rect.max.y, a.rect.max.x)
                    .partial_cmp(&(b.rect.max.y, b.rect.max.x))
                    .expect("finite rects")
            })
            .unwrap_or_else(|| panic!("{at}: no Designer control drawn"));
        let r = last.rect;
        let sv = f.scroll_viewport;
        assert!(
            inside(r, f.client),
            "{at}: `{}` {r:?} lies outside the client {:?}",
            last.name,
            f.client
        );
        assert!(
            sv.width() > 0.0 && sv.height() > 0.0,
            "{at}: the visible part {sv:?} is empty"
        );
        if !ad::oversized(f) {
            assert!(
                inside(r, sv),
                "{at}: `{}` {r:?} is hidden in an unscrolled client ({sv:?})",
                last.name
            );
            continue;
        }
        // Reachable by scrolling: after the mouse wheel drove the frame's scroll area to its
        // end on both axes, the bottom-right corner of the control lies in the effective clip
        // rect (the visible part inside the frame and the window). This also holds for a
        // control larger than the visible part (the docked `rtb_Copyright` at 900×600).
        let (trace, sf) = &o.scrolled;
        let corner = trace
            .iter()
            .filter(|e| e.name == last.name)
            .map(|e| e.rect.max)
            .max_by(|a, b| (a.y, a.x).partial_cmp(&(b.y, b.x)).expect("finite rects"))
            .unwrap_or_else(|| panic!("{at}: `{}` is not drawn after scrolling", last.name));
        let clip = sf
            .scroll_viewport
            .intersect(sf.outer)
            .intersect(sf.viewport)
            .expand(0.5);
        assert!(
            clip.contains(corner),
            "{at}: after scrolling to the end, the corner {corner:?} of `{}` lies outside the \
             visible part {clip:?} (client {:?})",
            last.name,
            sf.client
        );
    }
}

#[test]
fn no_dialog_text_wraps_elides_or_overlaps() {
    for (at, o) in observations() {
        let fails = fit_failures(o.window, &o.trace, &o.fits, &exceptions(o.window));
        assert!(fails.is_empty(), "{at}: {fails:#?}");
    }
}

#[test]
fn dead_code_dialogs_are_not_ported() {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/gui-reference/gaps.md");
    let body = std::fs::read_to_string(path).expect("gaps.md");
    for window in [
        "AircraftDatabaseMaintenanceDlg",
        "ScoutBaseDatabaseMaintenanceDlg",
    ] {
        let heading = format!("## {window}");
        let mut lines = body.lines().skip_while(|l| *l != heading);
        assert_eq!(lines.next(), Some(heading.as_str()), "no section {window}");
        let rows: Vec<&str> = lines
            .take_while(|l| !l.starts_with("## "))
            .filter(|l| {
                l.starts_with('|') && !l.starts_with("| Control ") && !l.starts_with("|---")
            })
            .collect();
        assert!(!rows.is_empty(), "{window} has no rows");
        for row in rows {
            let rust = row.split('|').nth(5).map(str::trim);
            assert_eq!(rust, Some("not ported: dead code"), "{window}: {row}");
        }
    }
}

// ---- the routes

/// One dialog opened through its normal opener on [`shell`].
struct Route {
    window: &'static str,
    /// The settings the shell starts with.
    settings: fn() -> Settings,
    /// The setup, then `calls.mark()`, then the opener's own action.
    open: fn(&mut Shell),
    /// The caption the open dialog shows (a prefix for the runtime captions).
    caption: &'static str,
    /// The local jobs after the mark, by kind and in order ([`kind`]).
    local: &'static [&'static str],
    /// The probe the window's map records.
    map: Option<&'static str>,
    /// The enabled text fields of the dialog that take the typed `x` (disabled fields, such as
    /// the offline time while online mode is on or the plane combos before the lists arrive,
    /// are skipped).
    typed: usize,
}

/// The routes of [`no_dialog_makes_network_requests`]. Cleanup has its own route on
/// [`root_shell`] (no services, so no calls at all).
const ROUTES: &[Route] = &[
    Route {
        window: "LicenseDlg",
        settings: Settings::default,
        open: open_license,
        caption: "LicenseDlg",
        local: &[],
        map: None,
        typed: 0,
    },
    Route {
        window: "ElevationCopyrightDlg",
        settings: Settings::default,
        open: open_copyright,
        caption: "GLOBE Copyright Information",
        local: &[],
        map: None,
        typed: 0,
    },
    Route {
        window: "PlaneFeedDisclaimerDlg",
        settings: Settings::default,
        open: open_disclaimer,
        caption: disclaimer::CAPTION,
        local: &[],
        map: None,
        typed: 0,
    },
    Route {
        window: "MapProviderDlg",
        settings: Settings::default,
        open: open_map_provider,
        caption: map_provider::CAPTION,
        local: &[],
        map: None,
        typed: 0,
    },
    Route {
        window: "SetTimeDlg",
        settings: Settings::default,
        open: open_set_time,
        caption: set_time::CAPTION,
        local: &[],
        map: None,
        typed: 0,
    },
    Route {
        window: "HistoryFromURLDlg",
        settings: Settings::default,
        open: open_history_url,
        caption: history_url::CAPTION,
        local: &[],
        map: None,
        typed: 4,
    },
    Route {
        window: "LocalObstructionsDlg",
        settings: Settings::default,
        open: open_obstructions,
        caption: obstructions::CAPTION,
        local: &[],
        map: None,
        typed: 36,
    },
    Route {
        window: "DatabaseMaintenanceDlg",
        settings: Settings::default,
        open: open_db_maintenance,
        caption: "ScoutBase Station Database",
        local: &["run_maintenance(Tables(Stations))"],
        map: None,
        typed: 0,
    },
    Route {
        window: "DatabaseEditDlg",
        settings: Settings::default,
        open: open_db_edit,
        caption: db_maintenance::EDIT_CAPTION,
        local: &["run_maintenance(View(Stations, Test))"],
        map: None,
        typed: 1,
    },
    Route {
        window: "DeleteSingleStationDlg",
        settings: Settings::default,
        open: open_delete_station,
        caption: delete_station::CAPTION,
        local: &[],
        map: None,
        typed: 1,
    },
    Route {
        window: "PlaneFeedSettingsDlg",
        settings: Settings::default,
        open: open_feed_settings,
        caption: "OpenSky",
        local: &[],
        map: None,
        typed: 4,
    },
    Route {
        window: "WatchlistDlg",
        settings: watchlist_settings,
        open: open_watchlist_main,
        caption: watchlist::CAPTION,
        local: &["load_stations"],
        map: None,
        typed: 2,
    },
    Route {
        window: "WatchlistDlg",
        settings: watchlist_settings,
        open: open_watchlist_options,
        caption: watchlist::CAPTION,
        local: &["load_stations"],
        map: None,
        typed: 2,
    },
    Route {
        window: "PlaneHistoryDlg",
        settings: stations,
        open: open_plane_history,
        caption: plane_history::CAPTION,
        local: &["run_analysis(PlaneLists)"],
        map: None,
        typed: 0,
    },
    Route {
        window: "CrossingHistoryDlg",
        settings: stations,
        open: open_crossing_history,
        caption: "Path Crossing History: TE1ST >>> TE2ST",
        local: &[],
        map: None,
        typed: 1,
    },
    Route {
        window: "TrafficDlg",
        settings: stations,
        open: open_traffic,
        caption: traffic::CAPTION,
        local: &[],
        map: Some("gm_Options_Traffic"),
        typed: 3,
    },
    Route {
        window: "MapStationDlg",
        settings: stations,
        open: open_map_station,
        caption: map_station::CAPTION,
        local: &["request_point_elevation"],
        map: Some("gm_Callsign"),
        typed: 6,
    },
    Route {
        window: "MapStationDlg",
        settings: station_overlay,
        open: open_map_station,
        caption: map_station::CAPTION,
        local: &["request_point_elevation", "run_maintenance(ElevationGrid)"],
        map: Some("gm_Callsign"),
        typed: 6,
    },
    Route {
        window: "HorizonDlg",
        settings: horizon_one_model,
        open: open_horizon,
        caption: "Radio Horizon of TE1ST",
        local: &["request_point_elevation", "request_point_elevation"],
        map: Some("gm_Horizon"),
        typed: 0,
    },
    Route {
        window: "HorizonDlg",
        settings: horizon_no_model,
        open: open_horizon,
        caption: "Radio Horizon of TE1ST",
        local: &[],
        map: Some("gm_Horizon"),
        typed: 0,
    },
];

/// The shell size of the routes: every dialog fits without scrolling, so each of its fields
/// can be clicked.
const SIZE: Vec2 = vec2(1400.0, 900.0);

/// The kind of a recorded local job: its method, with the job's variant for the job runners
/// (only the variant and the database, never positions or call signs). The variants the routes
/// expect are matched directly; any other job gets a fixed label.
fn kind(c: &Call) -> String {
    if let Some(job) = c.maintenance() {
        return match job {
            MaintenanceJob::Tables(db) => format!("run_maintenance(Tables({db:?}))"),
            MaintenanceJob::View(db, table) => format!("run_maintenance(View({db:?}, {table}))"),
            MaintenanceJob::ElevationGrid { .. } => "run_maintenance(ElevationGrid)".into(),
            _ => "run_maintenance(unexpected)".into(),
        };
    }
    if let Some(job) = c.analysis() {
        return match job {
            AnalysisJob::PlaneLists { .. } => "run_analysis(PlaneLists)".into(),
            _ => "run_analysis(unexpected)".into(),
        };
    }
    c.name.to_string()
}

fn centre(loc: &str) -> (f64, f64) {
    maidenhead::lat_lon_from_loc(loc, PositionInRectangle::MiddleMiddle).expect("locator")
}

/// TE1ST at the centre of JO50AA (a 6-character position) and TE2ST at the centre of JO60AA.
fn stations() -> Settings {
    let (my_lat, my_lon) = centre("JO50AA");
    let (dx_lat, dx_lon) = centre("JO60AA");
    Settings {
        my_call: "TE1ST".into(),
        my_lat,
        my_lon,
        dx_call: "TE2ST".into(),
        dx_lat,
        dx_lon,
        ..Settings::default()
    }
}

/// [`stations`] with My at a 10-character position and the elevation overlay on.
fn station_overlay() -> Settings {
    let mut s = stations();
    s.my_lat = 50.012_345_6;
    s.my_lon = 10.012_345_6;
    s.gui.stations_map_overlay_elevation = true;
    s.gui.locator_max_length = 10;
    s
}

fn no_models() -> ElevationEnabled {
    ElevationEnabled {
        globe: false,
        srtm3: false,
        srtm1: false,
        aster3: false,
        aster1: false,
    }
}

/// [`stations`] in the horizon's Map mode with GLOBE alone enabled.
fn horizon_one_model() -> Settings {
    let mut s = stations();
    s.gui.horizon_plot_map = true;
    s.elevation_enabled = ElevationEnabled {
        globe: true,
        ..no_models()
    };
    s
}

/// [`horizon_one_model`] with every model off.
fn horizon_no_model() -> Settings {
    let mut s = horizon_one_model();
    s.elevation_enabled = no_models();
    s
}

/// The watchlist TE1ST.
fn watchlist_settings() -> Settings {
    let mut s = Settings::default();
    s.watchlist.0.push(WatchlistItem {
        call: "TE1ST".into(),
        loc: "JO50AA".into(),
        ..WatchlistItem::default()
    });
    s
}

fn mark(sh: &mut Shell) {
    sh.calls.borrow_mut().mark();
}

/// Whether `node` lies inside a modal (Options or a dialog).
fn in_dialog<'a>(node: &impl NodeT<'a>) -> bool {
    let mut cur = node.parent();
    while let Some(p) = cur {
        if p.accesskit_node().role() == Role::Dialog {
            return true;
        }
        cur = p.parent();
    }
    false
}

fn click_button(sh: &mut Shell, label: &str) {
    sh.harness
        .get_by_role_and_label(Role::Button, label)
        .click();
    sh.settle();
}

fn open_license(sh: &mut Shell) {
    sh.open_options(OptionsTab::Info);
    mark(sh);
    click_button(sh, "Click here to see the complete license information.");
}

fn open_copyright(sh: &mut Shell) {
    sh.open_options(OptionsTab::Globe);
    mark(sh);
    sh.harness
        .query_all_by_role(Role::Button)
        .find(|n| {
            n.accesskit_node()
                .label()
                .is_some_and(|l| l.contains("Copyright"))
        })
        .expect("the GLOBE copyright button")
        .click();
    sh.settle();
}

/// Pick ADSBSupport, a feed with a disclaimer that is not accepted, in the slot 1 combo.
fn open_disclaimer(sh: &mut Shell) {
    sh.open_options(OptionsTab::Planes);
    sh.harness
        .get_by_role_and_label(Role::ComboBox, "Plane Feed 1:")
        .click();
    sh.settle();
    mark(sh);
    click_button(sh, "ADSBSupport");
}

fn open_map_provider(sh: &mut Shell) {
    sh.open_options(OptionsTab::Map);
    mark(sh);
    sh.harness
        .get_by(|n| {
            n.role() == Role::ComboBox
                && n.label()
                    .is_some_and(|l| l.starts_with("You can select different map provider"))
        })
        .click();
    sh.settle();
}

/// Not playing (PAUSE): a double-click on `tb_UTC`.
fn open_set_time(sh: &mut Shell) {
    sh.settle();
    assert!(!sh.state().is_playing());
    let utc = rect_of(&trace::take(&sh.harness.ctx), "tb_UTC").center();
    mark(sh);
    let events = &mut sh.harness.input_mut().events;
    events.push(Event::PointerMoved(utc));
    for pressed in [true, false, true, false] {
        events.push(Event::PointerButton {
            pos: utc,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        });
    }
    sh.settle();
}

fn plane(t: i64) -> PlaneInfo {
    PlaneInfo::new(
        Utc.with_ymd_and_hms(2024, 5, 1, 12, 0, 0).unwrap() + chrono::Duration::seconds(t),
        "TE1ST",
        "",
        "AAAAAA",
        50.0,
        8.0,
        90.0,
        30000.0,
        400.0,
        "A320",
        "Airbus",
        "A320",
        PlaneCategory::Medium,
    )
}

/// HISTORY on the Analysis tab with two positions loaded.
fn history(sh: &mut Shell) {
    assert!(sh.state().set_bottom_tab(BottomTab::Analysis));
    sh.state().enter_history().expect("HISTORY");
    sh.settle();
    let id = sh
        .calls
        .borrow()
        .last_analysis(|j| matches!(j, AnalysisJob::LoadHistory { .. }))
        .expect("HISTORY loads the history");
    let positions = vec![plane(0), plane(60)];
    sh.answer(
        id,
        JobEvent::HistoryLoaded(Box::new(HistoryData {
            oldest: Some(positions[0].time),
            youngest: Some(positions[1].time),
            count: 2,
            positions,
        })),
    );
}

fn open_history_url(sh: &mut Shell) {
    history(sh);
    mark(sh);
    click_button(sh, "Load History from URL");
}

fn open_plane_history(sh: &mut Shell) {
    history(sh);
    mark(sh);
    click_button(sh, "Export Plane History");
}

fn open_crossing_history(sh: &mut Shell) {
    history(sh);
    mark(sh);
    click_button(sh, "Crossing History");
}

fn open_traffic(sh: &mut Shell) {
    history(sh);
    mark(sh);
    click_button(sh, "Show All Traffic");
}

/// The obstruction is in the elevation database, so "Manage" opens the dialog.
fn open_obstructions(sh: &mut Shell) {
    *sh.obstruction.borrow_mut() = Some(ad::stored_obstruction());
    sh.open_options(OptionsTab::Stations);
    mark(sh);
    click_button(sh, "Manage");
}

fn open_db_maintenance(sh: &mut Shell) {
    sh.open_options(OptionsTab::Database);
    mark(sh);
    ad::click_database_maintenance(sh);
}

/// The maintenance route with its table read answered; after the mark "View" on the `Test` row,
/// Yes, and the `View` job answered, so "Edit Database" is shown.
fn open_db_edit(sh: &mut Shell) {
    sh.open_options(OptionsTab::Database);
    ad::click_database_maintenance(sh);
    let id = sh
        .calls
        .borrow()
        .last_maintenance(|j| matches!(j, MaintenanceJob::Tables(_)))
        .expect("the table read");
    sh.answer(
        id,
        JobEvent::Tables(DbId::Stations, ad::maintenance_tables()),
    );
    mark(sh);
    ad::view_test_table(sh, ad::view_event());
}

fn open_delete_station(sh: &mut Shell) {
    sh.open_options(OptionsTab::Database);
    mark(sh);
    click_button(sh, "Delete Single Station");
}

/// The settings button of slot 1 (OpenSky by default).
fn open_feed_settings(sh: &mut Shell) {
    sh.open_options(OptionsTab::Planes);
    mark(sh);
    sh.harness
        .get_all_by_role_and_label(Role::Button, "Settings")
        .next()
        .expect("the slot 1 Settings button")
        .click();
    sh.settle();
}

/// "Manage Watchlist" of the main window's Multi tab.
fn open_watchlist_main(sh: &mut Shell) {
    sh.state().control_tab = ControlTab::Multi;
    sh.settle();
    mark(sh);
    click_button(sh, "Manage Watchlist");
}

/// "Manage Watchlist" of the Options Watchlist tab.
fn open_watchlist_options(sh: &mut Shell) {
    sh.open_options(OptionsTab::Watchlist);
    mark(sh);
    sh.harness
        .query_all_by_role_and_label(Role::Button, "Manage Watchlist")
        .find(in_dialog)
        .expect("the Options Manage Watchlist button")
        .click();
    sh.settle();
}

/// My's station map button of the Options Stations tab.
fn open_map_station(sh: &mut Shell) {
    sh.open_options(OptionsTab::Stations);
    mark(sh);
    sh.harness
        .query_all_by_label("\nMap")
        .next()
        .expect("My's map button")
        .click();
    sh.settle();
}

/// My's "Radio Horizon" button of the Options Stations tab.
fn open_horizon(sh: &mut Shell) {
    sh.open_options(OptionsTab::Stations);
    mark(sh);
    sh.harness
        .query_all_by_label("Radio Horizon")
        .next()
        .expect("My's horizon button")
        .click();
    sh.settle();
}

/// The modal node that holds the caption label starting with `caption`, if it is shown.
fn dialog_node<S>(h: &Harness<'static, S>, caption: &str) -> Option<u128> {
    let label = h.query_all_by_role(Role::Label).find(|n| {
        n.accesskit_node()
            .value()
            .is_some_and(|v| v.starts_with(caption))
    })?;
    let mut cur = label.parent();
    while let Some(p) = cur {
        if p.accesskit_node().role() == Role::Dialog {
            return Some(u128::from(p.accesskit_node().id()));
        }
        cur = p.parent();
    }
    None
}

/// Whether `node` lies inside the node `dialog`.
fn below<'a>(node: &impl NodeT<'a>, dialog: u128) -> bool {
    let mut cur = node.parent();
    while let Some(p) = cur {
        if u128::from(p.accesskit_node().id()) == dialog {
            return true;
        }
        cur = p.parent();
    }
    false
}

/// Click each enabled text field of the dialog with `caption` and type `x` into it; the number
/// of fields that took the focus.
fn type_x_everywhere<S>(h: &mut Harness<'static, S>, caption: &str) -> usize {
    let dialog = dialog_node(h, caption).expect("the dialog is shown");
    let fields: Vec<u128> = h
        .query_all_by(|n| {
            matches!(
                n.role(),
                Role::TextInput | Role::MultilineTextInput | Role::PasswordInput | Role::SpinButton
            ) && !n.is_disabled()
        })
        .filter(|n| below(n, dialog))
        .map(|n| u128::from(n.accesskit_node().id()))
        .collect();
    let mut typed = 0;
    for id in fields {
        h.get_by(|n| u128::from(n.id()) == id).click();
        h.step();
        h.step();
        if let Some(focused) = h
            .query_all_by(|n| u128::from(n.id()) == id)
            .find(|n| n.accesskit_node().is_focused())
        {
            focused.type_text("x");
            typed += 1;
        }
        h.step();
        h.step();
    }
    typed
}

/// Press the map `name` once, away from its centre (a station needle), and release.
fn press_map(sh: &mut Shell, name: &str) {
    sh.settle();
    let map = rect_of(&trace::take(&sh.harness.ctx), name);
    let p: Pos2 = map.center() + vec2(60.0, 40.0);
    sh.harness.hover_at(p);
    sh.harness.step();
    for pressed in [true, false] {
        sh.harness.event(Event::PointerButton {
            pos: p,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        });
        sh.harness.step();
    }
    sh.settle();
}

/// Run passes for `secs` seconds of wall time, so a tile fetch that a map started would arrive.
fn run_for(sh: &mut Shell, secs: f32) {
    let until = Instant::now() + Duration::from_secs_f32(secs);
    while Instant::now() < until {
        sh.harness.step();
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// While the main map may not download tiles (no HTTP cache in `AppState::tile_policy`, as in
/// the test shell), no dialog contacts the network and every dialog map stays cache-only, even
/// with a tile cache directory on disk; it still shows the provider credit over its cached
/// layer.
#[test]
fn no_dialog_makes_network_requests() {
    let mut failures = Vec::new();
    for route in ROUTES {
        let server = tile_server();
        let mut sh = shell((route.settings)(), SIZE);
        point_at(&mut sh, &server);
        assert!(airscout::tiles::tiles_cache_dir(sh.data_dir.path()).is_dir());
        assert!(
            !sh.state().tile_policy.may_download(),
            "the main map downloads"
        );
        (route.open)(&mut sh);
        for _ in 0..10 {
            sh.harness.step();
        }
        let at = format!("{} ({})", route.window, route.caption);
        if dialog_node(&sh.harness, route.caption).is_none() {
            failures.push(format!("{at}: the route did not open the dialog"));
            continue;
        }
        let typed = type_x_everywhere(&mut sh.harness, route.caption);
        if typed != route.typed {
            failures.push(format!(
                "{at}: typed into {typed} fields, expected {}",
                route.typed
            ));
        }
        sh.settle();
        if let Some(name) = route.map {
            run_for(&mut sh, 1.0);
            press_map(&mut sh, name);
            run_for(&mut sh, 0.5);
            sh.harness.step();
            let probes = airscout::tiles::take_map_probes(&sh.harness.ctx);
            if !probes
                .iter()
                .any(|p| p.name == name && p.url == server.url && p.cached_only)
            {
                failures.push(format!("{at}: no cache-only probe of {name}: {probes:?}"));
            }
            if !shows_credit(&mut sh, name) {
                failures.push(format!("{at}: {name} shows no provider credit"));
            }
        }
        std::thread::sleep(Duration::from_millis(100));
        if dialog_node(&sh.harness, route.caption).is_none() {
            failures.push(format!("{at}: the dialog closed during the route"));
        }
        let calls = sh.calls.borrow().since_mark();
        if calls.network() != 0 {
            failures.push(format!("{at}: {} network requests", calls.network()));
        }
        if server.hits() != 0 {
            failures.push(format!("{at}: {} tile connections", server.hits()));
        }
        let local: Vec<String> = calls.local_jobs().iter().map(kind).collect();
        if local != route.local {
            failures.push(format!(
                "{at}: local jobs {local:?}, expected {:?}",
                route.local
            ));
        }
    }

    // Cleanup on the window root: no services, so no calls at all; nothing is run.
    let dir = tempfile::tempdir().expect("temp dir");
    let mut h = root_shell(
        dir.path().join("settings.toml"),
        dir.path().join("data"),
        SIZE,
    );
    settled(&mut h);
    if dialog_node(&h, cleanup::CAPTION).is_none() {
        failures.push("CleanupDlg: the root did not open the dialog".into());
    } else {
        let typed = type_x_everywhere(&mut h, cleanup::CAPTION);
        if typed != 0 {
            failures.push(format!(
                "CleanupDlg: typed into {typed} fields, expected none"
            ));
        }
        settled(&mut h);
        if dialog_node(&h, cleanup::CAPTION).is_none() {
            failures.push("CleanupDlg: the dialog closed during the route".into());
        }
    }
    assert_eq!(gui_ref::shell::root_outcome(&h), None, "Cleanup ended");
    assert!(
        !dir.path().join("data").exists(),
        "Cleanup wrote the data dir"
    );

    assert!(failures.is_empty(), "{failures:#?}");
}

/// Let the maps download tiles (the HTTP cache of `AppState::tile_policy`, as the app shell
/// sets it) and point every map at a localhost tile server.
fn allow_downloads(sh: &mut Shell, server: &TileServer) {
    // As `main` does before the first HTTP client.
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();
    let dir = airscout::tiles::tiles_cache_dir(sh.data_dir.path());
    sh.state().tile_policy.set_http_cache(Some(dir));
    point_at(sh, server);
}

/// Draw every map (main, Spectrum, dialog and wizard maps) with `server`'s provider.
fn point_at(sh: &mut Shell, server: &TileServer) {
    sh.state()
        .tile_policy
        .set_provider_override(Some(server.provider()));
}

/// Show the News page instead of the main map, so the main map draws (and fetches) nothing.
fn hide_main_map(sh: &mut Shell) {
    assert!(sh.state().set_map_tab(MapTab::News), "the News page opens");
}

/// Point all maps at a fresh localhost server once the dialog is open, so it counts only the
/// tiles of the maps drawn from now on, and check over `secs` of passes that `name` is the one
/// map drawn. The tiles the route itself fetched (the Options General map on the way to the
/// station dialogs) went to the old server.
fn isolate(sh: &mut Shell, name: &str, secs: f32, failures: &mut Vec<String>) -> TileServer {
    let server = tile_server();
    point_at(sh, &server);
    let _ = airscout::tiles::take_map_probes(&sh.harness.ctx);
    run_for(sh, secs);
    let probes = airscout::tiles::take_map_probes(&sh.harness.ctx);
    if probes.is_empty() || probes.iter().any(|p| p.name != name) {
        failures.push(format!("{name} is not the only map drawn: {probes:?}"));
    }
    if probes.iter().any(|p| p.url != server.url) {
        failures.push(format!("{name} does not draw the fresh server: {probes:?}"));
    }
    server
}

/// Run passes until `server` saw a connection or `secs` of wall time passed.
fn wait_for_hits(sh: &mut Shell, server: &TileServer, secs: f32) {
    let until = Instant::now() + Duration::from_secs_f32(secs);
    while server.hits() == 0 && Instant::now() < until {
        sh.harness.step();
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Run passes until `server` saw no new connection for `quiet` seconds (at most `secs`).
fn wait_until_quiet(sh: &mut Shell, server: &TileServer, quiet: f32, secs: f32) {
    let until = Instant::now() + Duration::from_secs_f32(secs);
    let mut seen = server.hits();
    let mut since = Instant::now();
    while Instant::now() < until && since.elapsed().as_secs_f32() < quiet {
        sh.harness.step();
        std::thread::sleep(Duration::from_millis(10));
        if server.hits() != seen {
            seen = server.hits();
            since = Instant::now();
        }
    }
}

/// The texts painted in the last pass with their rects.
fn painted_texts(sh: &Shell) -> Vec<(String, egui::Rect)> {
    fn walk(shape: &egui::Shape, out: &mut Vec<(String, egui::Rect)>) {
        match shape {
            egui::Shape::Text(t) => {
                out.push((t.galley.text().to_owned(), t.visual_bounding_rect()))
            }
            egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    for c in &sh.harness.output().shapes {
        walk(&c.shape, &mut out);
    }
    out
}

/// Whether the last pass painted the provider credit of the test server (`localhost`) in the
/// bottom-right corner of the map `name`, as the main map paints its own.
fn shows_credit(sh: &mut Shell, name: &str) -> bool {
    sh.harness.step();
    let map = rect_of(&trace::take(&sh.harness.ctx), name);
    painted_texts(sh).iter().any(|(text, r)| {
        text == "localhost"
            && map.contains_rect(*r)
            && (map.right_bottom() - r.right_bottom()).length() < 12.0
    })
}

/// While the maps may download tiles, every dialog map on a route draws with the main map's
/// store-first + HTTP layer, fetches its missing tiles (owner 2026-11-30: online like the main
/// map) and shows the provider credit. The main map is hidden and the server is swapped in
/// once the dialog is open, so the counted connections are the dialog map's own. The traffic
/// dialog lives on the Analysis tab under the main map: [`traffic_map_downloads_its_own_tiles`].
/// Only localhost is contacted.
#[test]
fn dialog_maps_download_like_the_main_map() {
    let mut failures = Vec::new();
    for route in ROUTES {
        let Some(name) = route.map else { continue };
        if route.window == "TrafficDlg" {
            continue;
        }
        let first = tile_server();
        let mut sh = shell((route.settings)(), SIZE);
        hide_main_map(&mut sh);
        allow_downloads(&mut sh, &first);
        (route.open)(&mut sh);
        sh.settle();
        let at = format!("{} ({})", route.window, route.caption);
        let server = isolate(&mut sh, name, 0.2, &mut failures);
        sh.harness.step();
        let probes = airscout::tiles::take_map_probes(&sh.harness.ctx);
        if !probes
            .iter()
            .any(|p| p.name == name && p.url == server.url && !p.cached_only)
        {
            failures.push(format!("{at}: no online probe of {name}: {probes:?}"));
        }
        wait_for_hits(&mut sh, &server, 5.0);
        if server.hits() == 0 {
            failures.push(format!("{at}: {name} fetched no tile"));
        }
        if !shows_credit(&mut sh, name) {
            failures.push(format!("{at}: {name} shows no provider credit"));
        }
        if sh.calls.borrow().since_mark().network() != 0 {
            failures.push(format!("{at}: service network requests"));
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

/// The traffic map (`gm_Options_Traffic`) downloads like the main map and shows the credit.
/// The dialog is drawn on the Analysis tab, so the main map stays drawn; it draws first until
/// the server is quiet, and a control run of the same route without the dialog shows that the
/// main map fetches nothing more, so the connections after that are the traffic map's.
#[test]
fn traffic_map_downloads_its_own_tiles() {
    const NAME: &str = "gm_Options_Traffic";
    let mut failures = Vec::new();
    for with_dialog in [false, true] {
        let server = tile_server();
        let mut sh = shell(Settings::default(), SIZE);
        allow_downloads(&mut sh, &server);
        sh.settle();
        wait_for_hits(&mut sh, &server, 5.0);
        wait_until_quiet(&mut sh, &server, 0.5, 10.0);
        let quiet = server.hits();
        if quiet == 0 {
            failures.push("the main map fetched no tile".into());
        }
        history(&mut sh);
        mark(&mut sh);
        if with_dialog {
            click_button(&mut sh, "Show All Traffic");
        }
        sh.harness.step();
        let probes = airscout::tiles::take_map_probes(&sh.harness.ctx);
        let drawn = probes.iter().any(|p| p.name == NAME);
        if drawn != with_dialog {
            failures.push(format!("dialog={with_dialog}: {probes:?}"));
        }
        if with_dialog
            && !probes
                .iter()
                .any(|p| p.name == NAME && p.url == server.url && !p.cached_only)
        {
            failures.push(format!("no online probe of {NAME}: {probes:?}"));
        }
        let until = Instant::now() + Duration::from_secs(5);
        while server.hits() == quiet && Instant::now() < until {
            sh.harness.step();
            std::thread::sleep(Duration::from_millis(10));
        }
        if with_dialog {
            if server.hits() == quiet {
                failures.push(format!("{NAME} fetched no tile"));
            }
            if !shows_credit(&mut sh, NAME) {
                failures.push(format!("{NAME} shows no provider credit"));
            }
        } else if server.hits() != quiet {
            failures.push(format!(
                "control: the main map fetched {} tiles after it was quiet",
                server.hits() - quiet
            ));
        }
        if sh.calls.borrow().since_mark().network() != 0 {
            failures.push("service network requests".into());
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

/// Open Options directly on `tab`: the first pass draws that page, so no other page's map is
/// drawn (unlike [`Shell::open_options`], which passes General first).
fn open_options_on(sh: &mut Shell, tab: OptionsTab) {
    assert!(sh.state().open_options_dlg(), "Options opens");
    sh.state()
        .options_dlg
        .as_mut()
        .expect("Options is open")
        .tab = tab;
    sh.settle();
}

/// The Options maps (`gm_Options_Coverage` on General, `gm_Options_GLOBE` on the GLOBE page)
/// follow the main map: online with its layer while it may download, cache-only (no socket)
/// while it may not, with the provider credit either way. Each map is the only one drawn and
/// has its own server.
#[test]
fn options_maps_follow_the_main_map_download() {
    let mut failures = Vec::new();
    for online in [true, false] {
        for (tab, name) in [
            (OptionsTab::General, "gm_Options_Coverage"),
            (OptionsTab::Globe, "gm_Options_GLOBE"),
        ] {
            let at = format!("{name} online={online}");
            let first = tile_server();
            let mut sh = shell(stations(), SIZE);
            hide_main_map(&mut sh);
            if online {
                allow_downloads(&mut sh, &first);
            } else {
                point_at(&mut sh, &first);
            }
            open_options_on(&mut sh, tab);
            if first.hits() != 0 && !online {
                failures.push(format!("{at}: opened a socket"));
            }
            let server = isolate(&mut sh, name, 0.2, &mut failures);
            sh.harness.step();
            let probes = airscout::tiles::take_map_probes(&sh.harness.ctx);
            if !probes
                .iter()
                .any(|p| p.name == name && p.url == server.url && p.cached_only != online)
            {
                failures.push(format!("{at}: {probes:?}"));
            }
            if online {
                wait_for_hits(&mut sh, &server, 5.0);
                if server.hits() == 0 {
                    failures.push(format!("{at}: fetched no tile"));
                }
            } else {
                run_for(&mut sh, 0.5);
                std::thread::sleep(Duration::from_millis(100));
                if server.hits() + first.hits() != 0 {
                    failures.push(format!("{at}: opened a socket"));
                }
            }
            if !shows_credit(&mut sh, name) {
                failures.push(format!("{at}: shows no provider credit"));
            }
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

/// Whether the probes of the main map (`gm_Main`) and of the dialog map `name` in `probes` all
/// draw `server` with the layer of `online` (both present).
fn agree(
    probes: &[airscout::tiles::MapProbe],
    name: &str,
    server: &TileServer,
    online: bool,
) -> bool {
    [MAIN_MAP, name].iter().all(|n| {
        let own: Vec<_> = probes.iter().filter(|p| p.name == *n).collect();
        !own.is_empty()
            && own
                .iter()
                .all(|p| p.url == server.url && p.cached_only != online)
    })
}

const MAIN_MAP: &str = "gm_Main";

/// The main map and the dialog maps read the one download policy (`AppState::tile_policy`):
/// with the main map drawn behind the Options GLOBE page and the traffic dialog, turning
/// downloads on takes both online and fetches tiles, and turning them off again (as when the
/// shell revokes the cache directory) takes both back to cache-only in the next pass, after
/// which nothing is fetched any more.
#[test]
fn main_and_dialog_maps_share_one_download_policy() {
    let mut failures = Vec::new();
    type Open = fn(&mut Shell);
    let routes: [(&str, Open); 2] = [
        ("gm_Options_GLOBE", |sh| {
            open_options_on(sh, OptionsTab::Globe)
        }),
        ("gm_Options_Traffic", open_traffic),
    ];
    for (name, open) in routes {
        let server = tile_server();
        let mut sh = shell(stations(), SIZE);
        point_at(&mut sh, &server);
        open(&mut sh);
        sh.settle();
        let _ = airscout::tiles::take_map_probes(&sh.harness.ctx);
        run_for(&mut sh, 0.3);
        let probes = airscout::tiles::take_map_probes(&sh.harness.ctx);
        if !agree(&probes, name, &server, false) {
            failures.push(format!("{name} off: {probes:?}"));
        }
        if server.hits() != 0 {
            failures.push(format!("{name} off: {} connections", server.hits()));
        }

        allow_downloads(&mut sh, &server);
        sh.harness.step();
        let probes = airscout::tiles::take_map_probes(&sh.harness.ctx);
        if !agree(&probes, name, &server, true) {
            failures.push(format!("{name} on: {probes:?}"));
        }
        wait_for_hits(&mut sh, &server, 5.0);
        if server.hits() == 0 {
            failures.push(format!("{name} on: no tile fetched"));
        }

        sh.state().tile_policy.set_http_cache(None);
        sh.harness.step();
        let probes = airscout::tiles::take_map_probes(&sh.harness.ctx);
        if !agree(&probes, name, &server, false) {
            failures.push(format!("{name} revoked: {probes:?}"));
        }
        wait_until_quiet(&mut sh, &server, 0.5, 5.0);
        let settled = server.hits();
        run_for(&mut sh, 1.0);
        std::thread::sleep(Duration::from_millis(100));
        if server.hits() != settled {
            failures.push(format!(
                "{name} revoked: {} connections after revocation",
                server.hits() - settled
            ));
        }
        if sh.calls.borrow().since_mark().network() != 0 {
            failures.push(format!("{name}: service network requests"));
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

/// The Options maps draw the committed provider of the main map, never the unsaved draft's:
/// a provider picked on the General page reaches no map until OK, Cancel leaves the maps on the
/// committed one, and OK moves the main and dialog maps together. Offline (cache-only, cold
/// store), so nothing is contacted.
#[test]
fn options_maps_draw_the_committed_provider() {
    let none = as_settings::Secret::default();
    let osm = airscout::tiles::provider_by_name("OpenStreetMap", &none).url;
    let topo = airscout::tiles::provider_by_name("OpenTopoMap", &none).url;
    assert_ne!(osm, topo);
    let mut failures = Vec::new();
    for (tab, name) in [
        (OptionsTab::General, "gm_Options_Coverage"),
        (OptionsTab::Globe, "gm_Options_GLOBE"),
    ] {
        let mut sh = shell(stations(), SIZE);
        assert_eq!(sh.state().settings.gui.map_provider, "OpenStreetMap");
        let urls = |sh: &mut Shell| -> Vec<(String, String)> {
            sh.harness.step();
            let mut v: Vec<_> = airscout::tiles::take_map_probes(&sh.harness.ctx)
                .into_iter()
                .filter(|p| p.name == name || p.name == MAIN_MAP)
                .map(|p| (p.name, p.url))
                .collect();
            v.dedup();
            v
        };
        let both = |url: &str| {
            vec![
                (MAIN_MAP.to_owned(), url.to_owned()),
                (name.to_owned(), url.to_owned()),
            ]
        };
        let sorted = |mut v: Vec<(String, String)>| {
            v.sort();
            v.dedup();
            v
        };
        for (step, ok) in [("Cancel", false), ("OK", true)] {
            open_options_on(&mut sh, tab);
            sh.state()
                .options_dlg
                .as_mut()
                .expect("Options is open")
                .draft
                .gui
                .map_provider = "OpenTopoMap".into();
            sh.settle();
            let drawn = sorted(urls(&mut sh));
            let want = sorted(both(&osm));
            if drawn != want {
                failures.push(format!("{name} with the draft before {step}: {drawn:?}"));
            }
            click_button(&mut sh, step);
            if sh.state().options_dlg.is_some() {
                failures.push(format!("{name}: {step} left Options open"));
                continue;
            }
            open_options_on(&mut sh, tab);
            let drawn = sorted(urls(&mut sh));
            let want = sorted(both(if ok { &topo } else { &osm }));
            if drawn != want {
                failures.push(format!("{name} after {step}: {drawn:?}"));
            }
            click_button(&mut sh, "Cancel");
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}
