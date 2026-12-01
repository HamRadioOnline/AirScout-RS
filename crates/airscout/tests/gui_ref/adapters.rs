//! The common observation of a drawn dialog, so one table of adapters covers dialogs with
//! different state types.
//!
//! Each dialog task adds `pub fn observe_<window>(size: Vec2, ppp: f32) -> DialogObservation`,
//! which builds the dialog's harness its own way (its own state type, see
//! [`super::dialog::dialog_harness`]) and returns what every fit test reads.

use airscout::ui::forms::dialog::DialogFrameInfo;
use airscout::ui::forms::trace::{Entry, Fit, Kind};
use eframe::egui::{self, pos2, vec2, Pos2, Rect, Vec2};

/// A dialog drawn once and settled: its trace, painted text and frame rects.
#[derive(Clone, Debug)]
pub struct DialogObservation {
    /// The reference window name (`docs/gui-reference/<window>.json`).
    pub window: &'static str,
    /// The trace of the settled pass.
    pub trace: Vec<Entry>,
    /// The painted text of the settled pass.
    pub fits: Vec<Fit>,
    /// The dialog frame of the settled pass ([`airscout::ui::forms::dialog::last_frame`]).
    pub frame: DialogFrameInfo,
    /// The trace and frame after the frame's scroll area was scrolled to its end on both axes
    /// with the mouse wheel ([`scroll_to_end`]); the settled pass again when the client fits
    /// the visible part.
    pub scrolled: (Vec<Entry>, DialogFrameInfo),
}

/// Draws one dialog at a window `size` and `ppp` pixels per point and observes it.
pub type Adapter = fn(size: Vec2, ppp: f32) -> DialogObservation;

/// A dialog observed in a theme ([`observe_in`]), with what the contrast check reads.
pub struct ThemedObservation {
    pub observation: DialogObservation,
    /// The output of the settled pass (before any scroll of [`DialogObservation::scrolled`]).
    pub output: egui::FullOutput,
    /// The rects of the disabled widgets of that pass.
    pub disabled: Vec<Rect>,
    /// The visuals the pass was drawn with.
    pub visuals: egui::Visuals,
}

/// The settled pass of the last [`observe`] on this thread.
struct Drawn {
    output: egui::FullOutput,
    disabled: Vec<Rect>,
    visuals: egui::Visuals,
}

thread_local! {
    static DRAWN: std::cell::RefCell<Option<Drawn>> = const { std::cell::RefCell::new(None) };
}

/// Observe the dialog of `adapter` at `size` and `ppp` with its harness in `theme`.
pub fn observe_in(adapter: Adapter, size: Vec2, ppp: f32, theme: egui::Theme) -> ThemedObservation {
    DRAWN.set(None);
    let observation = super::dialog::in_theme(theme, || adapter(size, ppp));
    let d = DRAWN
        .take()
        .unwrap_or_else(|| panic!("{} was not observed", observation.window));
    ThemedObservation {
        observation,
        output: d.output,
        disabled: d.disabled,
        visuals: d.visuals,
    }
}

/// The map controls (`gm_*`) of the trace `t`: map content, kept out of the contrast check.
pub fn map_rects(t: &[Entry]) -> Vec<Rect> {
    t.iter()
        .filter(|e| e.name.starts_with("gm_"))
        .map(|e| e.rect)
        .collect()
}

/// Settle `h` and observe the dialog `id` it draws as `window`.
fn observe<S>(
    window: &'static str,
    id: &str,
    h: &mut egui_kittest::Harness<'static, S>,
) -> DialogObservation {
    let (trace, fits) = super::dialog::settled(h);
    DRAWN.set(Some(Drawn {
        output: h.output().clone(),
        disabled: super::contrast::disabled_rects(h),
        visuals: h.ctx.global_style().visuals.clone(),
    }));
    let frame = airscout::ui::forms::dialog::last_frame(&h.ctx, id)
        .unwrap_or_else(|| panic!("{window} is not drawn on the dialog frame"));
    let scrolled = if oversized(&frame) {
        scroll_to_end(window, id, h, &trace, frame)
    } else {
        (trace.clone(), frame)
    };
    DialogObservation {
        window,
        trace,
        fits,
        frame,
        scrolled,
    }
}

/// Whether the client of `frame` exceeds its visible part on an axis.
pub fn oversized(frame: &DialogFrameInfo) -> bool {
    let sv = frame.scroll_viewport;
    frame.client.width() > sv.width() + 0.5 || frame.client.height() > sv.height() + 0.5
}

/// Scroll the frame of dialog `id` to its end on both axes with real mouse-wheel input and
/// return the settled trace and frame. The pointer rests on a point of the visible part that
/// no control covers (a map zooms on the wheel), else on its centre; a nested scroll area at
/// its end passes the wheel on to the frame.
fn scroll_to_end<S>(
    window: &'static str,
    id: &str,
    h: &mut egui_kittest::Harness<'static, S>,
    trace: &[Entry],
    frame: DialogFrameInfo,
) -> (Vec<Entry>, DialogFrameInfo) {
    let visible = frame.scroll_viewport.intersect(frame.viewport);
    let pointer = free_point(visible, trace).unwrap_or(visible.center());
    h.event(egui::Event::PointerMoved(pointer));
    let mut last = frame.client.min;
    let mut still = 0;
    for _ in 0..200 {
        h.event(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: vec2(-200.0, -200.0),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Unknown,
            modifiers: egui::Modifiers::NONE,
        });
        h.step();
        let now = airscout::ui::forms::dialog::last_frame(&h.ctx, id)
            .unwrap_or_else(|| panic!("{window} closed while scrolling"))
            .client
            .min;
        // The smoothed wheel moves the client over several passes; it is at its end once it
        // stood still for a while.
        still = if now == last { still + 1 } else { 0 };
        last = now;
        if still >= 10 {
            break;
        }
    }
    let (t, _) = super::dialog::settled(h);
    let f = airscout::ui::forms::dialog::last_frame(&h.ctx, id)
        .unwrap_or_else(|| panic!("{window} closed while scrolling"));
    (t, f)
}

/// The first point of `visible` (a 4-point grid, top-left first) that no traced control
/// covers; the window and plain containers (group boxes, pages) do not count, a map does.
fn free_point(visible: Rect, trace: &[Entry]) -> Option<Pos2> {
    let covers = |p: Pos2| {
        trace.iter().any(|e| {
            e.name != "$this"
                && (e.kind != Kind::Container || e.name.starts_with("gm_"))
                && e.rect.contains(p)
        })
    };
    let steps = |len: f32| {
        (0..)
            .map(|i| 2.0 + 4.0 * i as f32)
            .take_while(move |d| *d < len)
    };
    steps(visible.height())
        .flat_map(|dy| steps(visible.width()).map(move |dx| (dx, dy)))
        .map(|(dx, dy)| pos2(visible.min.x + dx, visible.min.y + dy))
        .find(|p| !covers(*p))
}

/// `LicenseDlg`, as Options opens it.
pub fn observe_license_dlg(size: Vec2, ppp: f32) -> DialogObservation {
    use airscout::ui::dialogs::text_dlgs;
    let mut h = super::dialog::dialog_harness((), size, ppp, |ctx, _| {
        text_dlgs::license(ctx);
    });
    observe("LicenseDlg", text_dlgs::LICENSE_ID, &mut h)
}

/// `ElevationCopyrightDlg` for GLOBE, as Options opens it.
pub fn observe_elevation_copyright_dlg(size: Vec2, ppp: f32) -> DialogObservation {
    use airscout::ui::dialogs::text_dlgs;
    let mut h = super::dialog::dialog_harness((), size, ppp, |ctx, _| {
        text_dlgs::elevation_copyright(ctx, as_elevation::ElevationModel::Globe);
    });
    observe("ElevationCopyrightDlg", text_dlgs::COPYRIGHT_ID, &mut h)
}

/// `PlaneFeedDisclaimerDlg` with a synthetic text.
pub fn observe_plane_feed_disclaimer_dlg(size: Vec2, ppp: f32) -> DialogObservation {
    use airscout::ui::dialogs::disclaimer::{self, DisclaimerDlg};
    let dlg = DisclaimerDlg::new("TE1ST feed", "A synthetic disclaimer for TE1ST.");
    let mut h = super::dialog::dialog_harness(dlg, size, ppp, |ctx, dlg| {
        dlg.show(ctx);
    });
    observe("PlaneFeedDisclaimerDlg", disclaimer::DIALOG_ID, &mut h)
}

/// `MapProviderDlg`, as the Options provider list opens it.
pub fn observe_map_provider_dlg(size: Vec2, ppp: f32) -> DialogObservation {
    use airscout::ui::dialogs::map_provider;
    let mut h = super::dialog::dialog_harness((), size, ppp, |ctx, _| {
        map_provider::show(ctx);
    });
    observe("MapProviderDlg", map_provider::DIALOG_ID, &mut h)
}

/// `SetTimeDlg` offline at a synthetic time with seconds, as the UTC field opens it.
pub fn observe_set_time_dlg(size: Vec2, ppp: f32) -> DialogObservation {
    use airscout::ui::dialogs::set_time::{self, SetTimeDlg};
    use chrono::TimeZone;
    let t = chrono::Utc
        .with_ymd_and_hms(2026, 11, 29, 12, 34, 56)
        .unwrap();
    let dlg = SetTimeDlg::new(false, t);
    let mut h = super::dialog::dialog_harness(dlg, size, ppp, |ctx, dlg| {
        dlg.show(ctx);
    });
    observe("SetTimeDlg", set_time::DIALOG_ID, &mut h)
}

/// `HistoryFromURLDlg` with a synthetic URL and an accepted disclaimer, as the Analysis tab
/// opens it.
pub fn observe_history_from_url_dlg(size: Vec2, ppp: f32) -> DialogObservation {
    use airscout::ui::dialogs::history_url::{self, HistoryUrlDlg};
    let a = as_settings::Analysis {
        history_url: "http://localhost/history".into(),
        history_disclaimer_accepted: true,
        ..Default::default()
    };
    let dlg = HistoryUrlDlg::new(&a);
    let mut h = super::dialog::dialog_harness(dlg, size, ppp, |ctx, dlg| {
        dlg.show(ctx);
    });
    observe("HistoryFromURLDlg", history_url::DIALOG_ID, &mut h)
}

/// `CleanupDlg` in its default state (nothing run), as `--clean` opens it, with a synthetic data
/// directory that is never touched.
pub fn observe_cleanup_dlg(size: Vec2, ppp: f32) -> DialogObservation {
    use airscout::cleanup::CleanupDlg;
    use airscout::ui::dialogs::cleanup;
    let dir = std::env::temp_dir().join("airscout-cleanup-TE1ST");
    let dlg = CleanupDlg::new(dir.join("settings.toml"), dir.join("data"));
    let mut h = super::dialog::dialog_harness(dlg, size, ppp, |ctx, dlg| {
        cleanup::show(ctx, dlg);
    });
    observe("CleanupDlg", cleanup::DIALOG_ID, &mut h)
}

/// A synthetic stored obstruction at JO50AA: distances and heights with decimals, out of the
/// field range and negative, so an untouched cell shows that it keeps its value.
pub fn stored_obstruction() -> as_elevation::LocalObstruction {
    let mut o = as_elevation::LocalObstruction::new(50.0, 10.0, None, None);
    for i in 0..360 {
        o.distance[i] = 100.0 + i as f64 * 0.125;
        o.height[i] = 1.23456 * i as f64;
    }
    o.distance[1] = 2_000_000.0;
    o.height[2] = -5.5;
    o
}

/// `LocalObstructionsDlg` on [`stored_obstruction`] for GLOBE, as the Options Stations tab opens
/// it.
pub fn observe_local_obstructions_dlg(size: Vec2, ppp: f32) -> DialogObservation {
    use airscout::ui::dialogs::obstructions::{self, ObstructionsDlg};
    let dlg = ObstructionsDlg::new(as_elevation::ElevationModel::Globe, &stored_obstruction());
    let mut h = super::dialog::dialog_harness(dlg, size, ppp, |ctx, dlg| {
        dlg.show(ctx);
    });
    observe("LocalObstructionsDlg", obstructions::DIALOG_ID, &mut h)
}

/// The synthetic tables of the database maintenance dialog: name, description and row count.
pub fn maintenance_tables() -> Vec<(String, String, u64)> {
    vec![
        ("Stations".into(), "Holds location information.".into(), 2),
        ("Test".into(), "[not found]".into(), 1),
    ]
}

/// `DatabaseMaintenanceDlg` of the station database with [`maintenance_tables`], as the Options
/// Database tab opens it once its table read answered.
pub fn observe_database_maintenance_dlg(size: Vec2, ppp: f32) -> DialogObservation {
    use airscout::maintenance::DbId;
    use airscout::ui::dialogs::db_maintenance::{self, DbMaintDlg};
    let mut dlg = DbMaintDlg::new(DbId::Stations);
    dlg.set_tables(maintenance_tables());
    let mut h = super::dialog::dialog_harness(dlg, size, ppp, |ctx, dlg| {
        dlg.show(ctx, true);
    });
    observe("DatabaseMaintenanceDlg", db_maintenance::DIALOG_ID, &mut h)
}

/// `PlaneHistoryDlg` waiting for its lists, as the Analysis tab opens it.
pub fn observe_plane_history_dlg(size: Vec2, ppp: f32) -> DialogObservation {
    observe_plane_history_dlg_with(size, ppp, |_| {})
}

/// `PlaneHistoryDlg` waiting for its lists, then changed by `setup`.
pub fn observe_plane_history_dlg_with(
    size: Vec2,
    ppp: f32,
    setup: impl FnOnce(&mut airscout::ui::dialogs::plane_history::PlaneHistoryDlg),
) -> DialogObservation {
    use airscout::ui::dialogs::plane_history::{self, PlaneHistoryDlg};
    use chrono::TimeZone;
    let from = chrono::Utc
        .with_ymd_and_hms(2026, 11, 29, 12, 0, 0)
        .unwrap();
    let to = chrono::Utc
        .with_ymd_and_hms(2026, 11, 29, 13, 0, 0)
        .unwrap();
    let mut dlg = PlaneHistoryDlg::new(from, to);
    setup(&mut dlg);
    let mut h = super::dialog::dialog_harness(dlg, size, ppp, |ctx, dlg| {
        dlg.show(ctx, true);
    });
    observe("PlaneHistoryDlg", plane_history::DIALOG_ID, &mut h)
}

/// A synthetic view of the `Test` table: three columns, two rows.
pub fn view_event() -> airscout::jobs::JobEvent {
    airscout::jobs::JobEvent::View {
        columns: vec!["Call".into(), "Loc".into(), "LastUpdated".into()],
        rows: vec![
            vec!["TE1ST".into(), "JO50AA".into(), "1".into()],
            vec!["TE2ST".into(), "JO60AA".into(), "2".into()],
        ],
        total: 2,
    }
}

/// The Options shell at `size` with the station database's maintenance dialog open through the
/// "Database Maintenance" button of the Database tab, its table read answered with
/// [`maintenance_tables`], then "View" clicked on the `Test` row and the CAUTION question
/// answered Yes; the `View` job that reaches `run_maintenance` is answered with `event`. The
/// calls are marked before the "View" click.
pub fn database_edit_shell(size: Vec2, event: airscout::jobs::JobEvent) -> super::shell::Shell {
    use airscout::jobs::JobEvent;
    use airscout::maintenance::{DbId, MaintenanceJob};
    use airscout::ui::options::OptionsTab;
    let mut sh = super::shell::shell(as_settings::Settings::default(), size);
    sh.open_options(OptionsTab::Database);
    sh.calls.borrow_mut().mark();
    click_database_maintenance(&mut sh);
    let id = sh
        .calls
        .borrow()
        .last_maintenance(|j| matches!(j, MaintenanceJob::Tables(_)))
        .expect("the table read");
    sh.answer(id, JobEvent::Tables(DbId::Stations, maintenance_tables()));
    sh.calls.borrow_mut().mark();
    view_test_table(&mut sh, event);
    sh
}

/// Click the first (the station database's) "Database Maintenance" button of the Options
/// Database tab and settle.
pub fn click_database_maintenance(sh: &mut super::shell::Shell) {
    use eframe::egui::accesskit::Role;
    use egui_kittest::kittest::Queryable;
    sh.harness
        .query_all_by_role_and_label(Role::Button, "Database Maintenance")
        .min_by(|a, b| a.rect().min.y.total_cmp(&b.rect().min.y))
        .expect("the Database tab has maintenance buttons")
        .click();
    sh.settle();
}

/// In the open maintenance dialog with [`maintenance_tables`]: click "View" on the `Test` row,
/// answer the CAUTION question Yes and answer the `View` job with `event`.
pub fn view_test_table(sh: &mut super::shell::Shell, event: airscout::jobs::JobEvent) {
    use airscout::maintenance::{DbId, MaintenanceJob};
    use eframe::egui::accesskit::Role;
    use egui_kittest::kittest::Queryable;
    let y = sh
        .harness
        .get_by_role_and_label(Role::Label, "Test")
        .rect()
        .center()
        .y;
    sh.harness
        .query_all_by_role_and_label(Role::Button, "View")
        .min_by(|a, b| {
            (a.rect().center().y - y)
                .abs()
                .total_cmp(&(b.rect().center().y - y).abs())
        })
        .expect("the View button of the Test row")
        .click();
    sh.settle();
    sh.harness
        .get_by_role_and_label(Role::Button, "Yes")
        .click();
    sh.settle();
    let id = sh
        .calls
        .borrow()
        .last_maintenance(|j| *j == MaintenanceJob::View(DbId::Stations, "Test".into()))
        .expect("the View job");
    sh.answer(id, event);
}

/// The maintenance dialog of [`database_edit_shell`] with its view open, taken out of the shell.
pub fn database_edit_dlg(
    size: Vec2,
    event: airscout::jobs::JobEvent,
) -> airscout::ui::dialogs::db_maintenance::DbMaintDlg {
    let mut sh = database_edit_shell(size, event);
    let dlg = sh
        .state()
        .maint
        .db_dlg
        .take()
        .expect("the maintenance dialog is open");
    assert!(dlg.view.is_some(), "the view did not open");
    dlg
}

/// `DatabaseEditDlg` alone on [`view_event`], its state reached through
/// [`database_edit_shell`] at `size`, drawn by itself at `size` and `ppp` (the shell's trace also
/// holds Options and the maintenance dialog).
pub fn observe_database_edit_dlg(size: Vec2, ppp: f32) -> DialogObservation {
    use airscout::ui::dialogs::db_maintenance;
    let dlg = database_edit_dlg(size, view_event());
    let mut h = super::dialog::dialog_harness(dlg, size, ppp, |ctx, dlg| {
        dlg.show_edit(ctx);
    });
    observe("DatabaseEditDlg", db_maintenance::EDIT_ID, &mut h)
}

/// `CrossingHistoryDlg` of TE1ST >>> TE2ST before Calculate, as the Analysis tab opens it.
pub fn observe_crossing_history_dlg(size: Vec2, ppp: f32) -> DialogObservation {
    observe_crossing_history_dlg_with(size, ppp, |_, _| {})
}

/// `CrossingHistoryDlg` of TE1ST >>> TE2ST before Calculate, then changed by `setup` (the
/// dialog and the analysis settings it edits).
pub fn observe_crossing_history_dlg_with(
    size: Vec2,
    ppp: f32,
    setup: impl FnOnce(
        &mut airscout::ui::dialogs::crossing_history::CrossingHistoryDlg,
        &mut as_settings::Analysis,
    ),
) -> DialogObservation {
    use airscout::ui::dialogs::crossing_history::{self, CrossingHistoryDlg};
    use chrono::TimeZone;
    let from = chrono::Utc
        .with_ymd_and_hms(2026, 11, 29, 12, 0, 0)
        .unwrap();
    let to = chrono::Utc
        .with_ymd_and_hms(2026, 11, 29, 13, 0, 0)
        .unwrap();
    let mut dlg = CrossingHistoryDlg::new(from, to, Some(from), "TE1ST", "TE2ST");
    dlg.status = "Press Calculate to start...".into();
    let mut analysis = as_settings::Analysis::default();
    setup(&mut dlg, &mut analysis);
    let mut h = super::dialog::dialog_harness((dlg, analysis), size, ppp, |ctx, (dlg, a)| {
        dlg.show(ctx, true, a);
    });
    observe("CrossingHistoryDlg", crossing_history::DIALOG_ID, &mut h)
}

/// `MapStationDlg` of TE1ST at the centre of JO50AA, as the Options station map button opens it.
pub fn observe_map_station_dlg(size: Vec2, ppp: f32) -> DialogObservation {
    use airscout::ui::dialogs::map_station::{self, MapStationDlg};
    use as_geo::maidenhead::{self, PositionInRectangle};
    let (lat, lon) =
        maidenhead::lat_lon_from_loc("JO50AA", PositionInRectangle::MiddleMiddle).expect("JO50AA");
    let dlg = MapStationDlg::new("TE1ST", lat, lon, &as_settings::Settings::default());
    let mut h = super::dialog::dialog_harness(dlg, size, ppp, |ctx, dlg| {
        dlg.show(ctx);
    });
    observe("MapStationDlg", map_station::DIALOG_ID, &mut h)
}

/// `TrafficDlg` before Show.
pub fn observe_traffic_dlg(size: Vec2, ppp: f32) -> DialogObservation {
    observe_traffic_dlg_with(size, ppp, |_| {})
}

/// `TrafficDlg` over an area around JO50AA before Show, without a tile store (the map stays
/// blank), then changed by `setup`.
pub fn observe_traffic_dlg_with(
    size: Vec2,
    ppp: f32,
    setup: impl FnOnce(&mut airscout::ui::dialogs::traffic::TrafficDlg),
) -> DialogObservation {
    use airscout::ui::dialogs::traffic::{self, TrafficDlg};
    use chrono::TimeZone;
    let from = chrono::Utc
        .with_ymd_and_hms(2026, 11, 29, 12, 0, 0)
        .unwrap();
    let to = chrono::Utc
        .with_ymd_and_hms(2026, 11, 29, 13, 0, 0)
        .unwrap();
    let settings = as_settings::Settings::default();
    let provider = airscout::tiles::provider_by_name(
        &settings.gui.map_provider,
        &settings.gui.thunderforest_api_key,
    );
    let mut dlg = TrafficDlg::new(from, to, settings.area, provider, Default::default());
    dlg.status = traffic::START.into();
    setup(&mut dlg);
    let mut h = super::dialog::dialog_harness(dlg, size, ppp, |ctx, dlg| {
        dlg.show(ctx, true);
    });
    observe("TrafficDlg", traffic::DIALOG_ID, &mut h)
}

/// `DeleteSingleStationDlg` as the Options Database tab opens it (empty call field).
pub fn observe_delete_single_station_dlg(size: Vec2, ppp: f32) -> DialogObservation {
    observe_delete_single_station_dlg_with(size, ppp, |_| {})
}

/// `DeleteSingleStationDlg`, changed by `setup` before it is drawn (synthetic calls and
/// locators, a failure text).
pub fn observe_delete_single_station_dlg_with(
    size: Vec2,
    ppp: f32,
    setup: impl FnOnce(&mut airscout::ui::dialogs::delete_station::DeleteStationDlg),
) -> DialogObservation {
    let mut h = delete_single_station_harness(size, ppp, setup);
    observe(
        "DeleteSingleStationDlg",
        airscout::ui::dialogs::delete_station::DIALOG_ID,
        &mut h,
    )
}

/// The harness of [`observe_delete_single_station_dlg_with`], for cases that also read the
/// widgets' response rects.
pub fn delete_single_station_harness(
    size: Vec2,
    ppp: f32,
    setup: impl FnOnce(&mut airscout::ui::dialogs::delete_station::DeleteStationDlg),
) -> egui_kittest::Harness<'static, airscout::app::AppState> {
    use airscout::app::AppState;
    use airscout::ui::dialogs::delete_station;
    let mut state = AppState::new(
        as_settings::Settings::default(),
        None,
        Box::new(super::shell::CountingServices::default()),
        std::sync::Arc::new(as_aircraft::PlaneInfoCache::new()),
    );
    state.open_delete_station();
    setup(
        state
            .maint
            .station_dlg
            .as_mut()
            .expect("the dialog is open"),
    );
    super::dialog::dialog_harness(state, size, ppp, |ctx, st| {
        delete_station::show(ctx, st);
    })
}

/// `HorizonDlg` of TE1ST at the centre of JO50AA in the plot view `mode`, before any
/// calculation, as the Options "Radio Horizon" button opens it.
pub fn observe_horizon_dlg_in(
    mode: airscout::ui::dialogs::horizon::PlotMode,
    size: Vec2,
    ppp: f32,
) -> DialogObservation {
    observe_horizon_dlg_with(mode, size, ppp, |_| {})
}

/// [`observe_horizon_dlg_in`], then changed by `setup` before the first pass.
pub fn observe_horizon_dlg_with(
    mode: airscout::ui::dialogs::horizon::PlotMode,
    size: Vec2,
    ppp: f32,
    setup: impl FnOnce(&mut airscout::ui::dialogs::horizon::HorizonDlg),
) -> DialogObservation {
    use airscout::ui::dialogs::horizon::{self, HorizonDlg};
    use as_geo::latlon::GPoint;
    use as_geo::maidenhead::{self, PositionInRectangle};
    let (lat, lon) =
        maidenhead::lat_lon_from_loc("JO50AA", PositionInRectangle::MiddleMiddle).expect("JO50AA");
    let s = as_settings::Settings {
        my_call: "TE1ST".into(),
        my_lat: lat,
        my_lon: lon,
        ..as_settings::Settings::default()
    };
    let mut dlg = HorizonDlg::new("TE1ST", GPoint::new(lat, lon), 10.0, true, &s);
    dlg.mode = mode;
    setup(&mut dlg);
    let mut h = super::dialog::dialog_harness(dlg, size, ppp, |ctx, dlg| {
        dlg.show(ctx);
    });
    observe("HorizonDlg", horizon::DIALOG_ID, &mut h)
}

/// `HorizonDlg` in its stored plot view (Polar by default).
pub fn observe_horizon_dlg(size: Vec2, ppp: f32) -> DialogObservation {
    observe_horizon_dlg_in(airscout::ui::dialogs::horizon::PlotMode::Polar, size, ppp)
}

/// `PlaneFeedSettingsDlg` of OpenSky with its defaults, as the Options Planes slot button opens
/// it (OpenSky has credential keys, so the Rust-only row shows "Show credentials").
pub fn observe_plane_feed_settings_dlg(size: Vec2, ppp: f32) -> DialogObservation {
    use airscout::ui::dialogs::feed_settings::{self, FeedSettingsDlg};
    let dlg = FeedSettingsDlg::new("OpenSky", None).expect("OpenSky is a feed");
    let mut h = super::dialog::dialog_harness(dlg, size, ppp, |ctx, dlg| {
        dlg.show(ctx);
    });
    observe("PlaneFeedSettingsDlg", feed_settings::DIALOG_ID, &mut h)
}

/// The synthetic station list of the watchlist cases, as `load_stations` delivers it.
pub fn watchlist_stations() -> Vec<(String, String)> {
    vec![
        ("TE2ST".into(), "JO60AA".into()),
        ("TE1ST".into(), "JO50AA".into()),
    ]
}

/// `WatchlistDlg` on the watchlist TE1ST with [`watchlist_stations`] loaded, as the Multi tab's
/// Manage button opens it.
pub fn observe_watchlist_dlg(size: Vec2, ppp: f32) -> DialogObservation {
    observe_watchlist_dlg_with(size, ppp, |d| d.set_all(watchlist_stations()))
}

/// [`observe_watchlist_dlg`] with `setup` applied to the dialog before the first pass (nothing
/// loaded yet).
pub fn observe_watchlist_dlg_with(
    size: Vec2,
    ppp: f32,
    setup: impl FnOnce(&mut airscout::ui::dialogs::watchlist::WatchlistDlg),
) -> DialogObservation {
    use airscout::ui::dialogs::watchlist::{self, WatchlistDlg};
    let mut dlg = WatchlistDlg::new(vec![("TE1ST".into(), "JO50AA".into())]);
    setup(&mut dlg);
    let mut h = super::dialog::dialog_harness(dlg, size, ppp, |ctx, dlg| {
        watchlist::show(ctx, dlg);
    });
    observe("WatchlistDlg", watchlist::DIALOG_ID, &mut h)
}
