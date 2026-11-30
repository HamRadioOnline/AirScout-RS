//! OptionsDlg fidelity: the Designer frame, tab order and the whole-window comparison that
//! reuses the Phase 2 strict matcher against `OptionsDlg.json` for all nineteen pages.

mod gui_ref;

use airscout::ui::dialogs::wizard::port_terms_text;
use airscout::ui::forms::trace::{self, Entry, Kind};
use airscout::ui::options::{OptionsDlg, OptionsTab, ViewRequest};
use as_elevation::ElevationModel;
use as_geo::latlon::GRect;
use as_settings::{Settings, Theme, TrackUdp};
use eframe::egui;
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::Harness;
use gui_ref::fidelity::{
    assert_allowlist, assert_designer_rects, assert_subtree, compare, load_allow, load_deviations,
};
use gui_ref::shell::{shell, Shell};
use std::cell::RefCell;
use std::rc::Rc;

/// The nineteen Designer tab pages in Designer order (`OptionsTab::all()` order).
const TAB_NAMES: [&str; 19] = [
    "tab_Options_General",
    "tab_Options_Database",
    "tab_Options_Stations",
    "tab_Options_Map",
    "tab_Options_GLOBE",
    "tab_Options_SRTM3",
    "tab_Options_SRTM1",
    "tab_Options_ASTER3",
    "tba_Option_ASTER1",
    "tab_Options_Path",
    "tab_Options_Planes",
    "tab_Options_Alarm",
    "tab_Options_Network",
    "tab_Options_SpecLab",
    "tab_Options_Track",
    "tab_Options_CAT",
    "tab_Options_Watchlist",
    "tab_Options_Misc",
    "tab_Options_Info",
];

/// The tab captions in Designer order.
const TAB_CAPTIONS: [&str; 19] = [
    "General",
    "Database",
    "Stations",
    "Map",
    "GLOBE",
    "SRTM3",
    "SRTM1",
    "ASTER3",
    "ASTER1",
    "Path",
    "Planes",
    "Alarm",
    "Network",
    "Spectrum",
    "Track",
    "CAT",
    "Watchlist",
    "Misc.",
    "Info",
];

/// Every page of the dialog, in Designer order.
fn all_tabs() -> Vec<OptionsTab> {
    OptionsTab::all().collect()
}

/// Compare the whole drawn dialog (frame, headers and every page) against the unprojected
/// reference with the strict matcher and the Options allowlist.
fn assert_whole_options(trace: &[Entry], at: &str) {
    let reference = gui_ref::load("OptionsDlg");
    let allow = load_allow("OptionsDlg");
    let deviations = load_deviations();
    let mismatches = compare(&reference, trace, &allow, &deviations);
    assert!(
        mismatches.is_empty(),
        "OptionsDlg whole-window fidelity mismatches at {at}:\n{}",
        mismatches
            .iter()
            .map(|m| format!("- {m:?}"))
            .collect::<Vec<_>>()
            .join("\n")
    );
}

/// The drawn rect of `name` (a `Container` or `Text` entry).
fn rect_of(t: &[Entry], name: &str) -> egui::Rect {
    t.iter()
        .find(|e| e.name == name)
        .unwrap_or_else(|| panic!("{name} not in trace"))
        .rect
}

/// Merge the traces of several frames into one, keeping a single entry per
/// `(path, name, kind)`: a `TabPage` recorded as its `Kind::Text` header and as
/// its `Kind::Container` body are distinct, while the same header drawn on two
/// frames is not duplicated. First occurrence wins.
fn merge_traces(frames: impl IntoIterator<Item = Vec<Entry>>) -> Vec<Entry> {
    let mut merged: Vec<Entry> = Vec::new();
    for frame in frames {
        for entry in frame {
            if !merged
                .iter()
                .any(|m| m.path == entry.path && m.name == entry.name && m.kind == entry.kind)
            {
                merged.push(entry);
            }
        }
    }
    merged
}

/// Run the real dialog at `size` / `ppp` for one settled frame with tracing on.
fn trace_options_with_ppp(
    tab: OptionsTab,
    size: egui::Vec2,
    ppp: f32,
    setup: impl FnOnce(&mut OptionsDlg),
) -> Vec<Entry> {
    let mut dlg = OptionsDlg::new(&Settings::default());
    setup(&mut dlg);
    dlg.tab = tab;
    let mut h = Harness::builder()
        .with_size(size)
        .with_pixels_per_point(ppp)
        .build_ui_state(
            |ui, dlg: &mut OptionsDlg| {
                trace::enable(ui.ctx());
                let _ = dlg.show(ui.ctx());
            },
            dlg,
        );
    trace::take(&h.ctx);
    h.step();
    trace::take(&h.ctx)
}

/// Run the real dialog at `size` for one settled frame with tracing on.
fn trace_options(
    tab: OptionsTab,
    size: egui::Vec2,
    setup: impl FnOnce(&mut OptionsDlg),
) -> Vec<Entry> {
    trace_options_with_ppp(tab, size, 1.0, setup)
}

#[test]
fn frame_and_tab_order() {
    let trace = trace_options_pages(&all_tabs(), egui::vec2(900.0, 600.0), 1.0);
    assert_whole_options(&trace, "900x600");

    let frame = rect_of(&trace, "$this");
    assert_eq!(frame.size(), egui::vec2(784.0, 561.0));

    let status = rect_of(&trace, "ss_Options");
    assert!(
        (status.bottom() - frame.bottom()).abs() <= 0.001,
        "status strip {:?} does not touch the frame bottom {:?}",
        status,
        frame
    );

    let ok = rect_of(&trace, "btn_Options_OK");
    let cancel = rect_of(&trace, "btn_Options_Cancel");
    assert!(
        ok.bottom() < cancel.top(),
        "OK {:?} overlaps Cancel {:?}",
        ok,
        cancel
    );

    // The nineteen headers in Designer order, with their captions.
    let headers: Vec<(&str, &str)> = trace
        .iter()
        .filter(|e| e.kind == Kind::Text && TAB_NAMES.contains(&e.name.as_str()))
        .map(|e| (e.name.as_str(), e.text.as_str()))
        .collect();
    let expected: Vec<(&str, &str)> = TAB_NAMES.into_iter().zip(TAB_CAPTIONS).collect();
    assert_eq!(headers, expected);
    assert_eq!(OptionsTab::all().count(), 19);
}

#[test]
fn elevation_tabs_map_to_their_models() {
    use as_elevation::ElevationModel;
    for m in ElevationModel::ALL {
        assert_eq!(OptionsTab::for_model(m).model(), Some(m));
    }
    let models: Vec<OptionsTab> = OptionsTab::all().filter(|t| t.model().is_some()).collect();
    assert_eq!(
        models,
        [
            OptionsTab::Globe,
            OptionsTab::Srtm3,
            OptionsTab::Srtm1,
            OptionsTab::Aster3,
            OptionsTab::Aster1,
        ]
    );
}

/// The five model flags of the draft, in `ElevationModel::ALL` order.
fn model_flags(s: &Settings) -> Vec<bool> {
    as_elevation::ElevationModel::ALL
        .iter()
        .map(|&m| s.elevation_enabled.is_enabled(m))
        .collect()
}

#[test]
fn elevation_pages_toggle_their_model() {
    for (i, m) in as_elevation::ElevationModel::ALL.into_iter().enumerate() {
        let s = Settings::default();
        let mut h = dialog_harness(OptionsTab::for_model(m), &s);
        let before = model_flags(&h.state().draft);
        h.get_by_label(&format!("Use {} elevation data", m.dir_name()))
            .click();
        h.run();
        let after = model_flags(&h.state().draft);
        for (j, (b, a)) in before.iter().zip(&after).enumerate() {
            if i == j {
                assert_ne!(b, a, "{m:?}: its own flag did not flip");
            } else {
                assert_eq!(b, a, "{m:?}: flag {j} changed");
            }
        }
    }
}

/// The five keep-tiles flags of the draft, in `ElevationModel::ALL` order.
fn keep_flags(s: &Settings) -> Vec<bool> {
    as_elevation::ElevationModel::ALL
        .iter()
        .map(|&m| s.elevation_keep_tiles.is_enabled(m))
        .collect()
}

#[test]
fn keep_tiles_defaults_match_csharp() {
    // `Elevation_<M>_EnableCache` (Settings.settings): GLOBE true, every other model false.
    let s = Settings::default();
    assert_eq!(keep_flags(&s), [true, false, false, false, false]);
    for (i, m) in as_elevation::ElevationModel::ALL.into_iter().enumerate() {
        let mut h = dialog_harness(OptionsTab::for_model(m), &s);
        let models = model_flags(&h.state().draft);
        h.get_by_label("Keep downloaded elevation tiles").click();
        h.run();
        let after = keep_flags(&h.state().draft);
        for (j, (b, a)) in keep_flags(&s).iter().zip(&after).enumerate() {
            if i == j {
                assert_ne!(b, a, "{m:?}: its own flag did not flip");
            } else {
                assert_eq!(b, a, "{m:?}: keep flag {j} changed");
            }
        }
        assert_eq!(model_flags(&h.state().draft), models, "{m:?}");
    }
}

#[test]
fn keep_tiles_check_box_fits_its_group() {
    // The trace records only the Designer rect; the drawn widget bounds come from the
    // accesskit nodes. The label stays on one line, inside the use group, below the model
    // check box.
    for (size, ppp) in RENDER_SETTINGS {
        for (tab, m, use_group, ..) in ELEVATION_PAGES {
            let mut dlg = OptionsDlg::new(&Settings::default());
            dlg.tab = tab;
            let mut h = Harness::builder()
                .with_size(size)
                .with_pixels_per_point(ppp)
                .build_ui_state(
                    |ui, dlg: &mut OptionsDlg| {
                        trace::enable(ui.ctx());
                        let _ = dlg.show(ui.ctx());
                    },
                    dlg,
                );
            let trace = settled_trace(&mut h);
            let at = format!("{m} at {size:?} ppp {ppp}");
            let style = h.ctx.global_style();
            let one_line = 17f32.max(style.spacing.interact_size.y) + style.spacing.item_spacing.y;
            let group = rect_of(&trace, use_group).expand(0.5);
            let check = h.get_by_label(&format!("Use {m} elevation data")).rect();
            let keep = h.get_by_label("Keep downloaded elevation tiles").rect();
            for (name, r) in [("model", check), ("keep", keep)] {
                assert!(
                    r.height() <= one_line,
                    "{name} check box {r:?} wraps (> {one_line}), {at}"
                );
                assert!(
                    group.contains_rect(r),
                    "{name} check box {r:?} outside {use_group} {group:?}, {at}"
                );
            }
            let overlap = check.intersect(keep);
            assert!(
                overlap.width() <= 0.0 || overlap.height() <= 0.0,
                "{check:?} overlaps {keep:?}, {at}"
            );
        }
    }
}

/// A page, the draft edit that makes it invalid, and the one message it shows.
type DepartingCase = (OptionsTab, fn(&mut Settings), &'static str);

#[test]
fn departing_validators_keep_the_page() {
    let cases: [DepartingCase; 3] = [
        (
            OptionsTab::Network,
            |s| s.web.port = s.server.port,
            "UDP Server and HTTP Server must have different port numbers.",
        ),
        (
            OptionsTab::SpecLab,
            |s| {
                s.speclab.f1 = 2000;
                s.speclab.f2 = 1000;
            },
            "F1 must be lesser than F2.",
        ),
        (
            OptionsTab::Track,
            |s| s.track.udp_airscout_port = s.track.udp_wintest_port,
            "Track: Win-Test port and AirScout port must have different values.",
        ),
    ];
    for (tab, setup, message) in cases {
        let mut s = Settings::default();
        setup(&mut s);
        let mut h = dialog_harness(tab, &s);
        assert!(!h.state_mut().try_select_tab(OptionsTab::Info), "{tab:?}");
        h.run();
        assert_eq!(h.state().tab, tab);
        assert_eq!(h.state().status_texts().1, message, "{tab:?}");

        // A refused OK, then a refused click: the message is shown once.
        h.get_by_label("OK").click();
        h.run();
        h.get_by_label("Info").click();
        h.run();
        assert_eq!(h.state().tab, tab, "{tab:?}");
        assert_eq!(h.state().status_texts().1, message, "{tab:?}");
    }
}

#[test]
fn misc_news_feed_toggles_setting() {
    let mut h = dialog_harness(OptionsTab::Misc, &Settings::default());
    assert!(!h.state().draft.gui.news_feed_enabled);
    h.get_by_label("Notify me on news published by www.airscout.eu")
        .click();
    h.run();
    assert!(h.state().draft.gui.news_feed_enabled);
}

#[test]
fn small_frame_footer_reachable() {
    for ppp in [1.0, 2.0] {
        let dlg = OptionsDlg::new(&Settings::default());
        let h = Harness::builder()
            .with_size(egui::vec2(900.0, 600.0))
            .with_pixels_per_point(ppp)
            .build_ui_state(
                |ui, dlg: &mut OptionsDlg| {
                    let _ = dlg.show(ui.ctx());
                },
                dlg,
            );
        let viewport = h.ctx.content_rect();
        for name in ["OK", "Cancel"] {
            let rect = h.get_by_label(name).rect();
            assert!(
                viewport.contains_rect(rect),
                "{name} {:?} outside the clipped viewport {:?} at ppp {ppp}",
                rect,
                viewport
            );
        }
    }
}

/// Drain the frames accumulated while `h` settled, then run one more settled
/// frame and return its trace. The dialog must be traced via
/// [`trace::enable`] in the harness closure for this to return entries.
fn settled_trace(h: &mut Harness<'static, OptionsDlg>) -> Vec<Entry> {
    h.run();
    trace::take(&h.ctx);
    h.step();
    trace::take(&h.ctx)
}

/// Assert that the footer and status strip are fully (not partially) inside the
/// viewport in the given trace.
fn assert_footer_inside_viewport(h: &Harness<'static, OptionsDlg>, trace: &[Entry], when: &str) {
    let viewport = h.ctx.content_rect();
    for name in ["btn_Options_OK", "btn_Options_Cancel", "ss_Options"] {
        let rect = rect_of(trace, name);
        assert!(
            viewport.contains_rect(rect),
            "{name} {rect:?} is not fully inside the viewport {viewport:?} {when}"
        );
    }
}

#[test]
fn dialog_tracks_live_viewport() {
    let dlg = OptionsDlg::new(&Settings::default());
    let mut h = Harness::builder()
        .with_size(egui::vec2(1366.0, 768.0))
        .build_ui_state(
            |ui, dlg: &mut OptionsDlg| {
                trace::enable(ui.ctx());
                let _ = dlg.show(ui.ctx());
            },
            dlg,
        );

    // Open large and settle, then shrink below the 784×561 Designer client: each
    // footer control must scroll into reach and be fully (not partially) inside
    // the viewport. `Status` is the ss_Options status text; the strip itself is
    // the full 784-wide client, which cannot fit a 400-wide viewport whole.
    h.run();
    h.set_size(egui::vec2(900.0, 600.0));
    h.run();
    // The 784×561 client fits a 900×600 window: nothing scrolls.
    let bars: Vec<egui::Rect> = h
        .query_all_by_role(egui::accesskit::Role::ScrollBar)
        .map(|n| n.rect())
        .collect();
    assert!(bars.is_empty(), "scroll bars at 900x600: {bars:?}");
    h.set_size(egui::vec2(400.0, 300.0));
    h.run();
    let viewport = h.ctx.content_rect();
    for name in ["OK", "Cancel", "Status"] {
        h.get_by_label(name).scroll_to_me();
        h.run();
        let rect = h.get_by_label(name).rect();
        assert!(
            viewport.contains_rect(rect),
            "{name} {rect:?} is not fully reachable in the viewport {viewport:?} after shrinking"
        );
    }

    // Grow back: the client is the full 784×561 again and no scrollbars are
    // needed, so the whole client and footer are visible without scrolling.
    h.set_size(egui::vec2(1366.0, 768.0));
    let trace = settled_trace(&mut h);
    let client = rect_of(&trace, "$this");
    assert_eq!(client.size(), egui::vec2(784.0, 561.0));
    let viewport = h.ctx.content_rect();
    assert!(
        viewport.contains_rect(client),
        "client {client:?} is not fully inside the viewport {viewport:?} after regrowing"
    );
    assert_footer_inside_viewport(&h, &trace, "after regrowing");
}

#[test]
fn dialog_reopens_at_default_size() {
    let open = Rc::new(RefCell::new(true));
    let flag = open.clone();
    let dlg = OptionsDlg::new(&Settings::default());
    let mut h = Harness::builder()
        .with_size(egui::vec2(400.0, 300.0))
        .build_ui_state(
            move |ui, dlg: &mut OptionsDlg| {
                trace::enable(ui.ctx());
                if *flag.borrow() {
                    let _ = dlg.show(ui.ctx());
                }
            },
            dlg,
        );

    // A small session settles the area at the small size.
    let trace = settled_trace(&mut h);
    let client = rect_of(&trace, "$this");
    assert_eq!(client.size(), egui::vec2(784.0, 561.0));

    // Close it, then reopen it in a large viewport: it must be the full
    // Designer client again, not the stale small scrolled box.
    *open.borrow_mut() = false;
    settled_trace(&mut h);
    *open.borrow_mut() = true;
    h.set_size(egui::vec2(1366.0, 768.0));
    let trace = settled_trace(&mut h);
    let client = rect_of(&trace, "$this");
    assert_eq!(client.size(), egui::vec2(784.0, 561.0));
    let viewport = h.ctx.content_rect();
    assert!(
        viewport.contains_rect(client),
        "reopened client {client:?} is not fully inside the viewport {viewport:?}"
    );
    assert_footer_inside_viewport(&h, &trace, "after reopening at the default size");
}

#[test]
fn maintenance_still_blocks_exit() {
    let mut dlg = OptionsDlg::new(&Settings::default());
    dlg.maint_running = true;
    // Latch every outcome so a transient `Some` on the click frame cannot be
    // overwritten by a later settle frame returning `None`.
    let outcomes = Rc::new(RefCell::new(Vec::new()));
    let slot = outcomes.clone();
    let mut h = Harness::builder()
        .with_size(egui::vec2(900.0, 600.0))
        .build_ui_state(
            move |ui, dlg: &mut OptionsDlg| {
                if let Some(outcome) = dlg.show(ui.ctx()) {
                    slot.borrow_mut().push(outcome);
                }
            },
            dlg,
        );
    for button in ["OK", "Cancel"] {
        assert!(
            h.get_by_label(button).accesskit_node().is_disabled(),
            "{button} is not disabled while a destructive job runs"
        );
    }
    h.get_by_label("OK").click();
    h.get_by_label("Cancel").click();
    h.run();
    assert!(
        outcomes.borrow().is_empty(),
        "a destructive job still allowed an exit: {:?}",
        *outcomes.borrow()
    );
}

#[test]
fn title_is_rendered() {
    let dlg = OptionsDlg::new(&Settings::default());
    let h = Harness::builder()
        .with_size(egui::vec2(900.0, 600.0))
        .build_ui_state(
            |ui, dlg: &mut OptionsDlg| {
                let _ = dlg.show(ui.ctx());
            },
            dlg,
        );
    h.get_by_label("Air Scout Options");
}

#[test]
fn refusing_guard_keeps_departing_tab() {
    let mut dlg = OptionsDlg::new(&Settings::default());
    dlg.test_invalid_departure = true;
    let mut h = Harness::builder()
        .with_size(egui::vec2(900.0, 600.0))
        .build_ui_state(
            |ui, dlg: &mut OptionsDlg| {
                let _ = dlg.show(ui.ctx());
            },
            dlg,
        );
    // Each refusal replaces the departing page's message instead of appending it.
    for _ in 0..2 {
        h.get_by_label("Database").click();
        h.run();
        let dlg = h.state();
        assert_eq!(
            dlg.tab,
            OptionsTab::General,
            "refused switch must keep General"
        );
        assert_eq!(dlg.status_texts().1, "The current page has invalid values.");
    }
    assert!(h.state().errors.is_empty(), "no OK errors were recorded");

    // Fixed in place: the message goes away before the user leaves the page.
    h.state_mut().test_invalid_departure = false;
    h.run();
    assert_eq!(h.state().status_texts().0, "Status");

    // Refused again, then fixed and left: the switch clears the message.
    h.state_mut().test_invalid_departure = true;
    h.get_by_label("Database").click();
    h.run();
    assert_eq!(h.state().tab, OptionsTab::General);
    h.state_mut().test_invalid_departure = false;
    h.get_by_label("Database").click();
    h.run();
    assert_eq!(h.state().tab, OptionsTab::Database);
    assert_eq!(h.state().status_texts().0, "Status");
}

#[test]
fn refused_switch_then_ok_shows_one_message() {
    let mut s = Settings::default();
    s.planes_max_alt_m = s.planes_min_alt_m - 1;
    let mut h = dialog_harness(OptionsTab::Planes, &s);
    h.get_by_label("Map").click();
    h.run();
    assert_eq!(h.state().tab, OptionsTab::Planes);
    h.get_by_label("OK").click();
    h.run();
    assert_eq!(
        h.state().status_texts().1,
        "MaxAlt must be greater than MinAlt."
    );
}

#[test]
fn status_strip_summary_and_hover() {
    let mut dlg = OptionsDlg::new(&Settings::default());
    // Idle.
    assert_eq!(dlg.status_texts(), ("Status".to_string(), String::new()));

    // Errors only: single-line summary, one message per hover line.
    dlg.errors = vec!["E1".to_string(), "E2".to_string()];
    assert_eq!(
        dlg.status_texts(),
        ("E1; E2".to_string(), "E1\nE2".to_string())
    );

    // Errors and a port warning: the warning is not dropped and there is no
    // trailing newline.
    dlg.draft.server.activate = true;
    dlg.draft.track.activate = true;
    dlg.draft.track.udp = TrackUdp::WinTest;
    dlg.draft.track.udp_wintest_port = dlg.draft.server.port;
    let warning =
        "Network: port 9872 is used by the UDP server and by the tracking output (Win-Test).";
    assert_eq!(
        dlg.status_texts(),
        (format!("E1; E2; {warning}"), format!("E1\nE2\n{warning}"))
    );

    // Warnings only.
    dlg.errors.clear();
    assert_eq!(
        dlg.status_texts(),
        (warning.to_string(), warning.to_string())
    );
}

#[test]
fn merge_traces_keeps_one_entry_per_path_name_kind() {
    let entry = |name: &str, kind: trace::Kind| Entry {
        path: vec!["tc_Options".to_string(), "tab_Options_General".to_string()],
        name: name.to_string(),
        kind,
        text: name.to_string(),
        rect: egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(10.0, 10.0)),
    };
    let header = entry("tab_Options_General", trace::Kind::Text);
    let body = entry("tab_Options_General", trace::Kind::Container);
    let merged = merge_traces([vec![header.clone(), header.clone()], vec![body.clone()]]);
    assert_eq!(merged.len(), 2, "header and body are distinct by kind");
    assert!(merged.iter().any(|e| e.kind == trace::Kind::Text));
    assert!(merged.iter().any(|e| e.kind == trace::Kind::Container));
    assert_eq!(
        merged
            .iter()
            .filter(|e| e.kind == trace::Kind::Text)
            .count(),
        1,
        "repeated headers collapse to one"
    );
}

#[test]
fn general_matches_designer() {
    let trace = trace_options(OptionsTab::General, egui::vec2(900.0, 600.0), |_| {});
    assert_subtree("OptionsDlg", "tab_Options_General", None, &trace);
    let map = rect_of(&trace, "gm_Options_Coverage");
    assert!(
        map.is_positive(),
        "coverage map rect {map:?} is not positive"
    );
}

/// Magenta overlay vertices of the last frame as `(inside, outside)` of `rect`
/// grown by the 3 pt stroke.
fn magenta_inside(h: &Harness<'static, OptionsDlg>, rect: egui::Rect) -> (usize, usize) {
    const AREA: egui::Color32 = egui::Color32::from_rgb(255, 0, 255);
    let shapes = h.output().shapes.clone();
    let prims = h.ctx.tessellate(shapes, h.ctx.pixels_per_point());
    let grown = rect.expand(3.0);
    let (mut inside, mut outside) = (0, 0);
    for p in &prims {
        if let egui::epaint::Primitive::Mesh(m) = &p.primitive {
            for v in m.vertices.iter().filter(|v| v.color == AREA) {
                if grown.contains(v.pos) {
                    inside += 1;
                } else {
                    outside += 1;
                }
            }
        }
    }
    (inside, outside)
}

/// Paint everything of the last frame and assert every vertex is finite.
fn assert_painted_finite(h: &Harness<'static, OptionsDlg>, what: &str) {
    let shapes = h.output().shapes.clone();
    for p in h.ctx.tessellate(shapes, h.ctx.pixels_per_point()) {
        if let egui::epaint::Primitive::Mesh(m) = &p.primitive {
            for v in &m.vertices {
                assert!(
                    v.pos.x.is_finite() && v.pos.y.is_finite(),
                    "{what}: non-finite vertex {:?}",
                    v.pos
                );
            }
        }
    }
}

#[test]
fn polar_area_stays_visible_on_the_options_maps() {
    // Areas beyond the Web Mercator limit (85.05°) the fit clamps to: one spanning
    // 80..89°N, and one wholly above it (86..89°N), whose clamped outline collapses.
    let maps = [
        (OptionsTab::General, "gm_Options_Coverage"),
        (OptionsTab::Globe, "gm_Options_GLOBE"),
    ];
    for ((tab, map), (min_lat, max_lat)) in maps
        .into_iter()
        .flat_map(|m| [(m, (80.0, 89.0)), (m, (86.0, 89.0))])
    {
        let what = format!("{map}, {min_lat}..{max_lat}°N");
        let mut dlg = OptionsDlg::new(&Settings::default());
        dlg.draft.area.min_lat = min_lat;
        dlg.draft.area.min_lon = 0.0;
        dlg.draft.area.max_lat = max_lat;
        dlg.draft.area.max_lon = 10.0;
        dlg.tab = tab;
        let mut h = Harness::builder()
            .with_size(egui::vec2(900.0, 600.0))
            .build_ui_state(
                |ui, dlg: &mut OptionsDlg| {
                    trace::enable(ui.ctx());
                    let _ = dlg.show(ui.ctx());
                },
                dlg,
            );
        let rect = rect_of(&settled_trace(&mut h), map);
        h.run();
        assert_painted_finite(&h, &what);
        let (inside, outside) = magenta_inside(&h, rect);
        assert!(
            inside > 0 && outside == 0,
            "{what}: the overlay is inside the map {rect:?}: {inside} in, {outside} out"
        );
    }
}

#[test]
fn reentering_general_refits_the_preview_camera() {
    let dlg = OptionsDlg::new(&Settings::default());
    let mut h = Harness::builder()
        .with_size(egui::vec2(900.0, 600.0))
        .build_ui_state(
            |ui, dlg: &mut OptionsDlg| {
                let _ = dlg.show(ui.ctx());
            },
            dlg,
        );

    // Entering General (the default tab) fits the camera to the area.
    h.run();
    let fitted = h.state().preview_camera();
    assert!(fitted.0.is_some(), "the camera is fitted on entry");

    // Pan and zoom the preview away from the fitted view.
    h.state_mut().move_preview_camera(0.0, 0.0, 5.0);
    h.run();
    assert_ne!(
        h.state().preview_camera(),
        fitted,
        "the camera moved away from the fitted view"
    );

    // An unchanged frame on General leaves a user-moved camera alone.
    let moved = h.state().preview_camera();
    h.run();
    assert_eq!(
        h.state().preview_camera(),
        moved,
        "unchanged frames must not move a user-moved camera"
    );

    // Switch away and back: re-entry refits the camera.
    assert!(h.state_mut().try_select_tab(OptionsTab::Database));
    h.run();
    assert!(h.state_mut().try_select_tab(OptionsTab::General));
    h.run();
    assert_eq!(
        h.state().preview_camera(),
        fitted,
        "re-entering General must refit the camera"
    );
}

#[test]
fn tab_clicks_back_to_general_refit_the_preview_camera() {
    let dlg = OptionsDlg::new(&Settings::default());
    let mut h = Harness::builder()
        .with_size(egui::vec2(900.0, 600.0))
        .build_ui_state(
            |ui, dlg: &mut OptionsDlg| {
                let _ = dlg.show(ui.ctx());
            },
            dlg,
        );

    h.run();
    let fitted = h.state().preview_camera();
    assert!(fitted.0.is_some(), "the camera is fitted on entry");

    // Pan and zoom away, then leave and return to General through the tab
    // control's guarded clicks (the reviewer's scenario).
    h.state_mut().move_preview_camera(0.0, 0.0, 5.0);
    h.run();
    h.get_by_label("Database").click();
    h.run();
    h.get_by_label("General").click();
    h.run();
    assert_eq!(
        h.state().preview_camera(),
        fitted,
        "clicking back to General must refit the camera"
    );
}

#[test]
fn coverage_preview_is_local() {
    // No tile store: entering General and editing a bound must queue no view
    // requests (no coverage/grid job) and download nothing (no `MapTiles` source: cache-only).
    let requests = Rc::new(RefCell::new(Vec::new()));
    let slot = requests.clone();
    let dlg = OptionsDlg::new(&Settings::default());
    let mut h = Harness::builder()
        .with_size(egui::vec2(900.0, 600.0))
        .build_ui_state(
            move |ui, dlg: &mut OptionsDlg| {
                let _ = dlg.show(ui.ctx());
                slot.borrow_mut().extend(dlg.take_view_requests());
            },
            dlg,
        );
    h.run(); // entry: General is the default tab
    h.state_mut().draft.area.max_lat = 61.0; // change a bound
    h.run();
    assert!(
        requests.borrow().is_empty(),
        "the local preview queued background work: {:?}",
        *requests.borrow()
    );
}

#[test]
fn stations_groups_match_designer() {
    let trace = trace_options(OptionsTab::Stations, egui::vec2(1366.0, 768.0), |_| {});
    for group in [
        "groupBox4",
        "groupBox5",
        "groupBox14",
        "groupBox16",
        "groupBox18",
        "groupBox44",
        "groupBox45",
        "groupBox46",
    ] {
        assert_subtree("OptionsDlg", group, None, &trace);
    }
    let reference = gui_ref::load("OptionsDlg");
    for name in [
        "tb_Options_MyCall",
        "tb_Options_MyLoc",
        "tb_Options_MyLat",
        "tb_Options_MyLon",
        "tb_Options_MyElevation",
        "tb_Options_DXCall",
        "tb_Options_DXLoc",
        "tb_Options_DXLat",
        "tb_Options_DXLon",
        "tb_Options_DXElevation",
        "ud_Options_Locator_MaxLength",
        "tb_Options_Band",
        "tb_Options_MyAntennaHeight",
        "tb_Options_MyAntennaGain",
        "tb_Options_MyPower",
        "tb_Options_DXAntennaHeight",
        "tb_Options_DXAntennaGain",
        "tb_Options_DXPower",
    ] {
        let control = reference.controls.iter().find(|c| c.name == name).unwrap();
        let field = trace.iter().find(|e| e.name == name).unwrap();
        let parent = trace.iter().find(|e| e.name == control.parent).unwrap();
        let [x, y] = control.location.unwrap();
        let [w, h] = control.size.unwrap();
        assert_eq!(
            field.rect.min - parent.rect.min,
            egui::vec2(x as f32, y as f32),
            "{name}"
        );
        assert!(
            field.rect.width() >= w as f32 && field.rect.height() >= h as f32,
            "{name}"
        );
    }
}

#[test]
fn plane_feeds_group_matches_designer() {
    for (size, ppp) in [
        (egui::vec2(1366.0, 768.0), 1.0),
        (egui::vec2(900.0, 600.0), 1.0),
        (egui::vec2(900.0, 600.0), 2.0),
    ] {
        let trace = trace_options_with_ppp(OptionsTab::Planes, size, ppp, |_| {});
        assert_subtree("OptionsDlg", "groupBox6", None, &trace);
    }
}

#[test]
fn debug_group_matches_designer() {
    let reference = gui_ref::load("OptionsDlg");
    for (size, ppp) in [
        (egui::vec2(1366.0, 768.0), 1.0),
        (egui::vec2(900.0, 600.0), 1.0),
        (egui::vec2(900.0, 600.0), 2.0),
    ] {
        let trace = trace_options_with_ppp(OptionsTab::Planes, size, ppp, |_| {});
        assert_subtree("OptionsDlg", "groupBox36", None, &trace);
        assert_subtree("OptionsDlg", "groupBox48", None, &trace);
        for name in [
            "groupBox36",
            "groupBox48",
            "cb_Options_TracePositions",
            "label33",
            "label22",
            "int32TextBox1",
            "cb_Options_Planes_ExtendedPlausibilityCheck_Enabled",
            "tb_Options_Planes_Interval",
            "cb_Options_Planes_LogErrors",
        ] {
            let control = reference.controls.iter().find(|c| c.name == name).unwrap();
            let field = trace
                .iter()
                .find(|e| e.name == name)
                .unwrap_or_else(|| panic!("missing {name}"));
            let parent = trace
                .iter()
                .find(|e| e.name == control.parent && e.kind == Kind::Container)
                .unwrap();
            assert_eq!(field.path.last(), Some(&control.parent), "{name}");
            let [x, y] = control.location.unwrap();
            let [w, h] = control.size.unwrap();
            assert_eq!(
                field.rect.min - parent.rect.min,
                egui::vec2(x as f32, y as f32),
                "{name}"
            );
            assert!(
                field.rect.width() >= w as f32 && field.rect.height() >= h as f32,
                "{name}"
            );
        }
    }
}

#[test]
fn database_maintenance_matches_designer() {
    let reference = gui_ref::load("OptionsDlg");
    for (size, ppp) in [
        (egui::vec2(1366.0, 768.0), 1.0),
        (egui::vec2(900.0, 600.0), 1.0),
        (egui::vec2(900.0, 600.0), 2.0),
    ] {
        let trace = trace_options_with_ppp(OptionsTab::Planes, size, ppp, |_| {});
        for group in ["groupBox40", "groupBox26"] {
            assert_subtree("OptionsDlg", group, None, &trace);
            for control in reference
                .controls
                .iter()
                .filter(|c| c.name == group || c.parent == group)
            {
                let rect = rect_of(&trace, &control.name);
                let [x, y] = control.location.unwrap();
                let [w, h] = control.size.unwrap();
                let parent = trace
                    .iter()
                    .find(|e| e.name == control.parent && e.kind == Kind::Container)
                    .unwrap_or_else(|| panic!("{} container not in trace", control.parent))
                    .rect;
                assert_eq!(
                    rect.min - parent.min,
                    egui::vec2(x as f32, y as f32),
                    "{}",
                    control.name
                );
                assert!(
                    rect.width() >= w as f32 && rect.height() >= h as f32,
                    "{}",
                    control.name
                );
            }
        }
    }
}

/// The three render settings the Designer-rect checks run at.
const RENDER_SETTINGS: [(egui::Vec2, f32); 3] = [
    (egui::vec2(1366.0, 768.0), 1.0),
    (egui::vec2(900.0, 600.0), 1.0),
    (egui::vec2(900.0, 600.0), 2.0),
];

/// A harness on the real dialog, opened on `tab`.
fn dialog_harness(tab: OptionsTab, settings: &Settings) -> Harness<'static, OptionsDlg> {
    let mut dlg = OptionsDlg::new(settings);
    dlg.tab = tab;
    let mut h = Harness::builder()
        .with_size(egui::vec2(1366.0, 768.0))
        .build_ui_state(
            |ui, dlg: &mut OptionsDlg| {
                let _ = dlg.show(ui.ctx());
            },
            dlg,
        );
    h.run();
    h
}

#[test]
fn map_overlay_toggles_match_designer() {
    for (size, ppp) in RENDER_SETTINGS {
        let trace = trace_options_with_ppp(OptionsTab::Map, size, ppp, |_| {});
        assert_subtree("OptionsDlg", "groupBox49", None, &trace);
        assert_subtree("OptionsDlg", "groupBox22", None, &trace);
        assert_designer_rects(
            "OptionsDlg",
            &trace,
            &[
                "groupBox23",
                "cb_Options_Airports_Activate",
                "cb_Options_Locators_Activate",
                "cb_Options_Distances_Activated",
                "cb_Options_Watchlist_Activate",
                "cb_Options_Beamwidths_Activate",
                "groupBox49",
                "cb_Options_Map_SmallMarkers",
                "cb_Options_Map_LabelCalls",
                "groupBox22",
                "cb_Options_Gauges_Show",
                "label188",
                "ud_Options_Gauges_Width",
                "label198",
                "cb_Options_Gauges_ForeColor",
            ],
        );
        // Decision 10: the empty placeholder group is not drawn.
        assert!(!trace.iter().any(|e| e.name == "groupBox39"));
        for (name, text) in [
            ("groupBox23", "General"),
            ("cb_Options_Airports_Activate", "Airports"),
            ("cb_Options_Locators_Activate", "Locator Grid"),
            ("cb_Options_Distances_Activated", "Distance Circles"),
            ("cb_Options_Watchlist_Activate", "Watchlist Locations"),
            ("cb_Options_Beamwidths_Activate", "Beamwidths"),
            ("groupBox49", "Multi-Path"),
            (
                "cb_Options_Map_SmallMarkers",
                "Use Small Markers for all Path Marks",
            ),
            (
                "cb_Options_Map_LabelCalls",
                "Show Labels with Callsign at Locations",
            ),
            ("groupBox22", "Tracking Gauges"),
            (
                "cb_Options_Gauges_Show",
                "Show large Tracking Display on map",
            ),
            ("label188", "Azimuth/Elevation Gauge Width:"),
            ("label198", "Gauge ForeColor:"),
        ] {
            let entry = trace.iter().find(|e| e.name == name).unwrap();
            assert_eq!(entry.text.trim(), text, "{name}");
        }
    }

    // The drawn widgets stay inside their groups, and the controls of the left column end
    // before the Designer groups.
    for (size, ppp) in RENDER_SETTINGS {
        let mut dlg = OptionsDlg::new(&Settings::default());
        dlg.tab = OptionsTab::Map;
        let mut h = Harness::builder()
            .with_size(size)
            .with_pixels_per_point(ppp)
            .build_ui_state(
                |ui, dlg: &mut OptionsDlg| {
                    trace::enable(ui.ctx());
                    let _ = dlg.show(ui.ctx());
                },
                dlg,
            );
        let trace = settled_trace(&mut h);
        for (group, labels) in [
            (
                "groupBox23",
                &[
                    "Airports",
                    "Locator Grid",
                    "Distance Circles",
                    "Watchlist Locations",
                    "Beamwidths",
                ][..],
            ),
            (
                "groupBox22",
                &[
                    "Show large Tracking Display on map",
                    "Azimuth/Elevation Gauge Width:",
                    "Gauge ForeColor:",
                ][..],
            ),
            (
                "groupBox49",
                &[
                    "Use Small Markers for all Path Marks",
                    "Show Labels with Callsign at Locations",
                ][..],
            ),
        ] {
            let g = rect_of(&trace, group);
            for label in labels {
                let r = h.get_by_label(label).rect();
                assert!(
                    g.expand(0.5).contains_rect(r),
                    "{label} {r:?} outside {group} {g:?} at {size:?} ppp {ppp}"
                );
            }
        }
        let text_of = |label: &str| {
            h.get_by_role_and_label(egui::accesskit::Role::Label, label)
                .rect()
        };
        let label188 = text_of("Azimuth/Elevation Gauge Width:");
        assert!(label188.right() <= rect_of(&trace, "ud_Options_Gauges_Width").left());
        let label198 = text_of("Gauge ForeColor:");
        let gauges = rect_of(&trace, "groupBox22").expand(0.5);
        assert!(gauges.contains_rect(label188) && gauges.contains_rect(label198));
        assert!(label198.right() <= rect_of(&trace, "cb_Options_Gauges_ForeColor").left());
        let right_column = rect_of(&trace, "groupBox23").left();
        for label in ["Enable Map Preloading", "Thunderforest API key", "show"] {
            let r = h.get_by_label(label).rect();
            assert!(
                r.right() < right_column,
                "{label} {r:?} reaches x {right_column}"
            );
        }
    }

    // The free-standing Map check boxes and the Track tab's gauge check box are gone.
    let h = dialog_harness(OptionsTab::Map, &Settings::default());
    assert!(h.query_by_label("Show beam width").is_none());
    assert!(h.query_by_label("Label calls").is_none());
    let h = dialog_harness(OptionsTab::Track, &Settings::default());
    assert!(h
        .query_by_label("Show tracking values on the map")
        .is_none());
    assert!(h
        .query_by_label("Show large Tracking Display on map")
        .is_none());
}

/// Type `text` into the gauge width field and confirm it with Enter.
fn type_gauge_width(h: &mut Harness<'static, OptionsDlg>, text: &str) {
    use egui::Key;
    h.get_by_role_and_label(
        egui::accesskit::Role::SpinButton,
        "Azimuth/Elevation Gauge Width:",
    )
    .click();
    h.run();
    h.key_press_modifiers(egui::Modifiers::COMMAND, Key::A);
    h.run();
    h.get_all_by_role(egui::accesskit::Role::SpinButton)
        .find(|n| n.accesskit_node().is_focused())
        .expect("the gauge width field has focus")
        .type_text(text);
    h.run();
    h.key_press(Key::Enter);
    h.run();
}

#[test]
fn gauge_controls_match_designer() {
    use airscout::ui::map_track::{gauge_color, KNOWN_COLORS};
    use egui::accesskit::Role;

    let mut h = dialog_harness(OptionsTab::Map, &Settings::default());
    let width = h.get_by_role_and_label(Role::SpinButton, "Azimuth/Elevation Gauge Width:");
    let node = width.accesskit_node();
    assert_eq!(node.numeric_value(), Some(175.0));
    assert_eq!(node.min_numeric_value(), Some(175.0));
    assert_eq!(node.max_numeric_value(), Some(1000.0));
    for (typed, stored) in [("5000", 1000), ("10", 175), ("300.6", 301), ("420", 420)] {
        type_gauge_width(&mut h, typed);
        assert_eq!(h.state().draft.gui.gauge_width, stored, "typed {typed}");
    }

    // A stored width outside the range is shown as is, not rewritten.
    let mut s = Settings::default();
    s.gui.gauge_width = 2000;
    let mut h = dialog_harness(OptionsTab::Map, &s);
    h.run();
    assert_eq!(h.state().draft.gui.gauge_width, 2000);

    // `cb_Options_Gauges_ForeColor`: a drop-down list of every `KnownColor`, shown as
    // `Color.ToString()`, storing `ToKnownColor().ToString()`.
    assert_eq!(KNOWN_COLORS.len(), 174);
    assert_eq!(KNOWN_COLORS[0].0, "ActiveBorder");
    assert_eq!(KNOWN_COLORS[173].0, "MenuHighlight");
    let mut h = dialog_harness(OptionsTab::Map, &Settings::default());
    let combo = h.get_by_role_and_label(Role::ComboBox, "Gauge ForeColor:");
    assert_eq!(combo.value().as_deref(), Some("Color [Black]"));
    combo.click();
    h.run();
    h.get_by_label("Color [ActiveCaption]").click();
    h.run();
    assert_eq!(h.state().draft.gui.gauge_forecolor, "ActiveCaption");

    // An unknown stored name is kept and painted black (the C# fallback).
    let mut s = Settings::default();
    s.gui.gauge_forecolor = "NoSuchColor".into();
    let mut h = dialog_harness(OptionsTab::Map, &s);
    h.run();
    assert_eq!(h.state().draft.gui.gauge_forecolor, "NoSuchColor");
    assert_eq!(gauge_color("NoSuchColor"), egui::Color32::BLACK);
    assert_eq!(gauge_color("Red"), egui::Color32::from_rgb(255, 0, 0));
    assert_eq!(
        gauge_color("ActiveCaption"),
        egui::Color32::from_rgb(153, 180, 209)
    );
    assert_eq!(
        gauge_color("Transparent"),
        egui::Color32::from_rgba_unmultiplied(255, 255, 255, 0)
    );

    // The gauge painter follows the width (`gm_Main_SizeChanged`, `MapDlg.cs:5664-5694`).
    use airscout::ui::map_track::gauge_rects;
    let map = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1000.0, 700.0));
    let (frame, rig) = gauge_rects(map, 175);
    assert_eq!(
        frame,
        egui::Rect::from_min_size(egui::pos2(610.0, 505.0), egui::vec2(370.0, 175.0))
    );
    assert_eq!(
        rig,
        egui::Rect::from_min_size(egui::pos2(610.0, 408.0), egui::vec2(370.0, 87.0))
    );
    assert_eq!(gauge_rects(map, 100), (frame, rig), "at least 175");
    assert_eq!(gauge_rects(map, 300).0.width(), 620.0);
    assert_eq!(
        gauge_rects(map, 1000).0.width(),
        1020.0,
        "at most half the map"
    );
}

/// The `groupBox58` children and the `groupBox23` toggle of the user-supplied overlay.
const OVERLAY_CONTROLS: [&str; 15] = [
    "groupBox58",
    "label209",
    "tb_Options_UserSupplied_Filename",
    "btn_Options_UserSupplied_Filename",
    "label210",
    "pc_Options_UserSupplied_Opacity",
    "label200",
    "tb_Options_UserSupplied_MinLat",
    "label208",
    "cb_Options_UserSupplied_MinLon",
    "label34",
    "cb_Options_UserSupplied_MaxLat",
    "label204",
    "cb_Options_UserSupplied_MaxLon",
    "cb_Options_ShowUserSuppliedOverlay",
];

/// Type `text` into the spin button labelled `label` and confirm it with Enter.
fn type_spin(h: &mut Harness<'static, OptionsDlg>, label: &str, text: &str) {
    use egui::Key;
    h.get_by_role_and_label(egui::accesskit::Role::SpinButton, label)
        .click();
    h.run();
    h.key_press_modifiers(egui::Modifiers::COMMAND, Key::A);
    h.run();
    h.get_all_by_role(egui::accesskit::Role::SpinButton)
        .find(|n| n.accesskit_node().is_focused())
        .unwrap_or_else(|| panic!("{label} has focus"))
        .type_text(text);
    h.run();
    h.key_press(Key::Enter);
    h.run();
}

#[test]
fn overlay_group_matches_designer() {
    use egui::accesskit::Role;

    for (size, ppp) in RENDER_SETTINGS {
        let trace = trace_options_with_ppp(OptionsTab::Map, size, ppp, |_| {});
        assert_subtree("OptionsDlg", "groupBox58", None, &trace);
        assert_subtree("OptionsDlg", "groupBox23", None, &trace);
        assert_designer_rects("OptionsDlg", &trace, &OVERLAY_CONTROLS);
        for (name, text) in [
            ("groupBox58", "User supplied Overlay"),
            ("label209", "Filename:"),
            ("btn_Options_UserSupplied_Filename", "Select"),
            ("label210", "Opacity:"),
            ("label200", "Min. Lat:"),
            ("label208", "Min. Lon:"),
            ("label34", "Max. Lat:"),
            ("label204", "Max. Lon:"),
            ("cb_Options_ShowUserSuppliedOverlay", "User Supplied"),
        ] {
            let entry = trace.iter().find(|e| e.name == name).unwrap();
            assert_eq!(entry.text.trim(), text, "{name}");
        }
    }

    // The drawn widgets stay inside the group, each label ends before its field, and the
    // Select button ends inside the group.
    for (size, ppp) in RENDER_SETTINGS {
        let mut dlg = OptionsDlg::new(&Settings::default());
        dlg.tab = OptionsTab::Map;
        let mut h = Harness::builder()
            .with_size(size)
            .with_pixels_per_point(ppp)
            .build_ui_state(
                |ui, dlg: &mut OptionsDlg| {
                    trace::enable(ui.ctx());
                    let _ = dlg.show(ui.ctx());
                },
                dlg,
            );
        let trace = settled_trace(&mut h);
        let group = rect_of(&trace, "groupBox58").expand(0.5);
        for (label, field) in [
            ("Filename:", "tb_Options_UserSupplied_Filename"),
            ("Opacity:", "pc_Options_UserSupplied_Opacity"),
            ("Min. Lat:", "tb_Options_UserSupplied_MinLat"),
            ("Min. Lon:", "cb_Options_UserSupplied_MinLon"),
            ("Max. Lat:", "cb_Options_UserSupplied_MaxLat"),
            ("Max. Lon:", "cb_Options_UserSupplied_MaxLon"),
        ] {
            let r = h.get_by_role_and_label(Role::Label, label).rect();
            assert!(
                group.contains_rect(r),
                "{label} {r:?} outside groupBox58 {group:?} at {size:?} ppp {ppp}"
            );
            assert!(
                r.right() <= rect_of(&trace, field).left(),
                "{label} {r:?} reaches {field} at {size:?} ppp {ppp}"
            );
        }
        let select = h.get_by_role_and_label(Role::Button, "Select").rect();
        assert!(
            group.contains_rect(select),
            "Select {select:?} at ppp {ppp}"
        );
        let toggle = h.get_by_label("User Supplied").rect();
        let general = rect_of(&trace, "groupBox23").expand(0.5);
        assert!(general.contains_rect(toggle), "User Supplied {toggle:?}");
    }

    // The fields show the C# defaults.
    let mut h = dialog_harness(OptionsTab::Map, &Settings::default());
    for (label, value, min, max) in [
        ("Min. Lat:", 49.0, -90.0, 90.0),
        ("Max. Lat:", 59.0, -90.0, 90.0),
        ("Min. Lon:", -14.5, -180.0, 180.0),
        ("Max. Lon:", 6.0, -180.0, 180.0),
        ("Opacity:", 0.5, 0.0, 1.0),
    ] {
        let node = h.get_by_role_and_label(Role::SpinButton, label);
        let node = node.accesskit_node();
        assert_eq!(node.numeric_value(), Some(value), "{label}");
        assert_eq!(node.min_numeric_value(), Some(min), "{label}");
        assert_eq!(node.max_numeric_value(), Some(max), "{label}");
    }
    // `PercentageControl` shows the value as a whole percentage.
    assert_eq!(
        h.get_by_role_and_label(Role::SpinButton, "Opacity:")
            .value()
            .as_deref(),
        Some("50%")
    );
    let filename = h.get_by_role_and_label(Role::TextInput, "Filename:");
    assert_eq!(filename.value().as_deref(), Some(""));
    assert!(!h.state().draft.gui.overlay_enabled);
    assert_eq!(h.state().draft.gui.overlay_filename, None);

    // Edits reach the draft: a percentage, a fraction, and the clamped bounds.
    for (typed, stored) in [("30%", 0.3), ("0.7", 0.7), ("250%", 1.0), ("-5", 0.0)] {
        type_spin(&mut h, "Opacity:", typed);
        let got = h.state().draft.gui.overlay_opacity;
        assert!((got - stored).abs() < 1e-6, "typed {typed}: {got}");
    }
    for (label, typed, stored) in [
        ("Min. Lat:", "47.25", 47.25),
        ("Max. Lat:", "95", 90.0),
        ("Min. Lon:", "-200", -180.0),
        ("Max. Lon:", "12.5", 12.5),
    ] {
        type_spin(&mut h, label, typed);
        let g = &h.state().draft.gui;
        let got = match label {
            "Min. Lat:" => g.overlay_min_lat,
            "Max. Lat:" => g.overlay_max_lat,
            "Min. Lon:" => g.overlay_min_lon,
            _ => g.overlay_max_lon,
        };
        assert_eq!(got, stored, "{label} typed {typed}");
    }
    h.get_by_label("User Supplied").click();
    h.run();
    assert!(h.state().draft.gui.overlay_enabled);
    h.get_by_role_and_label(Role::TextInput, "Filename:")
        .click();
    h.run();
    h.get_by_role_and_label(Role::TextInput, "Filename:")
        .type_text("overlay.png");
    h.run();
    assert_eq!(
        h.state().draft.gui.overlay_filename.as_deref(),
        Some(std::path::Path::new("overlay.png"))
    );

    // Stored values outside the field ranges are shown as they are, not rewritten.
    let mut s = Settings::default();
    s.gui.overlay_min_lat = -120.0;
    s.gui.overlay_max_lon = 200.0;
    s.gui.overlay_opacity = 1.5;
    s.gui.overlay_filename = Some("/data/TE1ST overlay.png".into());
    let mut h = dialog_harness(OptionsTab::Map, &s);
    h.run();
    let g = &h.state().draft.gui;
    assert_eq!(
        (g.overlay_min_lat, g.overlay_max_lon, g.overlay_opacity),
        (-120.0, 200.0, 1.5)
    );
    assert_eq!(g.overlay_filename, s.gui.overlay_filename);
    assert_eq!(
        h.get_by_role_and_label(Role::TextInput, "Filename:")
            .value()
            .as_deref(),
        Some("/data/TE1ST overlay.png")
    );
}

/// The pages `tabs`, each traced in its own settled frame at `size` / `ppp`, merged into one
/// trace (the frame plus each page body).
fn trace_options_pages(tabs: &[OptionsTab], size: egui::Vec2, ppp: f32) -> Vec<Entry> {
    merge_traces(
        tabs.iter()
            .map(|&tab| trace_options_with_ppp(tab, size, ppp, |_| {})),
    )
}

/// The `groupBox7` controls drawn at their Designer rects (`cb_Options_InfoWin_Speed` is
/// checked separately: it moves into `groupBox33`).
const INFO_WINDOW_CONTROLS: [&str; 27] = [
    "groupBox7",
    "label72",
    "rb_Options_InfoWin_Metric",
    "rb_Options_InfoWin_Imperial",
    "label62",
    "tb_Options_Map_ToolTipFont",
    "groupBox29",
    "cb_Options_InfoWin_Position",
    "cb_Options_InfoWin_Alt",
    "cb_Options_InfoWin_Track",
    "cb_Options_InfoWin_Type",
    "label74",
    "groupBox33",
    "cb_Options_InfoWin_Dist",
    "cb_Options_InfoWin_Time",
    "cb_Options_InfoWin_Angle",
    "cb_Options_InfoWin_Epsilon",
    "cb_Options_InfoWin_Squint",
    "label75",
    "groupBox34",
    "cb_Options_InfoWin_MyAzimuth",
    "cb_Options_InfoWin_MyElevation",
    "cb_Options_InfoWin_MyDoppler",
    "cb_Options_InfoWin_DXAzimuth",
    "cb_Options_InfoWin_DXElevation",
    "cb_Options_InfoWin_DXDoppler",
    "label76",
];

#[test]
fn info_window_matches_designer() {
    use egui::accesskit::Role;

    for (size, ppp) in RENDER_SETTINGS {
        let trace = trace_options_with_ppp(OptionsTab::Map, size, ppp, |_| {});
        assert_subtree("OptionsDlg", "groupBox7", None, &trace);
        assert_designer_rects("OptionsDlg", &trace, &INFO_WINDOW_CONTROLS);
        // The visibility captions sit inside their column box, at its bottom.
        for (name, column, text) in [
            ("label74", "groupBox29", "Always visible"),
            (
                "label75",
                "groupBox33",
                "Visible only in detailed window when crossing",
            ),
            (
                "label76",
                "groupBox34",
                "Visible only in detailed window and when tracking",
            ),
        ] {
            let entry = trace.iter().find(|e| e.name == name).unwrap();
            assert_eq!(entry.text, text, "{name}");
            assert_eq!(entry.path.last().map(String::as_str), Some(column));
            let column = rect_of(&trace, column);
            assert_eq!(entry.rect.min.y - column.min.y, 136.0, "{name}");
        }
        // `cb_Options_InfoWin_Speed` lies outside `groupBox7`'s Designer rect; it moves into
        // the detailed-mode column, below Squint.
        let speed = trace
            .iter()
            .find(|e| e.name == "cb_Options_InfoWin_Speed")
            .expect("Plane Speed in trace");
        assert_eq!(speed.text, "Plane Speed");
        assert_eq!(speed.path.last().map(String::as_str), Some("groupBox33"));
        let column = trace
            .iter()
            .find(|e| e.name == "groupBox33" && e.kind == Kind::Container)
            .unwrap()
            .rect;
        assert_eq!(speed.rect.min - column.min, egui::vec2(11.0, 115.0));
        assert!(
            column.contains_rect(speed.rect),
            "{:?} {column:?}",
            speed.rect
        );
        // The font row: the caption and the read-only field; no font picker (Decision 9).
        assert_eq!(rect_text(&trace, "label62"), "Font:");
        assert!(!trace.iter().any(|e| e.name == "btn_Options_SelectFont"));
        // Every Info Window widget stays inside groupBox7 and its column box.
        let mut dlg = OptionsDlg::new(&Settings::default());
        dlg.tab = OptionsTab::Map;
        let mut h = Harness::builder()
            .with_size(size)
            .with_pixels_per_point(ppp)
            .build_ui_state(
                |ui, dlg: &mut OptionsDlg| {
                    trace::enable(ui.ctx());
                    let _ = dlg.show(ui.ctx());
                },
                dlg,
            );
        let trace = settled_trace(&mut h);
        for (column, labels) in [
            (
                "groupBox29",
                &[
                    "Plane Position",
                    "Plane Altitude",
                    "Plane Track",
                    "Plane Type",
                    "Always visible",
                ][..],
            ),
            (
                "groupBox33",
                &[
                    "Crossing Distance",
                    "Crossing Time",
                    "Crossing Angle",
                    "Elevation Angles",
                    "Squint Angle",
                    "Plane Speed",
                    "Visible only in detailed window when crossing",
                ][..],
            ),
            (
                "groupBox34",
                &[
                    "My Azimuth",
                    "My Elevation",
                    "My Doppler",
                    "DX Azimuth",
                    "DX Elevation",
                    "DX Doppler",
                    "Visible only in detailed window and when tracking",
                ][..],
            ),
        ] {
            let g = rect_of(&trace, column).expand(0.5);
            for label in labels {
                let r = h.get_by_label(label).rect();
                assert!(
                    g.contains_rect(r),
                    "{label} {r:?} outside {column} {g:?} at {size:?} ppp {ppp}"
                );
            }
        }
        let info = rect_of(&trace, "groupBox7").expand(0.5);
        for label in ["Units:", "Metric", "Imperial", "Font:"] {
            let r = h.get_by_label(label).rect();
            assert!(info.contains_rect(r), "{label} {r:?} at ppp {ppp}");
        }
    }

    // Units are mutually-exclusive radio buttons; the font field is read-only.
    let mut h = dialog_harness(OptionsTab::Map, &Settings::default());
    assert_eq!(
        h.get_by_role_and_label(Role::RadioButton, "Metric")
            .accesskit_node()
            .toggled(),
        Some(egui::accesskit::Toggled::True)
    );
    h.get_by_role_and_label(Role::RadioButton, "Imperial")
        .click();
    h.run();
    let w = &h.state().draft.gui.info_win;
    assert!(w.imperial && !w.metric);
    h.get_by_role_and_label(Role::RadioButton, "Metric").click();
    h.run();
    let w = &h.state().draft.gui.info_win;
    assert!(w.metric && !w.imperial);
    let font = h.get_by_role_and_label(Role::TextInput, "Font:");
    assert_eq!(font.value().as_deref(), Some("egui default"));
    font.click();
    h.run();
    h.get_by_role_and_label(Role::TextInput, "Font:")
        .type_text("Arial");
    h.run();
    assert_eq!(
        h.get_by_role_and_label(Role::TextInput, "Font:")
            .value()
            .as_deref(),
        Some("egui default")
    );
    // The check boxes edit their InfoWin fields.
    h.get_by_label("Plane Speed").click();
    h.run();
    assert!(h.state().draft.gui.info_win.speed);
    h.get_by_label("DX Doppler").click();
    h.run();
    assert!(h.state().draft.gui.info_win.dx_doppler);

    // Stored units with both (or neither) flag set are shown, not rewritten.
    let mut s = Settings::default();
    s.gui.info_win.metric = true;
    s.gui.info_win.imperial = true;
    let mut h = dialog_harness(OptionsTab::Map, &s);
    h.run();
    assert_eq!(h.state().draft.gui.info_win, s.gui.info_win);

    // The Info Window controls are gone from the Planes tab.
    let trace = trace_options(OptionsTab::Planes, egui::vec2(1366.0, 768.0), |_| {});
    assert!(!trace
        .iter()
        .any(|e| e.name.starts_with("cb_Options_InfoWin") || e.name.starts_with("rb_Options")));
    let h = dialog_harness(OptionsTab::Planes, &Settings::default());
    assert!(h.query_by_label("Plane info window").is_none());
    assert!(h.query_by_label("My azimuth").is_none());
}

/// The recorded text of `name`.
fn rect_text(t: &[Entry], name: &str) -> String {
    t.iter()
        .find(|e| e.name == name)
        .unwrap_or_else(|| panic!("{name} not in trace"))
        .text
        .clone()
}

#[test]
fn whole_options_matches_reference() {
    for (size, ppp) in RENDER_SETTINGS {
        let trace = trace_options_pages(&all_tabs(), size, ppp);
        assert_whole_options(&trace, &format!("{size:?} ppp {ppp}"));
    }
}

#[test]
fn allowlist_only_deviations() {
    assert_allowlist("OptionsDlg");
}

#[test]
fn map_icon_and_position_filter_groups_match_designer() {
    use egui::accesskit::Role;

    for (size, ppp) in RENDER_SETTINGS {
        let trace = trace_options_with_ppp(OptionsTab::Map, size, ppp, |_| {});
        for group in ["groupBox2", "groupBox30"] {
            assert_subtree("OptionsDlg", group, None, &trace);
        }
        assert_designer_rects(
            "OptionsDlg",
            &trace,
            &[
                "groupBox2",
                "label61",
                "cb_Options_Map_Provider",
                "label148",
                "ud_Options_Map_Opacity",
                "cb_Options_Map_Preloader_Enabled",
                "label144",
                "ud_Options_Map_Preloader_MaxZoom",
                "label29",
                "tb_Options_Map_Update_Interval",
                "label97",
                "groupBox30",
                "label80",
                "tb_Options_Planes_IconSize_L",
                "label83",
                "tb_Options_Planes_IconSize_M",
                "label82",
                "tb_Options_Planes_IconSize_H",
                "label81",
                "tb_Options_Planes_IconSize_S",
                "label84",
            ],
        );
        let trace = trace_options_with_ppp(OptionsTab::Planes, size, ppp, |_| {});
        assert_subtree("OptionsDlg", "groupBox38", None, &trace);
        assert_designer_rects(
            "OptionsDlg",
            &trace,
            &[
                "groupBox38",
                "label5",
                "tb_Options_Planes_MinAlt",
                "label9",
                "label7",
                "tb_Options_Planes_MaxAlt",
                "label8",
                "label1",
                "tb_Options_Planes_Positions_TTL",
                "label2",
            ],
        );

        // The drawn texts stay inside their groups and clear of the fields below/right.
        for (tab, group, labels) in [
            (
                OptionsTab::Map,
                "groupBox2",
                &[
                    "Map Opacity:",
                    "Enable Map Preloading",
                    "Update screen every ",
                    "second(s).",
                ][..],
            ),
            (
                OptionsTab::Map,
                "groupBox30",
                &[
                    "Light:",
                    "Medium:",
                    "Heavy:",
                    "Super:",
                    "Restart of AirScout required!",
                ][..],
            ),
            (
                OptionsTab::Planes,
                "groupBox38",
                &[
                    "Minimal Altitude:",
                    "Maximal Altitude:",
                    "Discard plane when last position report is older than:",
                    "mins.",
                ][..],
            ),
        ] {
            let mut dlg = OptionsDlg::new(&Settings::default());
            dlg.tab = tab;
            let mut h = Harness::builder()
                .with_size(size)
                .with_pixels_per_point(ppp)
                .build_ui_state(
                    |ui, dlg: &mut OptionsDlg| {
                        trace::enable(ui.ctx());
                        let _ = dlg.show(ui.ctx());
                    },
                    dlg,
                );
            let trace = settled_trace(&mut h);
            let g = rect_of(&trace, group).expand(0.5);
            for label in labels {
                let r = h.get_by_label(label).rect();
                assert!(
                    g.contains_rect(r),
                    "{label} {r:?} outside {group} {g:?} at {size:?} ppp {ppp}"
                );
            }
            if group == "groupBox2" {
                let caption = h
                    .get_by(|n| {
                        n.role() == Role::Label
                            && [n.label(), n.value()]
                                .into_iter()
                                .flatten()
                                .any(|t| t.starts_with("You can select different map provider"))
                    })
                    .rect();
                let combo = rect_of(&trace, "cb_Options_Map_Provider");
                assert!(
                    caption.bottom() <= combo.top() && g.contains_rect(caption),
                    "label61 {caption:?} reaches the provider list {combo:?} at ppp {ppp}"
                );
            }
        }
    }

    // The fields edit their settings; stored values outside a field's range are kept.
    let mut s = Settings::default();
    s.gui.planes_icon_size = [2, 32, 48, 300];
    s.planes_max_alt_m = 150_000;
    let mut h = dialog_harness(OptionsTab::Map, &s);
    h.run();
    assert_eq!(h.state().draft.gui.planes_icon_size, [2, 32, 48, 300]);
    type_spin(&mut h, "Light:", "20");
    assert_eq!(h.state().draft.gui.planes_icon_size[0], 20);
    type_spin(&mut h, "Update screen every ", "7");
    assert_eq!(h.state().draft.gui.map_update_s, 7);
    type_spin(&mut h, "Map Opacity:", "40%");
    assert!((h.state().draft.gui.map_opacity - 0.4).abs() < 1e-6);
    let mut h = dialog_harness(OptionsTab::Planes, &s);
    h.run();
    assert_eq!(h.state().draft.planes_max_alt_m, 150_000);
    type_spin(&mut h, "Minimal Altitude:", "1500");
    assert_eq!(h.state().draft.planes_min_alt_m, 1500);
    type_spin(
        &mut h,
        "Discard plane when last position report is older than:",
        "9",
    );
    assert_eq!(h.state().draft.planes_position_ttl_min, 9);
}

/// A harness on the real dialog with the frame trace on, opened on `tab` at `size` and `ppp`.
/// The body text is drawn at `body` points.
fn traced_harness(
    tab: OptionsTab,
    settings: &Settings,
    size: egui::Vec2,
    ppp: f32,
    body: f32,
) -> Harness<'static, OptionsDlg> {
    let mut dlg = OptionsDlg::new(settings);
    dlg.tab = tab;
    Harness::builder()
        .with_size(size)
        .with_pixels_per_point(ppp)
        .build_ui_state(
            move |ui, dlg: &mut OptionsDlg| {
                trace::enable(ui.ctx());
                ui.ctx().global_style_mut(|style| {
                    style
                        .text_styles
                        .insert(egui::TextStyle::Body, egui::FontId::proportional(body));
                });
                let _ = dlg.show(ui.ctx());
            },
            dlg,
        )
}

#[test]
fn map_labels_end_before_the_next_control() {
    use egui::accesskit::Role;

    // The egui default body font (14 pt), and a large one that does not fit the Designer rects:
    // the labels then fall back to the small font instead of running into the next control.
    let large = [(egui::vec2(1366.0, 768.0), 1.0, 20.0)];
    for (size, ppp, body) in RENDER_SETTINGS
        .map(|(size, ppp)| (size, ppp, 14.0))
        .into_iter()
        .chain(large)
    {
        let mut h = traced_harness(OptionsTab::Map, &Settings::default(), size, ppp, body);
        let trace = settled_trace(&mut h);
        for (text, next) in [
            ("Thunderforest API key", "tb_Options_Map_ThunderforestKey"),
            ("second(s).", "label144"),
        ] {
            let label = h.get_by_role_and_label(Role::Label, text).rect();
            let next_rect = rect_of(&trace, next);
            assert!(
                label.right() <= next_rect.left(),
                "{text} {label:?} reaches {next} {next_rect:?} at {size:?} ppp {ppp} body {body}"
            );
        }
    }
}

/// Every numeric field ported in Phase 3A uses the C# Designer range
/// (`OptionsDlg.Designer.cs`): an edit is clamped to it and the C# minimum is accepted.
#[test]
fn options_number_fields_use_designer_ranges() {
    use airscout::ui::options::validate;

    let s = Settings::default();
    let mut h = dialog_harness(OptionsTab::Planes, &s);
    for (label, text, read, want) in [
        // tb_Options_Planes_MinAlt / MaxAlt: 0..20000 (:7431-7434, :7417-7420).
        (
            "Minimal Altitude:",
            "25000",
            (|d: &Settings| f64::from(d.planes_min_alt_m)) as fn(&Settings) -> f64,
            20_000.0,
        ),
        (
            "Maximal Altitude:",
            "25000",
            |d: &Settings| f64::from(d.planes_max_alt_m),
            20_000.0,
        ),
        // tb_Options_Planes_Positions_TTL: 0..30 (:7403-7406).
        (
            "Discard plane when last position report is older than:",
            "0",
            |d| d.planes_position_ttl_min as f64,
            0.0,
        ),
        (
            "Discard plane when last position report is older than:",
            "45",
            |d| d.planes_position_ttl_min as f64,
            30.0,
        ),
        // tb_Options_Planes_MaxDelta: 0..15000 (:1194-1198).
        (
            "Max. el. delta path to plane",
            "20000",
            |d| d.planes_max_delta_m,
            15_000.0,
        ),
    ] {
        type_spin(&mut h, label, text);
        assert_eq!(read(&h.state().draft), want, "{label} typed {text}");
    }

    let mut h = dialog_harness(OptionsTab::Map, &s);
    for (label, text, index, want) in [
        // tb_Options_Planes_IconSize_*: 0..128 (:6732-6777).
        ("Light:", "200", 0, 128),
        ("Medium:", "0", 1, 0),
        ("Heavy:", "100", 2, 100),
        ("Super:", "129", 3, 128),
    ] {
        type_spin(&mut h, label, text);
        assert_eq!(
            h.state().draft.gui.planes_icon_size[index],
            want,
            "{label} typed {text}"
        );
    }
    // tb_Options_Map_Update_Interval: 0..3600 (:7059-7062).
    type_spin(&mut h, "Update screen every ", "0");
    assert_eq!(h.state().draft.gui.map_update_s, 0);
    type_spin(&mut h, "Update screen every ", "4000");
    assert_eq!(h.state().draft.gui.map_update_s, 3600);

    // The validation accepts the C# minimums.
    let mut d = Settings::default();
    d.gui.map_update_s = 0;
    d.planes_position_ttl_min = 0;
    d.gui.planes_icon_size = [0; 4];
    assert_eq!(validate(&d), Vec::<String>::new());
}

/// An `Int32TextBox` takes digits only, so its field stores whole numbers, also when the setting
/// is an `f64`: a typed 12.6 is rounded.
#[test]
fn int32_fields_store_whole_numbers() {
    let s = Settings::default();
    let mut h = dialog_harness(OptionsTab::Planes, &s);
    type_spin(&mut h, "Minimal Altitude:", "12.6");
    assert_eq!(h.state().draft.planes_min_alt_m, 13);
    type_spin(&mut h, "Max. el. delta path to plane", "12.6");
    assert_eq!(h.state().draft.planes_max_delta_m, 13.0);
    type_spin(
        &mut h,
        "Maximal Path Midpoint Circumcircle\n(Filter AUTO = 0)\n(Filter OFF = -1):",
        "12.6",
    );
    assert_eq!(h.state().draft.gui.planes_filter_max_circumcircle_km, 13.0);
    let mut h = dialog_harness(OptionsTab::Map, &s);
    type_spin(&mut h, "Heavy:", "12.6");
    assert_eq!(h.state().draft.gui.planes_icon_size[2], 13);
}

#[test]
fn out_of_range_stored_coverage_and_heights_are_not_rewritten() {
    // `tb_Coverage_*` (±90/±180) and the antenna heights (0..10000) clamp only what the user
    // types; showing the page leaves a stored value outside the range as it is.
    let mut s = Settings::default();
    s.area.max_lat = 95.0;
    s.area.min_lon = -200.0;
    let mut h = dialog_harness(OptionsTab::General, &s);
    h.run();
    assert_eq!(h.state().draft.area, s.area);

    let s = Settings {
        my_height_m: 20_000.0,
        dx_height_m: -5.0,
        ..Settings::default()
    };
    let mut h = dialog_harness(OptionsTab::Stations, &s);
    h.run();
    assert_eq!(h.state().draft.my_height_m, 20_000.0);
    assert_eq!(h.state().draft.dx_height_m, -5.0);
}

#[test]
fn planes_tab_draws_no_feed_info_paragraph() {
    // The feed info is the hover text of each feed in the combo (`cb_Options_Planes_Feed*`);
    // the page draws no extra paragraph under `groupBox36`.
    let s = Settings::default();
    let infos: Vec<String> = (1..=3)
        .filter_map(|slot| as_feeds::registry::feed_by_name(s.feed_slot(slot)))
        .map(|f| f.info().to_string())
        .filter(|info| !info.is_empty())
        .collect();
    assert!(!infos.is_empty(), "the default feed has an info text");
    let h = dialog_harness(OptionsTab::Planes, &s);
    for info in infos {
        assert!(h.query_by_label(&info).is_none(), "drawn: {info:?}");
    }
}

#[test]
fn gauge_color_swatch_selects_and_names_ignore_case() {
    use airscout::ui::map_track::gauge_color;
    use egui::accesskit::Role;

    // A click on the swatch selects the colour, like a click on its text.
    let mut h = dialog_harness(OptionsTab::Map, &Settings::default());
    h.get_by_role_and_label(Role::ComboBox, "Gauge ForeColor:")
        .click();
    h.run();
    let text = h.get_by_label("Color [ActiveCaption]").rect();
    // The swatch sits left of the text, one item spacing away, 28 pt wide at the default style.
    let at = egui::pos2(text.left() - 22.0, text.center().y);
    h.event(egui::Event::PointerMoved(at));
    h.run();
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
        h.run();
    }
    assert_eq!(h.state().draft.gui.gauge_forecolor, "ActiveCaption");

    // `Color.FromName` ignores case: a stored "red" selects and paints Red, and is kept.
    let mut s = Settings::default();
    s.gui.gauge_forecolor = "red".into();
    let mut h = dialog_harness(OptionsTab::Map, &s);
    h.run();
    let combo = h.get_by_role_and_label(Role::ComboBox, "Gauge ForeColor:");
    assert_eq!(combo.value().as_deref(), Some("Color [Red]"));
    assert_eq!(h.state().draft.gui.gauge_forecolor, "red");
    assert_eq!(gauge_color("red"), egui::Color32::from_rgb(255, 0, 0));
    assert_eq!(gauge_color("ACTIVECAPTION"), gauge_color("ActiveCaption"));
}

/// The five model pages with their description group, Info group, map and copyright button.
const ELEVATION_PAGES: [(OptionsTab, &str, &str, &str, &str, &str); 5] = [
    (
        OptionsTab::Globe,
        "GLOBE",
        "groupBox10",
        "groupBox41",
        "groupBox11",
        "gm_Options_GLOBE",
    ),
    (
        OptionsTab::Srtm3,
        "SRTM3",
        "groupBox8",
        "groupBox42",
        "groupBox9",
        "gm_Options_SRTM3",
    ),
    (
        OptionsTab::Srtm1,
        "SRTM1",
        "groupBox12",
        "groupBox43",
        "groupBox13",
        "gm_Options_SRTM1",
    ),
    (
        OptionsTab::Aster3,
        "ASTER3",
        "groupBox53",
        "groupBox51",
        "groupBox52",
        "gm_Options_ASTER3",
    ),
    (
        OptionsTab::Aster1,
        "ASTER1",
        "groupBox56",
        "groupBox54",
        "groupBox55",
        "gm_Options_ASTER1",
    ),
];

#[test]
fn elevation_pages_match_designer() {
    let reference = gui_ref::load("OptionsDlg");
    for (size, ppp) in RENDER_SETTINGS {
        for (tab, m, use_group, description, info, map) in ELEVATION_PAGES {
            let trace = trace_options_with_ppp(tab, size, ppp, |_| {});
            // The use group with both check boxes.
            assert_subtree("OptionsDlg", use_group, None, &trace);
            assert_subtree("OptionsDlg", description, None, &trace);
            // The Info group holds the map and, after it, the Rust-only coverage button
            // (allowlisted extra).
            assert_subtree("OptionsDlg", info, None, &trace);
            let copyright = format!("btn_Options_{m}_Copyright");
            assert_subtree("OptionsDlg", &copyright, None, &trace);
            assert_eq!(
                rect_text(&trace, &copyright),
                "Licence/Copyright \nInformation"
            );
            let check = format!("cb_Options_Elevation_{m}");
            let keep = format!("cb_Options_Elevation_{m}_EnableCache");
            assert_eq!(rect_text(&trace, &keep), "Keep downloaded elevation tiles");
            let mut names: Vec<String> = vec![
                use_group.into(),
                check,
                keep,
                description.into(),
                info.into(),
                copyright,
            ];
            names.extend(
                reference
                    .controls
                    .iter()
                    .filter(|c| c.parent == description)
                    .map(|c| c.name.clone()),
            );
            let names: Vec<&str> = names.iter().map(String::as_str).collect();
            assert_designer_rects("OptionsDlg", &trace, &names);
            // The map is docked Fill in the Info group: it fills the group's client area.
            let group = trace
                .iter()
                .find(|e| e.name == info && e.kind == Kind::Container)
                .unwrap()
                .rect;
            let map_rect = rect_of(&trace, map);
            let control = reference.controls.iter().find(|c| c.name == map).unwrap();
            let [x, y] = control.location.unwrap();
            let [w, h] = control.size.unwrap();
            assert_eq!(
                map_rect.min - group.min,
                egui::vec2(x as f32, y as f32),
                "{map}"
            );
            assert!(
                map_rect.width() >= w as f32 && map_rect.height() >= h as f32,
                "{map} {map_rect:?} smaller than {w}x{h}"
            );
            // The coverage button is inside the Info group, after the map.
            let button = format!("btn_Options_{m}_ShowCoverage");
            let entry = trace.iter().find(|e| e.name == button).unwrap();
            assert_eq!(entry.path.last().map(String::as_str), Some(info));
            assert_eq!(entry.text, "Show coverage");
            let at = |name: &str| trace.iter().position(|e| e.name == name).unwrap();
            assert!(at(map) < at(&button), "{button} drawn before {map}");
            assert!(group.contains_rect(entry.rect), "{button} outside {info}");
        }
    }
}

/// A harness on the real dialog that collects every view request.
fn requests_harness(
    settings: &Settings,
) -> (Harness<'static, OptionsDlg>, Rc<RefCell<Vec<ViewRequest>>>) {
    let requests = Rc::new(RefCell::new(Vec::new()));
    let slot = requests.clone();
    let h = Harness::builder()
        .with_size(egui::vec2(1366.0, 768.0))
        .build_ui_state(
            move |ui, dlg: &mut OptionsDlg| {
                let _ = dlg.show(ui.ctx());
                slot.borrow_mut().extend(dlg.take_view_requests());
            },
            OptionsDlg::new(settings),
        );
    (h, requests)
}

/// Settings with "Download missing elevation data" off.
fn without_download() -> Settings {
    let mut s = Settings::default();
    s.gui.elevation_download = false;
    s
}

#[test]
fn elevation_entry_loads_the_catalogue_while_download_is_on() {
    // On by default: entering a model page loads its catalogue at once, as the C# does on
    // tab Enter (`OptionsDlg.cs:1429-1450`, D-028).
    let s = Settings::default();
    let a = &s.area;
    let (mut h, requests) = requests_harness(&s);
    h.run();
    for (tab, ..) in ELEVATION_PAGES {
        requests.borrow_mut().clear();
        assert!(h.state_mut().try_select_tab(tab));
        h.run();
        h.run();
        let model = tab.model().unwrap();
        let loads: Vec<_> = requests
            .borrow()
            .iter()
            .filter(|r| matches!(r, ViewRequest::Coverage { .. }))
            .cloned()
            .collect();
        assert_eq!(
            loads,
            vec![ViewRequest::Coverage {
                model,
                base_url: s.gui.elevation_base_url.clone(),
                area: GRect::new(a.min_lat, a.min_lon, a.max_lat, a.max_lon),
            }],
            "{tab:?}"
        );
    }
}

#[test]
fn elevation_entry_is_local() {
    // Download off, no tile store: entering every model page queues no job and loads no tile
    // layer, so nothing can be fetched. The map is fitted to the padded area on entry.
    let (mut h, requests) = requests_harness(&without_download());
    h.run();
    for (tab, ..) in ELEVATION_PAGES {
        assert!(h.state_mut().try_select_tab(tab));
        h.run();
        h.run();
        assert!(
            requests.borrow().is_empty(),
            "{tab:?}: entering queued {:?}",
            *requests.borrow()
        );
        assert!(
            !h.state().coverage_has_tile_layer(),
            "{tab:?}: a tile layer"
        );
        assert!(
            h.state().coverage_camera().0.is_some(),
            "{tab:?}: not fitted"
        );
        assert_eq!(h.state().coverage_tile_count(), 0, "{tab:?}");
    }
}

#[test]
fn coverage_starts_on_click_and_cancels_on_leave() {
    let s = without_download();
    let (mut h, requests) = requests_harness(&s);
    h.run();
    assert!(h.state_mut().try_select_tab(OptionsTab::Srtm3));
    h.run();
    assert!(requests.borrow().is_empty());
    h.get_by_label("Show coverage").click();
    h.run();
    let a = &s.area;
    assert_eq!(
        *requests.borrow(),
        vec![ViewRequest::Coverage {
            model: ElevationModel::Srtm3,
            base_url: s.gui.elevation_base_url.clone(),
            area: GRect::new(a.min_lat, a.min_lon, a.max_lat, a.max_lon),
        }]
    );
    assert!(h
        .state()
        .status_texts()
        .1
        .lines()
        .any(|l| l == "SRTM3: Creating elevation tile catalogue..."));
    // A second press while the catalogue loads starts no second job.
    h.get_by_label("Show coverage").click();
    h.run();
    assert_eq!(requests.borrow().len(), 1);
    // Leaving the page cancels the job and clears its text (`Say("")`).
    assert!(h.state_mut().try_select_tab(OptionsTab::Path));
    h.run();
    assert_eq!(requests.borrow().last(), Some(&ViewRequest::CancelCoverage));
    assert_eq!(requests.borrow().len(), 2);
    assert!(!h.state().status_texts().1.contains("SRTM3:"));
}

#[test]
fn late_coverage_for_other_model_is_dropped() {
    let (mut h, requests) = requests_harness(&without_download());
    h.run();
    assert!(h.state_mut().try_select_tab(OptionsTab::Srtm3));
    h.run();
    h.get_by_label("Show coverage").click();
    h.run();
    assert_eq!(requests.borrow().len(), 1);
    // GLOBE opens; SRTM3's answer arrives late and is dropped.
    assert!(h.state_mut().try_select_tab(OptionsTab::Globe));
    h.run();
    h.state_mut().set_coverage(
        ElevationModel::Srtm3,
        &["JO50AA".into()],
        &["JO60AA".into()],
    );
    h.state_mut()
        .coverage_failed(ElevationModel::Srtm3, "late failure");
    h.run();
    assert_eq!(
        h.state().coverage_tile_count(),
        0,
        "SRTM3 tiles drawn on GLOBE"
    );
    let status = h.state().status_texts().1;
    assert!(
        !status.contains("SRTM3:") && !status.contains("late failure"),
        "{status}"
    );
    // An answer for GLOBE that GLOBE never asked for is dropped too.
    h.state_mut()
        .set_coverage(ElevationModel::Globe, &["JO50AA".into()], &[]);
    h.run();
    assert_eq!(h.state().coverage_tile_count(), 0);
    // GLOBE's own answer is drawn.
    h.get_by_label("Show coverage").click();
    h.run();
    h.state_mut().set_coverage(
        ElevationModel::Globe,
        &["JO50AA".into()],
        &["JO60AA".into()],
    );
    h.run();
    assert_eq!(h.state().coverage_tile_count(), 2);
    assert!(h
        .state()
        .status_texts()
        .1
        .lines()
        .any(|l| l == "GLOBE: 1 tile(s) found, 1 more tile(s) available and missing."));
}

#[test]
fn copyright_button_opens_dialog() {
    let mut h = dialog_harness(OptionsTab::Aster1, &Settings::default());
    assert_eq!(h.state().copyright_model(), None);
    h.get_by_label("Licence/Copyright \nInformation").click();
    h.run();
    assert_eq!(h.state().copyright_model(), Some(ElevationModel::Aster1));
    h.get_by_label("ASTER1 Copyright Information");
}

/// The Designer groups of the Database page.
const DATABASE_GROUPS: [&str; 4] = [
    "gb_Options_Database_Info",
    "gb_Options_Database_Settings",
    "groupBox27",
    "groupBox47",
];

/// Synthetic database sizes for the Database page: `(file name, MB)` under `/data/TE1ST`, in
/// the order of the C# Info box and then the Rust-only rows; `n` MB for the `n`-th row.
fn database_sizes(dlg: &mut OptionsDlg) {
    use airscout::maintenance::DbId;
    dlg.sizes = DbId::options_rows()
        .into_iter()
        .chain(DbId::rust_only_rows())
        .enumerate()
        .map(|(i, db)| {
            (
                db,
                format!("/data/TE1ST/{}", db.file_name()),
                (i + 1) as f64,
            )
        })
        .collect();
}

#[test]
fn database_matches_designer() {
    let reference = gui_ref::load("OptionsDlg");
    for (size, ppp) in RENDER_SETTINGS {
        let trace = trace_options_with_ppp(OptionsTab::Database, size, ppp, database_sizes);
        for group in DATABASE_GROUPS {
            assert_subtree("OptionsDlg", group, None, &trace);
        }
        let names: Vec<&str> = reference
            .controls
            .iter()
            .filter(|c| {
                DATABASE_GROUPS.contains(&c.name.as_str())
                    || DATABASE_GROUPS.contains(&c.parent.as_str())
            })
            .map(|c| c.name.as_str())
            .collect();
        assert_designer_rects("OptionsDlg", &trace, &names);
        // The Rust-only group follows the Designer groups, below them.
        let further = trace
            .iter()
            .find(|e| e.name == "gb_Options_Database_Further" && e.kind == Kind::Container)
            .expect("Further Databases group drawn");
        assert_eq!(further.text, "Further Databases");
        for group in DATABASE_GROUPS {
            assert!(
                rect_of(&trace, group).bottom() <= further.rect.top(),
                "{group} not above the Further Databases group"
            );
        }
        let at = |name: &str| trace.iter().position(|e| e.name == name).unwrap();
        for group in DATABASE_GROUPS {
            assert!(
                at(group) < at("gb_Options_Database_Further"),
                "{group} drawn after it"
            );
        }
        for name in [
            "btn_Options_AircraftPositions_Database_Maintenance",
            "btn_Options_Signals_Database_Maintenance",
            "btn_Options_Propagation_ASTER3_Database_Maintenance",
            "btn_Options_Propagation_ASTER1_Database_Maintenance",
            "cb_Options_Elevation_Download",
            "tb_Options_Elevation_BaseURL",
        ] {
            let e = trace
                .iter()
                .find(|e| e.name == name)
                .unwrap_or_else(|| panic!("{name}"));
            assert_eq!(
                e.path.last().map(String::as_str),
                Some("gb_Options_Database_Further"),
                "{name}"
            );
        }
        // The download switch left the GLOBE page.
        let globe = trace_options_with_ppp(OptionsTab::Globe, size, ppp, |_| {});
        assert!(!globe
            .iter()
            .any(|e| e.name == "cb_Options_Elevation_Download"));
    }
}

#[test]
fn database_controls_fit_their_groups() {
    // The trace records only the Designer rects; the drawn widget bounds come from the
    // accesskit nodes. Every text control of the page stays on one line, inside its group,
    // and clear of its neighbours.
    use airscout::maintenance::{shorten_path, DbId};
    // Every file-name label of `database_sizes`, in the group that lists it.
    let file_names = |rows: &[DbId]| -> Vec<String> {
        rows.iter()
            .map(|db| shorten_path(&format!("/data/TE1ST/{}", db.file_name())))
            .collect()
    };
    let texts = |fixed: &[&str], files: Vec<String>| -> Vec<String> {
        fixed.iter().map(|t| t.to_string()).chain(files).collect()
    };
    let groups: [(&str, Vec<String>); 5] = [
        (
            "gb_Options_Database_Info",
            texts(
                &[
                    "This box is showing general info about the SQLite databases used by AirScout.",
                    "Station Data:",
                    "Aircraft Data:",
                    "GLOBE Propagation Data:",
                    "SRTM3 Propagation Data:",
                    "SRTM1 Propagation Data:",
                    "GLOBE Elevation Data;",
                    "SRTM3 Elevation Data:",
                    "SRTM1 Elevation Data:",
                    "ASTER3 Elevation Data:",
                    "ASTER1 Elevation Data:",
                    "Map Data:",
                    "Size:",
                    "MB",
                    "Database Maintenance",
                    "total:",
                    "120",
                ],
                file_names(&DbId::options_rows()),
            ),
        ),
        (
            "gb_Options_Database_Settings",
            texts(
                &[
                    "Never",
                    "On Program Startup",
                    "Periodically",
                    "Update interval [min]:",
                    "Enable Background Pre-Calculations for paths/horizons etc.",
                ],
                Vec::new(),
            ),
        ),
        ("groupBox27", texts(&["Select File"], Vec::new())),
        (
            "groupBox47",
            texts(
                &[
                    "Delete All Elevation Paths",
                    "Delete All Propagation Paths",
                    "Delete All Map Tiles",
                    "Delete Single Station",
                ],
                Vec::new(),
            ),
        ),
        (
            "gb_Options_Database_Further",
            texts(
                &[
                    "Aircraft Position Data:",
                    "Signal Data:",
                    "ASTER3 Propagation Data:",
                    "ASTER1 Propagation Data:",
                    "Size:",
                    "MB",
                    "Database Maintenance",
                    "Download missing elevation data",
                    "Base URL:",
                ],
                file_names(&DbId::rust_only_rows()),
            ),
        ),
    ];
    for (size, ppp) in RENDER_SETTINGS {
        let mut dlg = OptionsDlg::new(&Settings::default());
        database_sizes(&mut dlg);
        dlg.maint_enabled = true;
        dlg.tab = OptionsTab::Database;
        let mut h = Harness::builder()
            .with_size(size)
            .with_pixels_per_point(ppp)
            .build_ui_state(
                |ui, dlg: &mut OptionsDlg| {
                    trace::enable(ui.ctx());
                    let _ = dlg.show(ui.ctx());
                },
                dlg,
            );
        let trace = settled_trace(&mut h);
        let at = format!("at {size:?} ppp {ppp}");
        let style = h.ctx.global_style();
        for (group, texts) in &groups {
            let group = *group;
            // The tallest Designer text control of the group: the 27 pt "Select File".
            let designer = if group == "groupBox27" { 27f32 } else { 23f32 };
            let one_line =
                designer.max(style.spacing.interact_size.y) + style.spacing.item_spacing.y;
            let bounds = trace
                .iter()
                .find(|e| e.name == group && e.kind == Kind::Container)
                .unwrap_or_else(|| panic!("{group} not in trace"))
                .rect
                .expand(0.5);
            let mut rects: Vec<(String, egui::Rect)> = Vec::new();
            for text in texts {
                let nodes: Vec<egui::Rect> = h
                    .get_all_by_label(text)
                    .map(|n| n.rect())
                    .filter(|r| bounds.intersects(*r))
                    .collect();
                assert!(!nodes.is_empty(), "{text:?} not drawn in {group}, {at}");
                for r in nodes {
                    assert!(r.height() <= one_line, "{text:?} {r:?} wraps, {at}");
                    assert!(
                        bounds.contains_rect(r),
                        "{text:?} {r:?} outside {group} {bounds:?}, {at}"
                    );
                    rects.push((text.to_string(), r));
                }
            }
            for (i, (a, ra)) in rects.iter().enumerate() {
                for (b, rb) in &rects[i + 1..] {
                    let o = ra.intersect(*rb);
                    assert!(
                        o.width() <= 0.5 || o.height() <= 0.5,
                        "{a:?} {ra:?} overlaps {b:?} {rb:?} in {group}, {at}"
                    );
                }
            }
        }
    }
}

#[test]
fn database_total_sums_all_rows() {
    // Sizes 1..=15 MB over the eleven C# rows and the four Rust-only rows.
    let trace = trace_options(
        OptionsTab::Database,
        egui::vec2(1366.0, 768.0),
        database_sizes,
    );
    assert_eq!(rect_text(&trace, "lbl_Options_Database_TotalSize"), "120");
    assert_eq!(rect_text(&trace, "label139"), "total:");
}

#[test]
fn map_data_row_opens_maintenance() {
    use airscout::maintenance::DbId;
    use airscout::ui::options::MaintAction;
    let mut dlg = OptionsDlg::new(&Settings::default());
    database_sizes(&mut dlg);
    dlg.maint_enabled = true;
    dlg.tab = OptionsTab::Database;
    let requests = Rc::new(RefCell::new(Vec::new()));
    let slot = requests.clone();
    let mut h = Harness::builder()
        .with_size(egui::vec2(1366.0, 768.0))
        .build_ui_state(
            move |ui, dlg: &mut OptionsDlg| {
                let _ = dlg.show(ui.ctx());
                slot.borrow_mut().extend(dlg.take_maint_request());
            },
            dlg,
        );
    h.run();
    // The eleventh "Database Maintenance" button of the Info group is the Map Data row.
    let mut buttons: Vec<_> = h.get_all_by_label("Database Maintenance").collect();
    buttons.sort_by(|a, b| a.rect().top().total_cmp(&b.rect().top()));
    buttons[10].click();
    h.run();
    assert_eq!(
        *requests.borrow(),
        vec![MaintAction::Maintenance(DbId::MapTiles)]
    );
}

#[test]
fn update_period_keeps_stored_value() {
    // Above the C# maximum of 6000 (`Designer.cs:6415-6424`) and the old 100 000.
    let mut s = Settings::default();
    s.background.update_periodically = true;
    s.background.update_on_startup = false;
    s.background.update_periodically = true;
    s.background.update_period_min = 200_000;
    let mut dlg = OptionsDlg::new(&s);
    dlg.tab = OptionsTab::Database;
    let outcomes = Rc::new(RefCell::new(Vec::new()));
    let slot = outcomes.clone();
    let mut h = Harness::builder()
        .with_size(egui::vec2(1366.0, 768.0))
        .build_ui_state(
            move |ui, dlg: &mut OptionsDlg| {
                if let Some(o) = dlg.show(ui.ctx()) {
                    slot.borrow_mut().push(o);
                }
            },
            dlg,
        );
    h.run();
    h.get_by_label("OK").click();
    h.run();
    let outcomes = outcomes.borrow();
    let Some(airscout::ui::options::OptionsOutcome::Ok(d)) = outcomes.first() else {
        panic!("OK refused: {outcomes:?}");
    };
    assert_eq!(d.background.update_period_min, 200_000);
}

#[test]
fn update_period_enabled_only_for_periodically() {
    // `OptionsDlg.cs:345-348`: the period field is enabled only for "Periodically".
    let mut s = Settings::default();
    s.background.update_periodically = false;
    s.background.update_on_startup = true;
    let mut h = dialog_harness(OptionsTab::Database, &s);
    let field = || egui::accesskit::Role::SpinButton;
    assert!(h
        .get_by_role_and_label(field(), "Update interval [min]:")
        .accesskit_node()
        .is_disabled());
    h.get_by_label("Periodically").click();
    h.run();
    assert!(!h
        .get_by_role_and_label(field(), "Update interval [min]:")
        .accesskit_node()
        .is_disabled());
    assert!(h.state().draft.background.update_periodically);
    assert!(!h.state().draft.background.update_on_startup);
}

#[test]
fn waiting_workers_shown_in_status_strip() {
    let mut dlg = OptionsDlg::new(&Settings::default());
    dlg.tab = OptionsTab::Database;
    dlg.maint_waiting = Some(2);
    assert!(dlg
        .status_texts()
        .1
        .lines()
        .any(|l| l == "waiting for 2 background workers to stop"));
    let trace = trace_options(OptionsTab::Database, egui::vec2(1366.0, 768.0), |d| {
        d.maint_waiting = Some(1)
    });
    assert_eq!(
        rect_text(&trace, "tsl_Options_Status"),
        "waiting for 1 background worker to stop"
    );
}

#[test]
fn import_group_matches_designer() {
    for (size, ppp) in RENDER_SETTINGS {
        let trace = trace_options_with_ppp(OptionsTab::Database, size, ppp, database_sizes);
        assert_subtree("OptionsDlg", "groupBox27", None, &trace);
        assert_designer_rects(
            "OptionsDlg",
            &trace,
            &["groupBox27", "label108", "btn_Options_Import_Callsigns"],
        );
        assert_eq!(rect_text(&trace, "groupBox27"), "Import");
        assert_eq!(
            rect_text(&trace, "btn_Options_Import_Callsigns"),
            "Select File"
        );
        assert_eq!(
            rect_text(&trace, "label108"),
            "Import Callsign Database from previous versions:"
        );
    }
}

#[test]
fn import_label_fits_its_group() {
    // The Designer label wraps onto two lines (129x28); the egui text stays inside its rect
    // height, inside the group and clear of the button.
    for (size, ppp) in RENDER_SETTINGS {
        let mut dlg = OptionsDlg::new(&Settings::default());
        dlg.maint_enabled = true;
        dlg.tab = OptionsTab::Database;
        let mut h = Harness::builder()
            .with_size(size)
            .with_pixels_per_point(ppp)
            .build_ui_state(
                |ui, dlg: &mut OptionsDlg| {
                    trace::enable(ui.ctx());
                    let _ = dlg.show(ui.ctx());
                },
                dlg,
            );
        let trace = settled_trace(&mut h);
        let at = format!("at {size:?} ppp {ppp}");
        let group = rect_of(&trace, "groupBox27").expand(0.5);
        let designer = rect_of(&trace, "label108");
        let label = h
            .get_by_label("Import Callsign Database from previous versions:")
            .rect();
        let button = h.get_by_label("Select File").rect();
        assert!(
            group.contains_rect(label),
            "{label:?} outside {group:?}, {at}"
        );
        assert!(
            group.contains_rect(button),
            "{button:?} outside {group:?}, {at}"
        );
        assert!(
            label.height() <= designer.height() + 0.5,
            "{label:?} taller than {designer:?}, {at}"
        );
        assert!(
            label.right() <= button.left(),
            "{label:?} runs into {button:?}, {at}"
        );
    }
}

// --- Callsign import through the app (fake services) ---

type ImportCalls = Rc<RefCell<Vec<(u64, std::path::PathBuf)>>>;

/// Services that record the import requests and the maintenance jobs, and answer nothing.
struct ImportFake(ImportCalls, Rc<RefCell<Vec<u64>>>);

impl airscout::app::Services for ImportFake {
    fn request_path(&mut self, _req: airscout::services::PathRequest) {}
    fn start_feed(
        &mut self,
        _id: u64,
        _s: &Settings,
        _c: std::sync::Arc<as_aircraft::PlaneInfoCache>,
    ) -> Result<(), String> {
        Ok(())
    }
    fn stop_feed(&mut self) {}
    fn import_callsigns(&mut self, id: u64, path: std::path::PathBuf) {
        self.0.borrow_mut().push((id, path));
    }
    fn run_maintenance(&mut self, id: u64, _job: airscout::maintenance::MaintenanceJob) {
        self.1.borrow_mut().push(id);
    }
}

/// The app with the Options dialog open on the Database tab; `data` is the data directory,
/// whose `Tmp` folder holds `calls.txt` and a file the picker does not list.
fn import_harness(
    data: &std::path::Path,
) -> (Harness<'static, airscout::app::AppState>, ImportCalls) {
    use airscout::app::AppState;
    let tmp = data.join("Tmp");
    std::fs::create_dir_all(&tmp).unwrap();
    std::fs::write(
        tmp.join("calls.txt"),
        "TE1ST;50.02;10.04;JO50AA;;;01/02/2020 10:00:00\n",
    )
    .unwrap();
    std::fs::write(tmp.join("TE2ST.feed"), "").unwrap();
    let calls = ImportCalls::default();
    let jobs = Rc::new(RefCell::new(Vec::new()));
    let mut st = AppState::new(
        Settings::default(),
        None,
        Box::new(ImportFake(calls.clone(), jobs.clone())),
        std::sync::Arc::new(as_aircraft::PlaneInfoCache::new()),
    );
    st.data_dir = Some(data.to_path_buf());
    let mut h = Harness::builder()
        .with_size(egui::vec2(1366.0, 768.0))
        .build_ui_state(
            |ui, st: &mut AppState| {
                airscout::ui::control::show(ui, st);
                airscout::ui::dialogs::show(ui.ctx(), st);
            },
            st,
        );
    h.get_by_label("Options").click();
    h.run();
    // Opening Options starts the `Sizes` job; the maintenance buttons wait for it.
    let sizes = *jobs.borrow().last().expect("Sizes job");
    h.state_mut()
        .on_event(airscout::services::ServiceEvent::Job {
            id: sizes,
            event: airscout::jobs::JobEvent::Done("ok".into()),
        });
    assert!(h
        .state_mut()
        .options_dlg
        .as_mut()
        .unwrap()
        .try_select_tab(OptionsTab::Database));
    h.run();
    (h, calls)
}

fn select_import_file(h: &mut Harness<'static, airscout::app::AppState>) {
    h.get_by_label("Select File").click();
    h.run();
    h.get_by_label("Import Callsign Database as TXT-File");
    assert!(
        h.query_by_label("TE2ST.feed").is_none(),
        "non-TXT file listed"
    );
    h.get_by_label("calls.txt").click();
    h.run();
    h.get_by_label("Use").click();
    h.run();
}

fn import_button_disabled(h: &Harness<'static, airscout::app::AppState>) -> bool {
    h.get_by_label("Select File").accesskit_node().is_disabled()
}

fn options_status(h: &mut Harness<'static, airscout::app::AppState>) -> (String, String) {
    h.state_mut().options_dlg.as_ref().unwrap().status_texts()
}

#[test]
fn import_requests_service() {
    let data = tempfile::tempdir().unwrap();
    let (mut h, calls) = import_harness(data.path());
    assert!(!import_button_disabled(&h));
    assert!(calls.borrow().is_empty(), "import before Use");
    select_import_file(&mut h);
    h.run();
    let got = calls.borrow().clone();
    assert_eq!(got.len(), 1, "{got:?}");
    assert_eq!(got[0].1, data.path().join("Tmp").join("calls.txt"));
    // Pending: the button is disabled and nothing else is requested.
    assert!(import_button_disabled(&h));
    h.run();
    assert_eq!(calls.borrow().len(), 1);
    // Use writes nothing to the draft: the import is an action, not a setting.
    let dlg = h.state_mut().options_dlg.as_ref().unwrap();
    assert_eq!(dlg.draft, Settings::default());
}

#[test]
fn import_reports_counts() {
    use airscout::services::ServiceEvent;
    let data = tempfile::tempdir().unwrap();
    let (mut h, calls) = import_harness(data.path());
    select_import_file(&mut h);
    let id = calls.borrow()[0].0;
    let idle = options_status(&mut h);
    // An answer to another import changes nothing.
    h.state_mut().on_event(ServiceEvent::CallsignImport {
        id: id + 1,
        result: Ok((5, 0)),
    });
    h.run();
    assert_eq!(options_status(&mut h), idle);
    assert!(import_button_disabled(&h));
    h.state_mut().on_event(ServiceEvent::CallsignImport {
        id,
        result: Ok((2, 1)),
    });
    h.run();
    let (visible, hover) = options_status(&mut h);
    let text = "The callsign database was imported succuessfully.\n2 entries were inserted/updated. 1 lines were skipped.";
    assert_eq!(hover, text);
    assert_eq!(visible, text.replace('\n', " "));
    assert!(!import_button_disabled(&h));
    // The same answer again is no longer pending: dropped.
    h.state_mut().on_event(ServiceEvent::CallsignImport {
        id,
        result: Err("Cannot read the callsign file.".into()),
    });
    h.run();
    assert_eq!(options_status(&mut h).1, text);
    // A failed import shows its sanitized error.
    select_import_file(&mut h);
    let id = calls.borrow()[1].0;
    h.state_mut().on_event(ServiceEvent::CallsignImport {
        id,
        result: Err("Cannot read the callsign file.".into()),
    });
    h.run();
    assert_eq!(options_status(&mut h).1, "Cannot read the callsign file.");
}

#[test]
fn import_answer_after_closing_options_reaches_the_main_status() {
    // OK or Cancel while an import runs: the C# `MessageBox` text still reaches the user.
    use airscout::services::ServiceEvent;
    let data = tempfile::tempdir().unwrap();
    for (button, result, want) in [
        (
            "Cancel",
            Ok((2, 0)),
            // On one line: the main status strip has one.
            "The callsign database was imported succuessfully. 2 entries were inserted/updated.",
        ),
        (
            "OK",
            Err("Cannot read the callsign file.".to_string()),
            "Cannot read the callsign file.",
        ),
    ] {
        let (mut h, calls) = import_harness(data.path());
        select_import_file(&mut h);
        let id = calls.borrow()[0].0;
        h.get_by_label(button).click();
        h.run();
        assert!(h.state().options_dlg.is_none(), "{button} closes Options");
        h.state_mut()
            .on_event(ServiceEvent::CallsignImport { id, result });
        h.run();
        assert_eq!(h.state().status, want, "{button}");
    }
}

// --- Path page (`tab_Options_Path`) ---

/// The Rust-only near-field suppression row after the Designer group (D-034).
const PATH_EXTRAS: [&str; 3] = [
    "lbl_Options_Path_NearFieldSuppression",
    "tb_Options_Path_NearFieldSuppression",
    "lbl_Options_Path_NearFieldSuppression_m",
];

#[test]
fn path_matches_designer() {
    let reference = gui_ref::load("OptionsDlg");
    let allow = load_allow("OptionsDlg");
    for (size, ppp) in RENDER_SETTINGS {
        let trace = trace_options_with_ppp(OptionsTab::Path, size, ppp, |_| {});
        assert_subtree("OptionsDlg", "groupBox1", None, &trace);
        let names: Vec<&str> = reference
            .controls
            .iter()
            .filter(|c| c.name == "groupBox1" || c.parent == "groupBox1")
            .map(|c| c.name.as_str())
            .collect();
        assert_eq!(names.len(), 11, "{names:?}");
        assert_designer_rects("OptionsDlg", &trace, &names);
        assert_eq!(rect_text(&trace, "groupBox1"), "Path Options");
        assert_eq!(rect_text(&trace, "btn_Options_Path_Export"), "Export");
        assert_eq!(rect_text(&trace, "label57"), "m");
        // The Rust-only row follows the Designer group, below it, in the page.
        let group = rect_of(&trace, "groupBox1");
        let at = |name: &str| trace.iter().position(|e| e.name == name).unwrap();
        for name in PATH_EXTRAS {
            let e = trace
                .iter()
                .find(|e| e.name == name)
                .unwrap_or_else(|| panic!("{name} not drawn"));
            assert_eq!(
                e.path.last().map(String::as_str),
                Some("tab_Options_Path"),
                "{name}"
            );
            assert!(e.rect.top() >= group.bottom(), "{name} not below groupBox1");
            assert!(
                at("btn_Options_Path_Export") < at(name),
                "{name} drawn first"
            );
            assert!(
                allow
                    .iter()
                    .any(|a| a.name == name && a.what == "extra" && a.deviation == "D-034"),
                "{name} has no D-034 extra entry"
            );
        }
        assert_eq!(
            rect_text(&trace, "lbl_Options_Path_NearFieldSuppression"),
            "Near field suppression:"
        );
    }
}

/// The step width text on the Path page after entering it from General with `enabled`.
fn step_width_shown(enabled: as_settings::ElevationEnabled) -> String {
    let s = Settings {
        elevation_enabled: enabled,
        ..Settings::default()
    };
    let mut h = dialog_harness(OptionsTab::General, &s);
    assert!(h.state_mut().try_select_tab(OptionsTab::Path));
    h.run();
    h.get_by_role_and_label(
        egui::accesskit::Role::TextInput,
        "Path calculation stepwidth according to Elevation Model:",
    )
    .value()
    .unwrap_or_default()
}

#[test]
fn step_width_follows_model() {
    use as_settings::ElevationEnabled;
    assert_eq!(
        step_width_shown(ElevationEnabled::only(ElevationModel::Srtm1)),
        "15"
    );
    assert_eq!(
        step_width_shown(ElevationEnabled::only(ElevationModel::Globe)),
        "500"
    );
    let none = ElevationEnabled {
        globe: false,
        srtm3: false,
        srtm1: false,
        aster3: false,
        aster1: false,
    };
    assert_eq!(step_width_shown(none), "1000");
}

#[test]
fn band_cell_keeps_stored_value() {
    // Above the old 10 cap of the K-Factor cell: the C# grid has no range.
    let mut s = Settings::default();
    let band = *s.band_settings.keys().next().expect("a band");
    s.band_settings.get_mut(&band).unwrap().k_factor = 12.0;
    s.band_settings.get_mut(&band).unwrap().max_elevation = 120.0;
    s.path_max_length_km = 50_000.0;
    let mut dlg = OptionsDlg::new(&s);
    dlg.tab = OptionsTab::Path;
    let outcomes = Rc::new(RefCell::new(Vec::new()));
    let slot = outcomes.clone();
    let mut h = Harness::builder()
        .with_size(egui::vec2(1366.0, 768.0))
        .build_ui_state(
            move |ui, dlg: &mut OptionsDlg| {
                if let Some(o) = dlg.show(ui.ctx()) {
                    slot.borrow_mut().push(o);
                }
            },
            dlg,
        );
    h.run();
    h.get_by_label("OK").click();
    h.run();
    let outcomes = outcomes.borrow();
    let Some(airscout::ui::options::OptionsOutcome::Ok(d)) = outcomes.first() else {
        panic!("OK refused: {outcomes:?}");
    };
    assert_eq!(d.band_settings[&band].k_factor, 12.0);
    assert_eq!(d.band_settings[&band].max_elevation, 120.0);
    assert_eq!(d.path_max_length_km, 50_000.0);
}

#[test]
fn path_controls_fit_their_group() {
    // The trace records only the Designer rects; the drawn widget bounds come from the
    // accesskit nodes. The long texts stay on one line, inside the group, clear of the
    // control to their right.
    for (size, ppp) in RENDER_SETTINGS {
        let mut dlg = OptionsDlg::new(&Settings::default());
        dlg.tab = OptionsTab::Path;
        let mut h = Harness::builder()
            .with_size(size)
            .with_pixels_per_point(ppp)
            .build_ui_state(
                |ui, dlg: &mut OptionsDlg| {
                    trace::enable(ui.ctx());
                    let _ = dlg.show(ui.ctx());
                },
                dlg,
            );
        let trace = settled_trace(&mut h);
        let at = format!("at {size:?} ppp {ppp}");
        let style = h.ctx.global_style();
        let one_line = 17f32.max(style.spacing.interact_size.y) + style.spacing.item_spacing.y;
        let group = rect_of(&trace, "groupBox1").expand(0.5);
        let step = rect_of(&trace, "tb_Options_Path_StepWidth");
        let max_len = rect_of(&trace, "tb_Options_Path_MaxLength");
        let export = h.get_by_label("Export").rect();
        use egui::accesskit::Role;
        let rows = [
            (
                Role::Label,
                "Path calculation stepwidth according to Elevation Model:",
                step.left(),
            ),
            (
                Role::Label,
                "Do not calculate path automatically when length is more than:",
                max_len.left(),
            ),
            (
                Role::CheckBox,
                "Use best case elevation from grid square for both stations if precise location is unknown",
                group.right(),
            ),
            (
                Role::Label,
                "Export elevation path to CSV (do not change settings before as they may not have  effect):",
                export.left(),
            ),
        ];
        for (role, text, right) in rows {
            let r = h.get_by_role_and_label(role, text).rect();
            assert!(r.height() <= one_line, "{text:?} {r:?} wraps, {at}");
            assert!(
                group.contains_rect(r),
                "{text:?} {r:?} outside {group:?}, {at}"
            );
            assert!(
                r.right() <= right + 0.5,
                "{text:?} {r:?} runs past {right}, {at}"
            );
        }
        for unit in ["m", "km"] {
            let r = h
                .get_all_by_role_and_label(Role::Label, unit)
                .next()
                .unwrap_or_else(|| panic!("{unit} not drawn"))
                .rect();
            assert!(
                group.contains_rect(r),
                "{unit} {r:?} outside {group:?}, {at}"
            );
        }
    }
}

// --- Path CSV export through the app (fake services) ---

type MaintJobs = Rc<RefCell<Vec<(u64, airscout::maintenance::MaintenanceJob)>>>;

/// Services that record the maintenance jobs and answer nothing.
struct ExportFake(MaintJobs);

impl airscout::app::Services for ExportFake {
    fn request_path(&mut self, _req: airscout::services::PathRequest) {}
    fn start_feed(
        &mut self,
        _id: u64,
        _s: &Settings,
        _c: std::sync::Arc<as_aircraft::PlaneInfoCache>,
    ) -> Result<(), String> {
        Ok(())
    }
    fn stop_feed(&mut self) {}
    fn run_maintenance(&mut self, id: u64, job: airscout::maintenance::MaintenanceJob) {
        self.0.borrow_mut().push((id, job));
    }
}

/// The app with committed TE1ST to TE2ST and the Options dialog open on the Path tab.
fn export_harness(
    data: &std::path::Path,
) -> (Harness<'static, airscout::app::AppState>, MaintJobs) {
    use airscout::app::AppState;
    std::fs::create_dir_all(data.join("Tmp")).unwrap();
    let s = Settings {
        my_call: "TE1ST".into(),
        my_lat: 50.02,
        my_lon: 10.04,
        dx_call: "TE2ST".into(),
        dx_lat: 50.5,
        dx_lon: 11.0,
        ..Settings::default()
    };
    let jobs = MaintJobs::default();
    let mut st = AppState::new(
        s,
        None,
        Box::new(ExportFake(jobs.clone())),
        std::sync::Arc::new(as_aircraft::PlaneInfoCache::new()),
    );
    st.data_dir = Some(data.to_path_buf());
    let mut h = Harness::builder()
        .with_size(egui::vec2(1366.0, 768.0))
        .build_ui_state(
            |ui, st: &mut AppState| {
                airscout::ui::control::show(ui, st);
                airscout::ui::dialogs::show(ui.ctx(), st);
            },
            st,
        );
    h.get_by_label("Options").click();
    h.run();
    assert!(h
        .state_mut()
        .options_dlg
        .as_mut()
        .unwrap()
        .try_select_tab(OptionsTab::Path));
    h.run();
    (h, jobs)
}

/// The picker's `text` button; the main window behind the modal has a "Save" button of its
/// own, drawn first.
fn picker_button<'h>(
    h: &'h Harness<'static, airscout::app::AppState>,
    text: &'h str,
) -> egui_kittest::Node<'h> {
    h.get_all_by_role_and_label(egui::accesskit::Role::Button, text)
        .last()
        .unwrap_or_else(|| panic!("no {text} button"))
}

/// The export jobs started so far.
fn export_jobs(jobs: &MaintJobs) -> Vec<(u64, airscout::exports::ElevationPathExport)> {
    jobs.borrow()
        .iter()
        .filter_map(|(id, job)| match job {
            airscout::maintenance::MaintenanceJob::ExportElevationPath(e) => {
                Some((*id, (**e).clone()))
            }
            _ => None,
        })
        .collect()
}

#[test]
fn export_reads_committed_settings() {
    let data = tempfile::tempdir().unwrap();
    let (mut h, jobs) = export_harness(data.path());
    // An unsaved draft edit does not reach the export (`label147`).
    h.state_mut().options_dlg.as_mut().unwrap().draft.dx_call = "TE9ST".into();
    h.get_by_label("Export").click();
    h.run();
    h.get_by_label("Export Path to CSV");
    let field = h.get_by_role_and_label(egui::accesskit::Role::TextInput, "CSV file");
    assert_eq!(
        field.value().as_deref(),
        Some("Path Information TE1ST to TE2ST.csv")
    );
    assert!(export_jobs(&jobs).is_empty(), "export before Save");
    picker_button(&h, "Save").click();
    h.run();
    let got = export_jobs(&jobs);
    assert_eq!(got.len(), 1, "{got:?}");
    let job = &got[0].1;
    assert_eq!(
        job.out,
        data.path()
            .join("Tmp")
            .join("Path Information TE1ST to TE2ST.csv")
    );
    assert_eq!(
        (job.my_call.as_str(), job.dx_call.as_str()),
        ("TE1ST", "TE2ST")
    );
    // Pending: the button is disabled until the answer, which reaches the status strip.
    assert!(h.get_by_label("Export").accesskit_node().is_disabled());
    h.state_mut()
        .on_event(airscout::services::ServiceEvent::Job {
            id: got[0].0,
            event: airscout::jobs::JobEvent::Done("written".into()),
        });
    h.run();
    assert!(!h.get_by_label("Export").accesskit_node().is_disabled());
    let dlg = h.state_mut().options_dlg.as_ref().unwrap();
    assert_eq!(dlg.status_texts().1, "written");
    // The draft and the committed settings are untouched by the export.
    assert_eq!(dlg.draft.dx_call, "TE9ST");
    assert_eq!(h.state().settings.dx_call, "TE2ST");
}

#[test]
fn export_save_name_gets_csv_and_asks_before_replacing() {
    let data = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(data.path().join("Tmp")).unwrap();
    std::fs::write(data.path().join("Tmp").join("old.csv"), "x").unwrap();
    let (mut h, jobs) = export_harness(data.path());
    h.get_by_label("Export").click();
    h.run();
    // The existing CSV file is listed; picking it asks before it is replaced.
    h.get_by_label("old.csv").click();
    h.run();
    assert_eq!(
        h.get_all_by_role_and_label(egui::accesskit::Role::Button, "Save")
            .count(),
        1,
        "Save offered for an existing file"
    );
    h.get_by_label("The file already exists. Replace it?");
    picker_button(&h, "Replace").click();
    h.run();
    let got = export_jobs(&jobs);
    assert_eq!(got.len(), 1, "{got:?}");
    assert_eq!(got[0].1.out, data.path().join("Tmp").join("old.csv"));
    // A name without extension gets `.csv` (`Dlg.DefaultExt`).
    h.state_mut()
        .on_event(airscout::services::ServiceEvent::Job {
            id: got[0].0,
            event: airscout::jobs::JobEvent::Failed("refused".into()),
        });
    h.run();
    h.get_by_label("Export").click();
    h.run();
    let field = h.get_by_role_and_label(egui::accesskit::Role::TextInput, "CSV file");
    field.click();
    h.run();
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.run();
    h.get_by_role_and_label(egui::accesskit::Role::TextInput, "CSV file")
        .type_text("TE1ST path");
    h.run();
    picker_button(&h, "Save").click();
    h.run();
    let got = export_jobs(&jobs);
    assert_eq!(got.len(), 2, "{got:?}");
    assert_eq!(got[1].1.out, data.path().join("Tmp").join("TE1ST path.csv"));
}

#[test]
fn export_pending_survives_close_and_reopen() {
    let data = tempfile::tempdir().unwrap();
    let (mut h, jobs) = export_harness(data.path());
    h.get_by_label("Export").click();
    h.run();
    picker_button(&h, "Save").click();
    h.run();
    let got = export_jobs(&jobs);
    assert_eq!(got.len(), 1, "{got:?}");
    // The export is not cancelled when Options closes (it writes the file the user chose).
    picker_button(&h, "Cancel").click();
    h.run();
    assert!(h.state().options_dlg.is_none(), "Options still open");
    h.get_by_label("Options").click();
    h.run();
    assert!(h
        .state_mut()
        .options_dlg
        .as_mut()
        .unwrap()
        .try_select_tab(OptionsTab::Path));
    h.run();
    // Reopened while the first export runs: Export stays disabled, and a click starts nothing.
    assert!(h.get_by_label("Export").accesskit_node().is_disabled());
    h.get_by_label("Export").click();
    h.run();
    assert!(
        h.query_by_label("Export Path to CSV").is_none(),
        "picker opened while an export runs"
    );
    assert_eq!(export_jobs(&jobs).len(), 1, "second export started");
    // The first job's answer still reaches the reopened dialog.
    h.state_mut()
        .on_event(airscout::services::ServiceEvent::Job {
            id: got[0].0,
            event: airscout::jobs::JobEvent::Done("written".into()),
        });
    h.run();
    assert!(!h.get_by_label("Export").accesskit_node().is_disabled());
    let dlg = h.state().options_dlg.as_ref().unwrap();
    assert_eq!(dlg.status_texts().1, "written");
    assert_eq!(h.state().status, "written");
}

#[test]
fn band_grid_drag_speeds_follow_the_column() {
    // K-Factor and F1-Clearance drag in hundredths, the other columns in whole units.
    let s = Settings::default();
    let band = *s.band_settings.keys().next().expect("a band");
    let before = s.band_settings[&band];
    let mut dlg = OptionsDlg::new(&s);
    dlg.tab = OptionsTab::Path;
    let mut h = Harness::builder()
        .with_size(egui::vec2(1366.0, 768.0))
        .build_ui_state(
            |ui, dlg: &mut OptionsDlg| {
                let _ = dlg.show(ui.ctx());
            },
            dlg,
        );
    h.run();
    let drag = |h: &mut Harness<'_, OptionsDlg>, column: &str| {
        let at = h
            .get_by_label(&format!("{} {column}", band.name()))
            .rect()
            .center();
        let to = at + egui::vec2(50.0, 0.0);
        h.drag_at(at);
        h.run();
        h.hover_at(to);
        h.run();
        h.drop_at(to);
        h.run();
    };
    drag(&mut h, "K-Factor");
    drag(&mut h, "Ground Clearance [m]");
    let after = &h.state().draft.band_settings[&band];
    let k = after.k_factor - before.k_factor;
    assert!(k > 0.0 && k <= 0.6, "K-Factor moved by {k}");
    assert!(
        (after.k_factor * 100.0 - (after.k_factor * 100.0).round()).abs() < 1e-6,
        "K-Factor {} not in hundredths",
        after.k_factor
    );
    let g = after.ground_clearance - before.ground_clearance;
    assert!(g >= 20.0, "Ground Clearance moved by {g}");
}

// --- Alarm, Network and Spectrum pages ---

/// The Rust-only Network block below `label86` (D-035, Decision 12).
const NETWORK_EXTRAS: [&str; 5] = [
    "lbl_Options_Network_UdpSecurity",
    "lbl_Options_Network_HttpSecurity",
    "lbl_Options_Network_UrlCredentials",
    "lbl_Options_Network_Localhost",
    "lbl_Options_Network_HttpState",
];

/// The Designer roots of each page and the page name.
const ALARM_NETWORK_SPECTRUM: [(OptionsTab, &str, &[&str]); 3] = [
    (
        OptionsTab::Alarm,
        "tab_Options_Alarm",
        &["groupBox21", "groupBox20", "groupBox19"],
    ),
    (
        OptionsTab::Network,
        "tab_Options_Network",
        &["groupBox31", "groupBox24", "groupBox32", "label86"],
    ),
    (OptionsTab::SpecLab, "tab_Options_SpecLab", &["groupBox3"]),
];

#[test]
fn alarm_network_spectrum_match_designer() {
    let reference = gui_ref::load("OptionsDlg");
    let allow = load_allow("OptionsDlg");
    for (size, ppp) in RENDER_SETTINGS {
        for (tab, page, roots) in ALARM_NETWORK_SPECTRUM {
            let trace = trace_options_with_ppp(tab, size, ppp, |_| {});
            for root in roots {
                assert_subtree("OptionsDlg", root, None, &trace);
            }
            let names: Vec<&str> = reference
                .controls
                .iter()
                .filter(|c| roots.contains(&c.name.as_str()) || roots.contains(&c.parent.as_str()))
                .map(|c| c.name.as_str())
                .collect();
            assert_designer_rects("OptionsDlg", &trace, &names);
            assert!(
                trace
                    .iter()
                    .filter(|e| e.path.iter().any(|p| p == page))
                    .all(|e| names.contains(&e.name.as_str())
                        || NETWORK_EXTRAS.contains(&e.name.as_str())),
                "{page}: a control outside the Designer and D-035"
            );
        }
        // The Rust-only Network block follows `label86`, below it, in the page.
        let trace = trace_options_with_ppp(OptionsTab::Network, size, ppp, |_| {});
        let caution = rect_of(&trace, "label86");
        let at = |name: &str| trace.iter().position(|e| e.name == name).unwrap();
        for name in NETWORK_EXTRAS {
            let e = trace
                .iter()
                .find(|e| e.name == name)
                .unwrap_or_else(|| panic!("{name} not drawn"));
            assert_eq!(
                e.path.last().map(String::as_str),
                Some("tab_Options_Network"),
                "{name}"
            );
            assert!(e.rect.top() >= caution.bottom(), "{name} not below label86");
            assert!(at("label86") < at(name), "{name} drawn first");
            assert!(
                allow
                    .iter()
                    .any(|a| a.name == name && a.what == "extra" && a.deviation == "D-035"),
                "{name} has no D-035 extra entry"
            );
        }
        assert_eq!(rect_text(&trace, "groupBox31"), "Activate Server");
        assert_eq!(rect_text(&trace, "label4"), "AirScout UDP Server Name:");
    }
}

#[test]
fn stored_values_survive_ok() {
    // Above the C# 1000 km and the old 10 000 km; F1/F2 above the C# 10 000 Hz with F1 <= F2;
    // an update interval below the old minimum of 1 s.
    let mut s = Settings::default();
    s.gui.alarm_distance_km = 20_000.0;
    s.speclab.f1 = 20_000;
    s.speclab.f2 = 25_000;
    s.speclab.update_s = 0;
    let mut dlg = OptionsDlg::new(&s);
    dlg.tab = OptionsTab::Alarm;
    let outcomes = Rc::new(RefCell::new(Vec::new()));
    let slot = outcomes.clone();
    let mut h = Harness::builder()
        .with_size(egui::vec2(1366.0, 768.0))
        .build_ui_state(
            move |ui, dlg: &mut OptionsDlg| {
                if let Some(o) = dlg.show(ui.ctx()) {
                    slot.borrow_mut().push(o);
                }
            },
            dlg,
        );
    h.run();
    for tab in [OptionsTab::Network, OptionsTab::SpecLab] {
        assert!(h.state_mut().try_select_tab(tab), "{tab:?}");
        h.run();
    }
    h.get_by_label("OK").click();
    h.run();
    let outcomes = outcomes.borrow();
    let Some(airscout::ui::options::OptionsOutcome::Ok(d)) = outcomes.first() else {
        panic!("OK refused: {outcomes:?}");
    };
    assert_eq!(d.gui.alarm_distance_km, 20_000.0);
    assert_eq!(d.speclab.f1, 20_000);
    assert_eq!(d.speclab.f2, 25_000);
    assert_eq!(d.speclab.update_s, 0);
}

/// Press Tab `n` times, a frame after each, and count the presses that left a number field
/// focused.
fn tab_through(h: &mut Harness<'static, OptionsDlg>, n: usize) -> usize {
    let mut on_number = 0;
    for _ in 0..n {
        h.key_press(egui::Key::Tab);
        h.run();
        on_number += h
            .query_all_by_role(egui::accesskit::Role::SpinButton)
            .any(|s| s.accesskit_node().is_focused()) as usize;
    }
    on_number
}

#[test]
fn tabbing_through_the_alarm_page_keeps_stored_values() {
    // In egui a number field that gets focus becomes a text edit and parses its text again
    // when it loses focus; passing over the field must not store the clamped or rounded text.
    for stored in [20_000.0, 5000.0, 123.4] {
        let mut s = Settings::default();
        s.gui.alarm_distance_km = stored;
        let mut dlg = OptionsDlg::new(&s);
        dlg.tab = OptionsTab::Alarm;
        let outcomes = Rc::new(RefCell::new(Vec::new()));
        let slot = outcomes.clone();
        let mut h = Harness::builder()
            .with_size(egui::vec2(1366.0, 768.0))
            .build_ui_state(
                move |ui, dlg: &mut OptionsDlg| {
                    if let Some(o) = dlg.show(ui.ctx()) {
                        slot.borrow_mut().push(o);
                    }
                },
                dlg,
            );
        h.run();
        assert!(
            tab_through(&mut h, 40) > 0,
            "Tab never reached the distance field"
        );
        h.get_by_label("OK").click();
        h.run();
        let outcomes = outcomes.borrow();
        let Some(airscout::ui::options::OptionsOutcome::Ok(d)) = outcomes.first() else {
            panic!("OK refused: {outcomes:?}");
        };
        assert_eq!(d.gui.alarm_distance_km, stored);
    }
}

#[test]
fn tabbing_through_every_page_keeps_stored_values() {
    // Stored values outside the Designer ranges, or with more decimals than a field shows.
    let mut s = Settings::default();
    s.gui.alarm_distance_km = 20_000.5;
    s.speclab.f1 = 20_000;
    s.speclab.f2 = 25_000;
    s.track.offset_s = 5000;
    s.track.update_ms = 50;
    s.cat.activate = true;
    s.cat.update_ms = 50_000;
    s.cat.timeout_ms = 20;
    s.watchlist_max_count = 200_000;
    s.background.update_periodically = true;
    s.background.update_period_min = 200_000;
    s.path_max_length_km = 123.4;
    s.path_near_field_suppression_m = 200_000.0;
    s.gui.planes_filter_max_circumcircle_km = 3000.5;
    s.gui.planes_filter_min_alt_m = 15_000;
    s.planes_max_delta_m = 20_000.5;
    s.planes_interval_s = 5;
    s.gui.map_opacity = 1.5;
    s.gui.overlay_opacity = 0.123;
    s.gui.gauge_width = 5000;
    s.gui.overlay_min_lat = 95.123_456;
    s.area.max_lat = 95.5;
    s.my_lat = 50.123_456_789_012;
    s.my_height_m = 20_000.5;
    let mut changed = Vec::new();
    for tab in all_tabs() {
        let mut h = dialog_harness(tab, &s);
        let before = serde_json::to_value(&h.state().draft).unwrap();
        // The Path band grid and the CAT rig list have many stops before the fields below them.
        let long = matches!(tab, OptionsTab::Path | OptionsTab::Cat);
        tab_through(&mut h, if long { 200 } else { 80 });
        let after = serde_json::to_value(&h.state().draft).unwrap();
        changed.extend(
            flat_diff(&before, &after, "")
                .into_iter()
                .map(|d| format!("{tab:?} {d}")),
        );
    }
    assert!(
        changed.is_empty(),
        "Tab alone changed:\n{}",
        changed.join("\n")
    );
}

/// The JSON paths at which `a` and `b` differ, with both values.
fn flat_diff(a: &serde_json::Value, b: &serde_json::Value, at: &str) -> Vec<String> {
    use serde_json::Value;
    match (a, b) {
        (Value::Object(x), Value::Object(y)) => x
            .iter()
            .flat_map(|(k, v)| match y.get(k) {
                Some(w) => flat_diff(v, w, &format!("{at}.{k}")),
                None => vec![format!("{at}.{k} removed")],
            })
            .collect(),
        _ if a == b => Vec::new(),
        _ => vec![format!("{at}: {a} -> {b}")],
    }
}

#[test]
fn network_page_makes_no_request() {
    // Entering Network queues no view request, station or maintenance action and starts no
    // server: the page only edits the draft.
    let (mut h, requests) = requests_harness(&Settings::default());
    h.run();
    assert!(h.state_mut().try_select_tab(OptionsTab::Network));
    h.run();
    h.run();
    assert!(
        requests.borrow().is_empty(),
        "entering Network queued {:?}",
        *requests.borrow()
    );
    assert!(h.state_mut().take_request().is_none());
    assert!(h.state_mut().take_maint_request().is_none());
    assert!(!h.state().draft.server.activate);
    assert!(matches!(
        h.state().web_state,
        airscout::web_service::WebState::Off
    ));
}

/// A group and its one-line controls (accesskit role and label).
type FitGroup = (
    &'static str,
    &'static [(egui::accesskit::Role, &'static str)],
);
/// A page, its groups and its multi-line labels (name and the start of their text).
type FitPage = (
    OptionsTab,
    &'static [FitGroup],
    &'static [(&'static str, &'static str)],
);

#[test]
fn alarm_network_spectrum_controls_fit() {
    // The trace records only the Designer rects; the drawn widget bounds come from the
    // accesskit nodes. One-line texts stay on one line, the multi-line labels stay inside
    // their Designer rect, everything stays inside its group and clear of its neighbours.
    use egui::accesskit::Role;
    const LABEL3: &str = "AirScout can work as a server in a network.";
    const LABEL86: &str = "CAUTION: Running a web service is a potential security hole!";
    const LABEL65: &str = "AirScout can get FFT data from Spectrum Lab software via Network.";
    let pages: [FitPage; 3] = [
        (
            OptionsTab::Alarm,
            &[
                ("groupBox21", &[(Role::CheckBox, "Activate Alarm")]),
                (
                    "groupBox20",
                    &[(
                        Role::Label,
                        "If a plane is heading towards the path with suitable altitude, generate an alarm at distance of:",
                    ), (Role::Label, "km")],
                ),
                (
                    "groupBox19",
                    &[
                        (Role::CheckBox, "Bring window to front"),
                        (Role::CheckBox, "Play sound"),
                    ],
                ),
            ],
            &[],
        ),
        (
            OptionsTab::Network,
            &[
                ("groupBox31", &[(Role::CheckBox, "Activate Network Server")]),
                (
                    "groupBox24",
                    &[
                        (Role::Label, "AirScout UDP Server Name:"),
                        (Role::Label, "AirScout UDP Server Port:"),
                    ],
                ),
                ("groupBox32", &[(Role::Label, "AirScout HTTP Server Port:")]),
            ],
            &[("label3", LABEL3), ("label86", LABEL86)],
        ),
        (
            OptionsTab::SpecLab,
            &[(
                "groupBox3",
                &[
                    (Role::CheckBox, "Activate Connection"),
                    (Role::Label, "Server URL"),
                    (Role::Label, "Server Filename:"),
                    (Role::Label, "F1:"),
                    (Role::Label, "F2:"),
                    (Role::Label, "Update Interval:"),
                    (Role::Label, "sec"),
                ],
            )],
            &[("label65", LABEL65)],
        ),
    ];
    assert_pages_fit(&pages);
}

/// The height `text` in `group` may take: one line, or the Designer height of a taller
/// control (a 27 pt button). Only the text controls inside `group` count: a group box
/// records a `Container` entry with its title, which a control may repeat.
fn line_limit(trace: &[Entry], group: &str, text: &str, one_line: f32) -> f32 {
    trace
        .iter()
        .find(|e| e.kind == Kind::Text && e.text == text && e.path.iter().any(|p| p == group))
        .map_or(one_line, |e| e.rect.height().max(one_line))
}

#[test]
fn line_limit_uses_the_control_not_its_group() {
    // A group box records a `Container` entry with its title before its children, so a
    // control that repeats the title must still get its own one-line limit.
    let entry = |path: &[&str], name: &str, kind: Kind, h: f32| Entry {
        path: path.iter().map(|p| (*p).to_owned()).collect(),
        name: name.to_owned(),
        kind,
        text: "Activate".to_owned(),
        rect: egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(100.0, h)),
    };
    let trace = [
        entry(&["$this"], "groupBox9", Kind::Container, 80.0),
        entry(&["$this"], "groupBox1", Kind::Container, 60.0),
        entry(&["$this", "groupBox1"], "cb_Activate", Kind::Text, 17.0),
    ];
    assert_eq!(line_limit(&trace, "groupBox1", "Activate", 21.0), 21.0);
    // A taller control keeps its Designer height.
    let mut tall = trace.clone();
    tall[2].rect.max.y = 27.0;
    assert_eq!(line_limit(&tall, "groupBox1", "Activate", 21.0), 27.0);

    // The real CAT page: the check box repeats its group title.
    let mut dlg = OptionsDlg::new(&Settings::default());
    dlg.tab = OptionsTab::Cat;
    let mut h = Harness::builder()
        .with_size(egui::vec2(1366.0, 768.0))
        .build_ui_state(
            |ui, dlg: &mut OptionsDlg| {
                trace::enable(ui.ctx());
                let _ = dlg.show(ui.ctx());
            },
            dlg,
        );
    let real = settled_trace(&mut h);
    let cb = real
        .iter()
        .find(|e| e.name == "cb_Options_CAT_Activate")
        .expect("cb_Options_CAT_Activate in trace");
    assert_eq!(cb.text, "Activate CAT Interface");
    assert_eq!(
        line_limit(&real, "groupBox57", "Activate CAT Interface", 21.0),
        cb.rect.height().max(21.0)
    );
}

/// For each of `pages` at each of [`RENDER_SETTINGS`]: the one-line controls of each group
/// stay on one line, inside their group and clear of their neighbours (the listed controls
/// and the group's fields); the multi-line labels stay inside their Designer rect.
fn assert_pages_fit(pages: &[FitPage]) {
    use egui::accesskit::Role;
    for (size, ppp) in RENDER_SETTINGS {
        for (tab, groups, wrapped) in pages {
            let mut dlg = OptionsDlg::new(&Settings::default());
            dlg.tab = *tab;
            let mut h = Harness::builder()
                .with_size(size)
                .with_pixels_per_point(ppp)
                .build_ui_state(
                    |ui, dlg: &mut OptionsDlg| {
                        trace::enable(ui.ctx());
                        let _ = dlg.show(ui.ctx());
                    },
                    dlg,
                );
            let trace = settled_trace(&mut h);
            let at = format!("{tab:?} at {size:?} ppp {ppp}");
            let style = h.ctx.global_style();
            let one_line = 17f32.max(style.spacing.interact_size.y) + style.spacing.item_spacing.y;
            for (group, controls) in *groups {
                // A group box, or a tab page's body (not its header).
                let bounds = trace
                    .iter()
                    .find(|e| e.name == *group && e.kind == Kind::Container)
                    .unwrap_or_else(|| panic!("{group} not in trace"))
                    .rect
                    .expand(0.5);
                let mut rects: Vec<(&str, egui::Rect)> = Vec::new();
                for (role, text) in *controls {
                    let r = h
                        .get_all_by_role_and_label(*role, text)
                        .map(|n| n.rect())
                        .find(|r| bounds.intersects(*r))
                        .unwrap_or_else(|| panic!("{text:?} not drawn in {group}, {at}"));
                    // A control taller than one line (a 27 pt button) may fill its Designer
                    // height.
                    let limit = line_limit(&trace, group, text, one_line);
                    assert!(r.height() <= limit, "{text:?} {r:?} wraps, {at}");
                    assert!(
                        bounds.contains_rect(r),
                        "{text:?} {r:?} outside {group} {bounds:?}, {at}"
                    );
                    rects.push((text, r));
                }
                // The fields of the group are neighbours too.
                for e in trace.iter().filter(|e| {
                    e.path.last().map(String::as_str) == Some(*group)
                        && (e.name.starts_with("tb_")
                            || e.name.starts_with("cb_")
                            || e.name.starts_with("ud_")
                            || e.name.starts_with("int32TextBox"))
                        && !controls.iter().any(|(_, t)| *t == e.text)
                }) {
                    rects.push((e.name.as_str(), e.rect));
                }
                for (i, (a, ra)) in rects.iter().enumerate() {
                    for (b, rb) in &rects[i + 1..] {
                        let o = ra.intersect(*rb);
                        assert!(
                            o.width() <= 0.5 || o.height() <= 0.5,
                            "{a:?} {ra:?} overlaps {b:?} {rb:?} in {group}, {at}"
                        );
                    }
                }
            }
            for (name, start) in *wrapped {
                let designer = rect_of(&trace, name).expand(0.5);
                let r = h
                    .get_by(|n| {
                        n.role() == Role::Label
                            && [n.label(), n.value()]
                                .into_iter()
                                .flatten()
                                .any(|t| t.starts_with(start))
                    })
                    .rect();
                assert!(
                    designer.contains_rect(r),
                    "{name} {r:?} outside its Designer rect {designer:?}, {at}"
                );
            }
        }
    }
}

// --- Track page ---

/// The Designer roots of the Track page.
const TRACK_ROOTS: [&str; 6] = [
    "groupBox28",
    "gb_Options_Track_Serial",
    "gb_Options_Track_UDP",
    "gb_Options_Track_DDE",
    "gb_Options_Track_File",
    "gb_Options_Doppler",
];

/// The row description labels of the Doppler radios, in the order None, A, B, C, D.
const DOPPLER_ROWS: [(as_settings::DopplerStrategy, &str); 5] = [
    (as_settings::DopplerStrategy::None, "None"),
    (
        as_settings::DopplerStrategy::A,
        "Constant TX: Both stations compensate their own RX frequency only.",
    ),
    (
        as_settings::DopplerStrategy::B,
        "Constant RX: Both stations compensate their own TX frequency only.",
    ),
    (
        as_settings::DopplerStrategy::C,
        "Compensate both RX + TX at my station: DX station does nothing at all.",
    ),
    (
        as_settings::DopplerStrategy::D,
        "Constant frequency at aircraft: Both stations have to compensate RX + TX .",
    ),
];

/// `label155.Text` (start).
const LABEL155: &str = "You can see the dial frequency from rig here and choose how to compensate \
Doppler shift on your site and on DX site.";

#[test]
fn track_matches_designer() {
    // The DDE group is drawn on every platform (disabled off Windows).
    let reference = gui_ref::load("OptionsDlg");
    for (size, ppp) in RENDER_SETTINGS {
        let trace = trace_options_with_ppp(OptionsTab::Track, size, ppp, |dlg| {
            dlg.draft.track.activate = true;
            dlg.draft.cat.activate = true;
        });
        for root in TRACK_ROOTS {
            assert_subtree("OptionsDlg", root, None, &trace);
        }
        let names: Vec<&str> = reference
            .controls
            .iter()
            .filter(|c| {
                TRACK_ROOTS.contains(&c.name.as_str()) || TRACK_ROOTS.contains(&c.parent.as_str())
            })
            .map(|c| c.name.as_str())
            .collect();
        assert_designer_rects("OptionsDlg", &trace, &names);
        assert!(
            trace
                .iter()
                .filter(|e| e.path.iter().any(|p| p == "tab_Options_Track"))
                .all(|e| names.contains(&e.name.as_str())),
            "tab_Options_Track: a control outside the Designer"
        );
        assert_eq!(rect_text(&trace, "label151"), "Track Refresh Rate:");
        assert_eq!(rect_text(&trace, "label185"), "ms");
    }
}

/// A Track page harness with tracking and CAT active, traced.
fn track_harness(s: &Settings) -> (Harness<'static, OptionsDlg>, Vec<Entry>) {
    let mut s = s.clone();
    s.track.activate = true;
    s.cat.activate = true;
    let mut h = traced_harness(OptionsTab::Track, &s, egui::vec2(1366.0, 768.0), 1.0, 12.5);
    h.run();
    let trace = settled_trace(&mut h);
    (h, trace)
}

#[test]
fn doppler_radios_select_strategy() {
    use egui::accesskit::Role;
    let (mut h, trace) = track_harness(&Settings::default());
    let doppler = rect_of(&trace, "gb_Options_Doppler").expand(0.5);
    // Start from D, so every click below changes the strategy.
    for (strategy, label) in DOPPLER_ROWS.iter().rev().chain(DOPPLER_ROWS.iter().take(1)) {
        if *strategy == as_settings::DopplerStrategy::None {
            // `label184` "None" is shared with the four output-group `None` radios.
            h.get_all_by_role_and_label(Role::RadioButton, label)
                .find(|n| doppler.contains_rect(n.rect()))
                .expect("the Doppler None radio")
                .click();
        } else {
            h.get_by_role_and_label(Role::RadioButton, label).click();
        }
        h.run();
        assert_eq!(h.state().draft.doppler.strategy, *strategy, "{label}");
    }
}

#[test]
fn dial_frequency_is_read_only() {
    use egui::accesskit::Role;
    let mut s = Settings::default();
    s.doppler.dial_freq_hz = 144_300_000;
    let (mut h, _) = track_harness(&s);
    let field = h.get_by_role_and_label(Role::TextInput, LABEL155);
    assert_eq!(field.value().as_deref(), Some("144300000"));
    field.click();
    h.run();
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.run();
    h.get_by_role_and_label(Role::TextInput, LABEL155)
        .type_text("1000");
    h.run();
    h.key_press(egui::Key::Enter);
    h.run();
    assert_eq!(h.state().draft.doppler.dial_freq_hz, 144_300_000);
}

#[test]
fn track_offset_keeps_stored_value() {
    // Above the C# 30 s and the old 3600 s; a refresh rate above the C# 10 000 ms.
    let mut s = Settings::default();
    s.track.offset_s = 5000;
    s.track.update_ms = 50;
    s.cat.activate = true;
    s.cat.update_ms = 50_000;
    s.cat.timeout_ms = 20;
    s.track.update_ms = 20_000;
    let mut dlg = OptionsDlg::new(&s);
    dlg.tab = OptionsTab::Track;
    let outcomes = Rc::new(RefCell::new(Vec::new()));
    let slot = outcomes.clone();
    let mut h = Harness::builder()
        .with_size(egui::vec2(1366.0, 768.0))
        .build_ui_state(
            move |ui, dlg: &mut OptionsDlg| {
                if let Some(o) = dlg.show(ui.ctx()) {
                    slot.borrow_mut().push(o);
                }
            },
            dlg,
        );
    h.run();
    h.get_by_label("OK").click();
    h.run();
    let outcomes = outcomes.borrow();
    let Some(airscout::ui::options::OptionsOutcome::Ok(d)) = outcomes.first() else {
        panic!("OK refused: {outcomes:?}");
    };
    assert_eq!(d.track.offset_s, 5000);
    assert_eq!(d.track.update_ms, 20_000);
}

#[test]
fn track_refresh_rate_edits_use_csharp_range() {
    let (mut h, _) = track_harness(&Settings::default());
    type_spin(&mut h, "Track Refresh Rate:", "50");
    assert_eq!(h.state().draft.track.update_ms, 100);
    type_spin(&mut h, "Track Refresh Rate:", "2500");
    assert_eq!(h.state().draft.track.update_ms, 2500);
    type_spin(&mut h, "Tracking Time Offset:", "-99");
    assert_eq!(h.state().draft.track.offset_s, -30);
}

#[test]
fn track_controls_fit() {
    use egui::accesskit::Role;
    let page: FitPage = (
        OptionsTab::Track,
        &[
            (
                "groupBox28",
                &[
                    (Role::CheckBox, "Activate Tracking"),
                    (Role::Label, "Track Refresh Rate:"),
                    (Role::Label, "ms"),
                    (Role::Label, "Tracking Time Offset:"),
                    (Role::Label, "s"),
                ],
            ),
            (
                "gb_Options_Track_Serial",
                &[
                    (Role::RadioButton, "None"),
                    (Role::RadioButton, "GS-232A Az only"),
                    (Role::RadioButton, "GS-232A Az/El"),
                    (Role::Label, "Port:"),
                    (Role::Label, "Baudrate:"),
                ],
            ),
            (
                "gb_Options_Track_UDP",
                &[
                    (Role::RadioButton, "None"),
                    (Role::RadioButton, "UDP Broadcast (Win-Test) Az only"),
                    (Role::RadioButton, "UDP Broadcast (AirScout) Az/El "),
                    (Role::Label, "Port:"),
                ],
            ),
            (
                "gb_Options_Track_DDE",
                &[
                    (Role::RadioButton, "None"),
                    (Role::RadioButton, "Ham Radio Deluxe (HRDRotator.exe)"),
                ],
            ),
            (
                "gb_Options_Track_File",
                &[
                    (Role::RadioButton, "None"),
                    (Role::RadioButton, "Native Az/El"),
                    (Role::RadioButton, "WSJT Az/El"),
                ],
            ),
            (
                "gb_Options_Doppler",
                &[
                    (Role::Label, "Hz"),
                    (Role::Label, "Doppler Compensation"),
                    (Role::Label, "My Station"),
                    (Role::Label, "DX Station"),
                    (Role::Label, DOPPLER_ROWS[1].1),
                    (Role::Label, DOPPLER_ROWS[2].1),
                    (Role::Label, DOPPLER_ROWS[3].1),
                    (Role::Label, DOPPLER_ROWS[4].1),
                ],
            ),
        ],
        &[("label155", "You can see the dial frequency")],
    );
    assert_pages_fit(&[page]);
    // The row descriptions end before the DX Station columns (`label172` ... at x 538).
    for (size, ppp) in RENDER_SETTINGS {
        let mut dlg = OptionsDlg::new(&Settings::default());
        dlg.tab = OptionsTab::Track;
        let mut h = Harness::builder()
            .with_size(size)
            .with_pixels_per_point(ppp)
            .build_ui_state(
                |ui, dlg: &mut OptionsDlg| {
                    trace::enable(ui.ctx());
                    let _ = dlg.show(ui.ctx());
                },
                dlg,
            );
        let trace = settled_trace(&mut h);
        let dx = rect_of(&trace, "label153").left();
        for (_, label) in &DOPPLER_ROWS[1..] {
            let r = h.get_by_role_and_label(Role::Label, label).rect();
            assert!(
                r.right() <= dx,
                "{label:?} {r:?} reaches the DX columns at {dx}, {size:?} ppp {ppp}"
            );
        }
        // The five text-less radios stay clear of each other.
        let doppler = rect_of(&trace, "gb_Options_Doppler").expand(0.5);
        let radios: Vec<egui::Rect> = DOPPLER_ROWS
            .iter()
            .map(|(_, label)| {
                h.get_all_by_role_and_label(Role::RadioButton, label)
                    .map(|n| n.rect())
                    .find(|r| doppler.contains_rect(*r))
                    .unwrap_or_else(|| panic!("radio of {label:?} not in gb_Options_Doppler"))
            })
            .collect();
        for (i, a) in radios.iter().enumerate() {
            for b in &radios[i + 1..] {
                let o = a.intersect(*b);
                assert!(
                    o.width() <= 0.5 || o.height() <= 0.5,
                    "Doppler radio {a:?} overlaps {b:?}, {size:?} ppp {ppp}"
                );
            }
        }
    }
}

// --- CAT page ---

/// The Designer roots of the CAT page.
const CAT_ROOTS: [&str; 4] = [
    "groupBox57",
    "gb_Options_CAT_RigType",
    "gb_Options_CAT_PortSettings",
    "gb_Options_CAT_OperatingInstructions",
];

/// The Rust-only rigctld rows of `gb_Options_CAT_Rust` (D-037).
const CAT_RIGCTLD_ROWS: [&str; 5] = [
    "lbl_Options_CAT_RigctldHost",
    "tb_Options_CAT_RigctldHost",
    "lbl_Options_CAT_RigctldPort",
    "tb_Options_CAT_RigctldPort",
    "lbl_Options_CAT_RigctldSecurity",
];

/// The Rust-only native Hamlib rows of `gb_Options_CAT_Rust` (D-037).
const CAT_HAMLIB_ROWS: [&str; 2] = ["lbl_Options_CAT_HamlibModel", "tb_Options_CAT_HamlibModel"];

/// `label199.Text`, drawn with its literal ampersand (`UseMnemonic = false`).
const RIG_LABEL: &str = "Select CAT-Engine & Rig-Type:";

/// The four engines a stored setting can name.
const CAT_ENGINES: [as_settings::CatEngine; 4] = [
    as_settings::CatEngine::None,
    as_settings::CatEngine::Rigctld,
    as_settings::CatEngine::Hamlib,
    as_settings::CatEngine::OmniRig,
];

#[test]
fn cat_matches_designer() {
    use as_settings::CatEngine;
    // The Serial Port Settings group is drawn in every build and for every engine.
    let reference = gui_ref::load("OptionsDlg");
    let allow = load_allow("OptionsDlg");
    for (size, ppp) in RENDER_SETTINGS {
        for engine in CAT_ENGINES {
            let trace = trace_options_with_ppp(OptionsTab::Cat, size, ppp, |dlg| {
                dlg.draft.cat.activate = true;
                dlg.draft.cat.engine = engine;
            });
            let at = format!("{engine:?} at {size:?} ppp {ppp}");
            for root in CAT_ROOTS {
                assert_subtree("OptionsDlg", root, None, &trace);
            }
            let names: Vec<&str> = reference
                .controls
                .iter()
                .filter(|c| {
                    CAT_ROOTS.contains(&c.name.as_str()) || CAT_ROOTS.contains(&c.parent.as_str())
                })
                .map(|c| c.name.as_str())
                .collect();
            assert_designer_rects("OptionsDlg", &trace, &names);
            let rigctld = engine == CatEngine::Rigctld;
            let hamlib = engine == CatEngine::Hamlib && as_cat::hamlib_available();
            let mut extras: Vec<&str> = Vec::new();
            if rigctld || hamlib {
                extras.push("gb_Options_CAT_Rust");
            }
            if rigctld {
                extras.extend(CAT_RIGCTLD_ROWS);
            }
            if hamlib {
                extras.extend(CAT_HAMLIB_ROWS);
            }
            let drawn: Vec<&str> = trace
                .iter()
                .filter(|e| e.path.iter().any(|p| p == "tab_Options_CAT"))
                .map(|e| e.name.as_str())
                .filter(|n| !names.contains(n))
                .collect();
            let mut sorted = drawn.clone();
            sorted.sort_unstable();
            sorted.dedup();
            let mut want = extras.clone();
            want.sort_unstable();
            assert_eq!(sorted, want, "Rust-only controls, {at}");
            // The Rust-only group follows the Operating Instructions, below it, in the page.
            let instructions = rect_of(&trace, "gb_Options_CAT_OperatingInstructions");
            if let Some(group) = trace.iter().find(|e| e.name == "gb_Options_CAT_Rust") {
                assert_eq!(
                    group.path.last().map(String::as_str),
                    Some("tab_Options_CAT"),
                    "{at}"
                );
                assert!(group.rect.top() >= instructions.bottom(), "{at}");
                assert_eq!(group.rect.left(), instructions.left(), "{at}");
            }
            for name in &extras {
                assert!(
                    allow
                        .iter()
                        .any(|a| a.name == *name && a.what == "extra" && a.deviation == "D-037"),
                    "{name} has no D-037 extra entry"
                );
            }
            assert_eq!(rect_text(&trace, "label199"), RIG_LABEL, "{at}");
            assert_eq!(rect_text(&trace, "label189"), "CAT Refresh [ms]:");
            assert_eq!(rect_text(&trace, "label190"), "Poll Int [ms]:");
            assert_eq!(rect_text(&trace, "label149"), "Timeout [ms]:");
        }
    }
    assert!(allow
        .iter()
        .any(|a| a.name == "label199" && a.what == "text" && a.deviation == "D-037"));
}

/// Open the rig list of the CAT page and click `item`.
fn pick_rig(h: &mut Harness<'static, OptionsDlg>, item: &str) {
    use egui::accesskit::Role;
    h.get_by_role_and_label(Role::ComboBox, RIG_LABEL).click();
    h.run();
    h.get_by_label(item).click();
    h.run();
}

#[test]
fn rig_list_selects_engine() {
    use as_settings::CatEngine;
    use egui::accesskit::Role;
    let mut s = Settings::default();
    s.cat.activate = true;
    let mut h = dialog_harness(OptionsTab::Cat, &s);
    // The list: `[None]`, the four OmniRig rigs where OmniRig exists, rigctld and the native
    // library where it is compiled in.
    h.get_by_role_and_label(Role::ComboBox, RIG_LABEL).click();
    h.run();
    h.get_by_label("[None]");
    h.get_by_label("[rigctld] Hamlib rigctld (TCP)");
    for n in 1..=4 {
        let rig = format!("[OmniRig] Rig {n}");
        assert_eq!(
            h.query_by_label(&rig).is_some(),
            as_cat::omnirig_available(),
            "{rig}"
        );
    }
    assert_eq!(
        h.query_by_label("[Hamlib] native library").is_some(),
        as_cat::hamlib_available()
    );
    h.key_press(egui::Key::Escape);
    h.run();
    if as_cat::omnirig_available() {
        pick_rig(&mut h, "[OmniRig] Rig 3");
        assert_eq!(h.state().draft.cat.engine, CatEngine::OmniRig);
        assert_eq!(h.state().draft.cat.omnirig_rig, 3);
    }
    pick_rig(&mut h, "[rigctld] Hamlib rigctld (TCP)");
    assert_eq!(h.state().draft.cat.engine, CatEngine::Rigctld);
    // Picking another engine keeps the stored OmniRig rig.
    let rig = if as_cat::omnirig_available() { 3 } else { 1 };
    assert_eq!(h.state().draft.cat.omnirig_rig, rig);
    pick_rig(&mut h, "[None]");
    assert_eq!(h.state().draft.cat.engine, CatEngine::None);
}

/// Whether the control of `role` named by `label` is disabled.
fn disabled(h: &Harness<'static, OptionsDlg>, role: egui::accesskit::Role, label: &str) -> bool {
    h.get_by_role_and_label(role, label)
        .accesskit_node()
        .is_disabled()
}

#[test]
fn port_group_disabled_for_omnirig() {
    use as_settings::CatEngine;
    use egui::accesskit::Role;
    const SERIAL: [&str; 7] = [
        "PortName:",
        "Baudrate:",
        "Databits:",
        "Parity:",
        "Stopbits:",
        "RTS:",
        "DTR:",
    ];
    for activate in [true, false] {
        for engine in CAT_ENGINES {
            let mut s = Settings::default();
            s.cat.activate = activate;
            s.cat.engine = engine;
            let h = dialog_harness(OptionsTab::Cat, &s);
            let at = format!("{engine:?}, activate {activate}");
            // C# (`OptionsDlg.cs:2867-2909`): every group follows the activation; the port
            // group is disabled for OmniRig.
            let port_group = activate && engine != CatEngine::OmniRig;
            // Capability guard: only the native Hamlib engine reads the serial fields and
            // the poll interval.
            let serial = port_group && engine == CatEngine::Hamlib && as_cat::hamlib_available();
            assert_eq!(disabled(&h, Role::ComboBox, RIG_LABEL), !activate, "{at}");
            assert_eq!(
                disabled(&h, Role::SpinButton, "CAT Refresh [ms]:"),
                !activate,
                "{at}"
            );
            assert_eq!(
                disabled(&h, Role::SpinButton, "Timeout [ms]:"),
                !port_group,
                "{at}"
            );
            assert_eq!(
                disabled(&h, Role::SpinButton, "Poll Int [ms]:"),
                !serial,
                "{at}"
            );
            for label in SERIAL {
                assert_eq!(
                    disabled(&h, Role::ComboBox, label),
                    !serial,
                    "{label}, {at}"
                );
            }
            assert_eq!(
                disabled(&h, Role::TextInput, "PortName:"),
                !serial,
                "PortName text, {at}"
            );
        }
    }
}

#[test]
fn poll_default_matches_csharp() {
    use egui::accesskit::Role;
    // `CAT_Poll` (`AirScout.CAT/Properties/Settings.settings:38-40`) and the Designer ranges
    // of `ud_Options_CAT_Update`, `ud_Options_CAT_Poll` and `ud_Options_CAT_Timeout`.
    assert_eq!(Settings::default().cat.poll_ms, 100);
    let mut s = Settings::default();
    s.cat.activate = true;
    let h = dialog_harness(OptionsTab::Cat, &s);
    for label in ["CAT Refresh [ms]:", "Poll Int [ms]:", "Timeout [ms]:"] {
        let node = h.get_by_role_and_label(Role::SpinButton, label);
        let n = node.accesskit_node();
        assert_eq!(n.min_numeric_value(), Some(100.0), "{label}");
        assert_eq!(n.max_numeric_value(), Some(10_000.0), "{label}");
        assert_eq!(n.numeric_value_step(), Some(100.0), "{label}");
    }
    let poll = h.get_by_role_and_label(Role::SpinButton, "Poll Int [ms]:");
    assert_eq!(poll.accesskit_node().numeric_value(), Some(100.0));
}

#[test]
fn cat_update_keeps_stored_value() {
    // Below the C# 100 ms minimum: shown as is, not rewritten by OK.
    let mut s = Settings::default();
    s.cat.activate = true;
    s.cat.engine = as_settings::CatEngine::Hamlib;
    s.cat.update_ms = 50;
    s.cat.poll_ms = 50;
    s.cat.timeout_ms = 50;
    s.cat.baudrate = 4_000_000;
    s.cat.port_name = "/dev/ttyTEST0".into();
    let mut dlg = OptionsDlg::new(&s);
    dlg.tab = OptionsTab::Cat;
    let outcomes = Rc::new(RefCell::new(Vec::new()));
    let slot = outcomes.clone();
    let mut h = Harness::builder()
        .with_size(egui::vec2(1366.0, 768.0))
        .build_ui_state(
            move |ui, dlg: &mut OptionsDlg| {
                if let Some(o) = dlg.show(ui.ctx()) {
                    slot.borrow_mut().push(o);
                }
            },
            dlg,
        );
    h.run();
    h.get_by_label("OK").click();
    h.run();
    let outcomes = outcomes.borrow();
    let Some(airscout::ui::options::OptionsOutcome::Ok(d)) = outcomes.first() else {
        panic!("OK refused: {outcomes:?}");
    };
    assert_eq!(d.cat.update_ms, 50);
    assert_eq!(d.cat.poll_ms, 50);
    assert_eq!(d.cat.timeout_ms, 50);
    assert_eq!(d.cat.baudrate, 4_000_000);
    assert_eq!(d.cat.port_name, "/dev/ttyTEST0");
}

#[test]
fn port_name_shows_stored_name() {
    use egui::accesskit::Role;
    let mut s = Settings::default();
    s.cat.activate = true;
    s.cat.engine = as_settings::CatEngine::Hamlib;
    s.cat.port_name = "/dev/ttyTEST0".into();
    let mut h = dialog_harness(OptionsTab::Cat, &s);
    assert_eq!(
        h.get_by_role_and_label(Role::TextInput, "PortName:")
            .value()
            .as_deref(),
        Some("/dev/ttyTEST0")
    );
    if as_cat::hamlib_available() {
        // The list offers the stored name next to the ports of this computer.
        h.get_by_role_and_label(Role::ComboBox, "PortName:").click();
        h.run();
        assert!(h.query_by_label("/dev/ttyTEST0").is_some());
    }
}

#[test]
fn cat_controls_fit() {
    use egui::accesskit::Role;
    let engines = if as_cat::omnirig_available() {
        ("1. OmniRig", Some("2. Hamlib rigctld"))
    } else if as_cat::hamlib_available() {
        ("1. Hamlib rigctld", Some("2. Hamlib native"))
    } else {
        ("1. Hamlib rigctld", None)
    };
    let mut wrapped = vec![
        ("richTextBox2", "AirScout supports"),
        ("richTextBox3", engines.0),
        ("richTextBox4", "Rig must support"),
        ("richTextBox1", "CAT control is introduced"),
    ];
    if let Some(second) = engines.1 {
        wrapped.push(("richTextBox5", second));
    }
    let wrapped: &'static [(&str, &str)] = Box::leak(wrapped.into_boxed_slice());
    let page: FitPage = (
        OptionsTab::Cat,
        &[
            (
                "groupBox57",
                &[
                    (Role::CheckBox, "Activate CAT Interface"),
                    (Role::Label, "CAT Refresh [ms]:"),
                ],
            ),
            ("gb_Options_CAT_RigType", &[(Role::Label, RIG_LABEL)]),
            (
                "gb_Options_CAT_PortSettings",
                &[
                    (Role::Label, "PortName:"),
                    (Role::Label, "Baudrate:"),
                    (Role::Label, "Databits:"),
                    (Role::Label, "Parity:"),
                    (Role::Label, "Stopbits:"),
                    (Role::Label, "RTS:"),
                    (Role::Label, "DTR:"),
                    (Role::Label, "Poll Int [ms]:"),
                    (Role::Label, "Timeout [ms]:"),
                ],
            ),
        ],
        wrapped,
    );
    assert_pages_fit(&[page]);
}

#[test]
fn cat_rust_group_fits() {
    // The Rust-only rows stay on one line, inside `gb_Options_CAT_Rust` and clear of each other;
    // the rigctld note stays inside the group.
    use egui::accesskit::Role;
    let cases: Vec<(as_settings::CatEngine, Vec<&str>)> = {
        let mut v = vec![(as_settings::CatEngine::Rigctld, vec!["Host:", "Port:"])];
        if as_cat::hamlib_available() {
            v.push((as_settings::CatEngine::Hamlib, vec!["Hamlib Rig Model:"]));
        }
        v
    };
    for (size, ppp) in RENDER_SETTINGS {
        for (engine, labels) in &cases {
            let mut s = Settings::default();
            s.cat.activate = true;
            s.cat.engine = *engine;
            let mut h = traced_harness(OptionsTab::Cat, &s, size, ppp, 12.5);
            let trace = settled_trace(&mut h);
            let at = format!("{engine:?} at {size:?} ppp {ppp}");
            let group = rect_of(&trace, "gb_Options_CAT_Rust").expand(0.5);
            let style = h.ctx.global_style();
            let one_line = 17f32.max(style.spacing.interact_size.y) + style.spacing.item_spacing.y;
            let mut rects: Vec<(String, egui::Rect)> = Vec::new();
            for label in labels {
                let r = h.get_by_role_and_label(Role::Label, label).rect();
                assert!(r.height() <= one_line, "{label:?} {r:?} wraps, {at}");
                assert!(group.contains_rect(r), "{label:?} {r:?} outside, {at}");
                rects.push((label.to_string(), r));
            }
            for e in trace
                .iter()
                .filter(|e| e.path.last().map(String::as_str) == Some("gb_Options_CAT_Rust"))
                .filter(|e| e.name.starts_with("tb_"))
            {
                assert!(group.contains_rect(e.rect), "{} outside, {at}", e.name);
                rects.push((e.name.clone(), e.rect));
            }
            for (i, (a, ra)) in rects.iter().enumerate() {
                for (b, rb) in &rects[i + 1..] {
                    let o = ra.intersect(*rb);
                    assert!(
                        o.width() <= 0.5 || o.height() <= 0.5,
                        "{a} {ra:?} overlaps {b} {rb:?}, {at}"
                    );
                }
            }
            if *engine == as_settings::CatEngine::Rigctld {
                let note = h
                    .get_by(|n| {
                        n.role() == Role::Label
                            && [n.label(), n.value()]
                                .into_iter()
                                .flatten()
                                .any(|t| t.starts_with("rigctld is reached"))
                    })
                    .rect();
                assert!(
                    group.contains_rect(note),
                    "note {note:?} outside {group:?}, {at}"
                );
                let designer = rect_of(&trace, "lbl_Options_CAT_RigctldSecurity").expand(0.5);
                assert!(
                    designer.contains_rect(note),
                    "note {note:?} outside its rect, {at}"
                );
            }
        }
    }
}

// --- Watchlist and Misc. pages ---

/// The Designer roots of the Watchlist and Misc. pages and the page name.
const WATCHLIST_MISC: [(OptionsTab, &str, &[&str]); 2] = [
    (
        OptionsTab::Watchlist,
        "tab_Options_Watchlist",
        &[
            "groupBox50",
            "groupBox17",
            "btn_Options_Watchlist_Manage",
            "btn_Options_Watchlist_Clear",
        ],
    ),
    (
        OptionsTab::Misc,
        "tab_Options_Misc",
        &["label143", "groupBox15", "pb_Donate", "groupBox35"],
    ),
];

/// The directory buttons omitted by Decision 4 (D-038).
const OMITTED_DIRECTORY_BUTTONS: [&str; 2] = [
    "btn_Options_Open_LogDirectory",
    "btn_Options_Open_PluginDirectory",
];

#[test]
fn watchlist_misc_match_designer() {
    let reference = gui_ref::load("OptionsDlg");
    let allow = load_allow("OptionsDlg");
    for (size, ppp) in RENDER_SETTINGS {
        for (tab, page, roots) in WATCHLIST_MISC {
            let trace = trace_options_with_ppp(tab, size, ppp, |_| {});
            let at = format!("{page} at {size:?} ppp {ppp}");
            for root in roots {
                assert_subtree("OptionsDlg", root, None, &trace);
            }
            // The picture boxes are images without text: empty space (D-007, D-039).
            let names: Vec<&str> = reference
                .controls
                .iter()
                .filter(|c| roots.contains(&c.name.as_str()) || roots.contains(&c.parent.as_str()))
                .filter(|c| c.kind != "PictureBox" || c.name == "pb_Donate")
                .filter(|c| !OMITTED_DIRECTORY_BUTTONS.contains(&c.name.as_str()))
                .map(|c| c.name.as_str())
                .collect();
            assert_designer_rects("OptionsDlg", &trace, &names);
            assert!(
                trace
                    .iter()
                    .filter(|e| e.path.iter().any(|p| p == page))
                    .all(|e| names.contains(&e.name.as_str())),
                "{at}: a control outside the Designer"
            );
        }
        let trace = trace_options_with_ppp(OptionsTab::Misc, size, ppp, |_| {});
        assert_eq!(rect_text(&trace, "pb_Donate"), "Donate");
        for name in OMITTED_DIRECTORY_BUTTONS {
            assert!(trace.iter().all(|e| e.name != name), "{name} drawn");
        }
    }
    for name in OMITTED_DIRECTORY_BUTTONS {
        assert!(
            allow
                .iter()
                .any(|a| a.name == name && a.what == "missing" && a.deviation == "D-038"),
            "{name} has no D-038 missing entry"
        );
    }
}

#[test]
fn watchlist_misc_controls_fit() {
    use egui::accesskit::Role;
    const LABEL37: &str = "Watchlist allows you to pick";
    const LABEL143: &str = "You can change various settings";
    const SYNC: &str =
        "Keep in sync with KST user list (needs wtKST > V3.1 and network functions activated):";
    let pages: [FitPage; 2] = [
        (
            OptionsTab::Watchlist,
            &[
                (
                    "groupBox17",
                    &[
                        (Role::Label, "Number of entrys to keep in list:"),
                        (Role::CheckBox, SYNC),
                    ],
                ),
                (
                    "tab_Options_Watchlist",
                    &[
                        (Role::Button, "Manage Watchlist"),
                        (Role::Button, "Clear Watchlist"),
                    ],
                ),
            ],
            &[("label37", LABEL37)],
        ),
        (
            OptionsTab::Misc,
            &[
                (
                    "groupBox15",
                    &[
                        (
                            Role::Button,
                            "Open AirScout Program Directory in Explorer Window",
                        ),
                        (
                            Role::Button,
                            "Open AirScout Tmp Directory in Explorer Window",
                        ),
                    ],
                ),
                (
                    "groupBox35",
                    &[(
                        Role::CheckBox,
                        "Notify me on news published by www.airscout.eu",
                    )],
                ),
                ("tab_Options_Misc", &[(Role::Button, "Donate")]),
            ],
            &[("label143", LABEL143)],
        ),
    ];
    assert_pages_fit(&pages);
}

/// Whether the button `label` is disabled.
fn button_disabled(h: &Harness<'static, OptionsDlg>, label: &str) -> bool {
    h.get_by_role_and_label(egui::accesskit::Role::Button, label)
        .accesskit_node()
        .is_disabled()
}

#[test]
fn manage_and_clear_follow_sync() {
    // `cb_Options_Watchlist_SyncWithKST_CheckedChanged` (`OptionsDlg.cs:3168-3173`).
    let mut s = Settings::default();
    s.server.activate = true;
    s.watchlist_sync_with_kst = true;
    let mut h = dialog_harness(OptionsTab::Watchlist, &s);
    for button in ["Manage Watchlist", "Clear Watchlist"] {
        assert!(button_disabled(&h, button), "{button} enabled while synced");
    }
    h.state_mut().draft.watchlist_sync_with_kst = false;
    h.run();
    for button in ["Manage Watchlist", "Clear Watchlist"] {
        assert!(
            !button_disabled(&h, button),
            "{button} disabled without sync"
        );
    }
}

#[test]
fn clear_edits_the_draft() {
    let mut s = Settings::default();
    s.watchlist.0.push(as_settings::WatchlistItem {
        call: "TE1ST".into(),
        loc: "JO50AA".into(),
        ..as_settings::WatchlistItem::default()
    });
    let mut h = dialog_harness(OptionsTab::Watchlist, &s);
    h.get_by_label("Clear Watchlist").click();
    h.run();
    assert!(h.state().draft.watchlist.0.is_empty());
}

#[test]
fn max_count_keeps_stored_value() {
    // Above the C# 1000 and the old 100 000.
    let s = Settings {
        watchlist_max_count: 200_000,
        ..Settings::default()
    };
    let mut dlg = OptionsDlg::new(&s);
    dlg.tab = OptionsTab::Watchlist;
    let outcomes = Rc::new(RefCell::new(Vec::new()));
    let slot = outcomes.clone();
    let mut h = Harness::builder()
        .with_size(egui::vec2(1366.0, 768.0))
        .build_ui_state(
            move |ui, dlg: &mut OptionsDlg| {
                if let Some(o) = dlg.show(ui.ctx()) {
                    slot.borrow_mut().push(o);
                }
            },
            dlg,
        );
    h.run();
    h.get_by_label("OK").click();
    h.run();
    let outcomes = outcomes.borrow();
    let Some(airscout::ui::options::OptionsOutcome::Ok(d)) = outcomes.first() else {
        panic!("OK refused: {outcomes:?}");
    };
    assert_eq!(d.watchlist_max_count, 200_000);
}

#[test]
fn max_count_edits_use_csharp_range() {
    // `tb_Options_Watchlist_MaxCount`: 1 ... 1000 (`Designer.cs:7774-7775`).
    let names = ["tb_Options_Watchlist_MaxCount"];
    for (text, want) in [("5000", 1000), ("0", 1), ("250", 250)] {
        let mut h = dialog_harness(OptionsTab::Watchlist, &Settings::default());
        let field = h
            .get_all_by_role(egui::accesskit::Role::SpinButton)
            .next()
            .expect("the max count field");
        field.click();
        h.run();
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        h.run();
        h.get_all_by_role(egui::accesskit::Role::SpinButton)
            .find(|n| n.accesskit_node().is_focused())
            .expect("the field has focus")
            .type_text(text);
        h.run();
        h.key_press(egui::Key::Enter);
        h.run();
        assert_eq!(
            h.state().draft.watchlist_max_count,
            want,
            "{names:?} {text}"
        );
    }
}

/// A harness on the Misc. page that collects the `OpenUrl` commands of every frame.
fn url_harness(settings: &Settings) -> (Harness<'static, OptionsDlg>, Rc<RefCell<Vec<String>>>) {
    url_harness_on(OptionsTab::Misc, settings)
}

/// A traced harness on `tab` that collects the `OpenUrl` commands of every frame.
fn url_harness_on(
    tab: OptionsTab,
    settings: &Settings,
) -> (Harness<'static, OptionsDlg>, Rc<RefCell<Vec<String>>>) {
    let urls = Rc::new(RefCell::new(Vec::new()));
    let slot = urls.clone();
    let mut dlg = OptionsDlg::new(settings);
    dlg.tab = tab;
    let h = Harness::builder()
        .with_size(egui::vec2(1366.0, 768.0))
        .build_ui_state(
            move |ui, dlg: &mut OptionsDlg| {
                trace::enable(ui.ctx());
                let _ = dlg.show(ui.ctx());
                ui.ctx().output(|o| {
                    for c in &o.commands {
                        if let egui::OutputCommand::OpenUrl(open) = c {
                            slot.borrow_mut().push(open.url.clone());
                        }
                    }
                });
            },
            dlg,
        );
    (h, urls)
}

#[test]
fn donate_opens_url_on_click_only() {
    let (mut h, urls) = url_harness(&Settings::default());
    for _ in 0..3 {
        h.run();
    }
    assert!(urls.borrow().is_empty(), "opened {:?}", urls.borrow());
    h.get_by_role_and_label(egui::accesskit::Role::Button, "Donate")
        .click();
    h.run();
    assert_eq!(
        *urls.borrow(),
        vec![Settings::default().gui.donate_url.clone()]
    );
    assert_eq!(
        Settings::default().gui.donate_url,
        "http://www.airscout.eu/downloads/donate.html"
    );
}

#[test]
fn donate_opens_only_web_addresses() {
    // A hand-edited `Donate_URL` that is not a web address is not handed to the system.
    for url in [
        "file:///etc/passwd",
        "/usr/bin/true",
        "javascript:alert(1)",
        "",
    ] {
        let mut s = Settings::default();
        s.gui.donate_url = url.into();
        let (mut h, urls) = url_harness(&s);
        h.run();
        h.get_by_role_and_label(egui::accesskit::Role::Button, "Donate")
            .click();
        h.run();
        assert!(urls.borrow().is_empty(), "{url:?} opened");
        assert!(
            h.state().status_texts().1.contains("not a web address"),
            "{url:?}: {:?}",
            h.state().status_texts()
        );
    }
    let mut s = Settings::default();
    s.gui.donate_url = "HTTPS://localhost/donate".into();
    let (mut h, urls) = url_harness(&s);
    h.run();
    h.get_by_role_and_label(egui::accesskit::Role::Button, "Donate")
        .click();
    h.run();
    assert_eq!(*urls.borrow(), vec!["HTTPS://localhost/donate".to_string()]);
}

#[test]
fn donate_url_not_in_debug() {
    let mut s = Settings::default();
    s.gui.donate_url = "http://localhost/donate?token=TE1ST".into();
    let text = format!("{:?}", s.gui);
    assert!(!text.contains("donate"), "{text}");
    assert!(!format!("{s:?}").contains("token=TE1ST"));
}

// --- Info page ---

/// The Designer controls of `tab_Options_Info`.
const INFO_CONTROLS: [&str; 19] = [
    "label105",
    "label30",
    "label45",
    "lbl_Options_Elevation_SRTM1",
    "label17",
    "lbl_Options_Elevation_SRTM3",
    "lbl_Options_Elevation_GLOBE",
    "lbl_Options_Spherical",
    "label51",
    "label25",
    "lbl_Options_Map",
    "label27",
    "label26",
    "label24",
    "label23",
    "lbl_Options_Version",
    "label20",
    "label19",
    "btn_Options_License",
];

/// `lbl_Options_Elevation_SRTM3.Text` set by `tab_Options_Info_Enter` (`OptionsDlg.cs:3107`).
const INFO_SRTM3: &str = "3arsec (90m x 90m) Elevation Data from  SRTM - Project";

/// `lbl_Options_Map`: walkers instead of GMap.NET (Decision 13, D-041).
const INFO_MAP: &str = "walkers - slippy map widget for egui (MIT License)";

/// The Info links: label, linked text (the C# character range of `tab_Options_Info_Enter`,
/// `OptionsDlg.cs:3099-3112`) and URL. `lbl_Options_Map` links its first 7 characters to the
/// walkers repository (Decision 13).
const INFO_LINKS: [(&str, &str, &str); 6] = [
    (
        "lbl_Options_Spherical",
        "http://www.movable-type.co.uk/scripts/latlong.htm",
        "http://www.movable-type.co.uk/scripts/latlong.html",
    ),
    (
        "lbl_Options_Map",
        "walkers",
        "https://github.com/podusowski/walkers",
    ),
    (
        "lbl_Options_Elevation_GLOBE",
        "GLOBE",
        "http://www.ngdc.noaa.gov/mgg/topo/globe.html",
    ),
    (
        "lbl_Options_Elevation_SRTM3",
        "SRTM - Project",
        "http://srtm.usgs.gov/",
    ),
    (
        "lbl_Options_Elevation_SRTM1",
        "SRTM - Project",
        "http://srtm.usgs.gov",
    ),
    (
        "lbl_Options_Elevation_SRTM1",
        " ASTER",
        "http://asterweb.jpl.nasa.gov/index.asp",
    ),
];

/// The Rust-only port block after the Designer controls (D-042).
const INFO_PORT_BLOCK: [&str; 5] = [
    "lbl_Options_Info_PortName",
    "lbl_Options_Info_PortLicense",
    "lbl_Options_Info_PortCredit",
    "tb_Options_Info_Notice",
    "tb_Options_Info_PortTerms",
];

/// The Rust-only donation links at the top right of the page (D-064): name and text.
const INFO_DONATE: [(&str, &str); 2] = [
    (
        "lbl_Options_Info_DonateDL2ALF",
        "Donate to DL2ALF (AirScout)",
    ),
    (
        "lbl_Options_Info_DonateHRO",
        "Donate to HamRadioOnline (AirScout-RS)",
    ),
];

/// The donation link of the port (D-064).
const PORT_DONATE_URL: &str = "https://ko-fi.com/praktimarc";

#[test]
fn info_donate_links_in_free_space() {
    for (size, ppp) in RENDER_SETTINGS {
        let trace = trace_options_with_ppp(OptionsTab::Info, size, ppp, |_| {});
        let at = format!("Info at {size:?} ppp {ppp}");
        let page = trace
            .iter()
            .find(|e| e.name == "tab_Options_Info" && e.kind == Kind::Container)
            .expect("tab_Options_Info body")
            .rect
            .expand(0.5);
        let designer_bottom = page.top() + 480.0;
        for (name, text) in INFO_DONATE {
            assert_eq!(rect_text(&trace, name), text, "{name}, {at}");
            let r = rect_of(&trace, name);
            assert!(
                page.contains_rect(r) && r.bottom() <= designer_bottom,
                "{name} {r:?} outside the Designer page {page:?}, {at}"
            );
            for other in INFO_CONTROLS {
                let o = r.intersect(rect_of(&trace, other));
                assert!(
                    o.width() <= 0.5 || o.height() <= 0.5,
                    "{name} {r:?} overlaps {other}, {at}"
                );
            }
        }
    }
}

#[test]
fn info_donate_links_open_on_click_only() {
    use egui::accesskit::Role;
    let (mut h, urls) = url_harness_on(OptionsTab::Info, &Settings::default());
    for _ in 0..3 {
        h.run();
    }
    assert!(urls.borrow().is_empty(), "opened {:?}", urls.borrow());
    h.get_by_role_and_label(Role::Link, INFO_DONATE[0].1)
        .click();
    h.run();
    assert_eq!(
        *urls.borrow(),
        vec!["http://www.airscout.eu/downloads/donate.html".to_string()]
    );
    urls.borrow_mut().clear();
    h.get_by_role_and_label(Role::Link, INFO_DONATE[1].1)
        .click();
    h.run();
    assert_eq!(*urls.borrow(), vec![PORT_DONATE_URL.to_string()]);
    urls.borrow_mut().clear();
    h.run();
    assert!(urls.borrow().is_empty(), "opened again");

    // The DL2ALF link opens the stored `Donate_URL` as the Misc Donate button does: only a
    // web address reaches the system.
    let mut s = Settings::default();
    s.gui.donate_url = "HTTPS://localhost/donate".into();
    let (mut h, urls) = url_harness_on(OptionsTab::Info, &s);
    h.run();
    h.get_by_role_and_label(Role::Link, INFO_DONATE[0].1)
        .click();
    h.run();
    assert_eq!(*urls.borrow(), vec!["HTTPS://localhost/donate".to_string()]);
    for url in ["file:///etc/passwd", "javascript:alert(1)", ""] {
        let mut s = Settings::default();
        s.gui.donate_url = url.into();
        let (mut h, urls) = url_harness_on(OptionsTab::Info, &s);
        h.run();
        h.get_by_role_and_label(Role::Link, INFO_DONATE[0].1)
            .click();
        h.run();
        assert!(urls.borrow().is_empty(), "{url:?} opened");
        assert!(
            h.state().status_texts().1.contains("not a web address"),
            "{url:?}: {:?}",
            h.state().status_texts()
        );
        // The port link does not depend on the stored setting.
        h.get_by_role_and_label(Role::Link, INFO_DONATE[1].1)
            .click();
        h.run();
        assert_eq!(*urls.borrow(), vec![PORT_DONATE_URL.to_string()]);
    }
}

/// The port block shows the AirScout-RS terms and privacy addendum in its own scroll area
/// below the NOTICE text (D-042).
#[test]
fn info_shows_the_port_terms_addendum() {
    let addendum = port_terms_text();
    assert!(addendum.starts_with("+++ AIRSCOUT-RS"), "{addendum:?}");
    for (size, ppp) in RENDER_SETTINGS {
        let at = format!("Info at {size:?} ppp {ppp}");
        let trace = trace_options_with_ppp(OptionsTab::Info, size, ppp, |_| {});
        assert_eq!(
            rect_text(&trace, "tb_Options_Info_PortTerms"),
            addendum,
            "{at}"
        );
        let notice = rect_of(&trace, "tb_Options_Info_Notice");
        let terms = rect_of(&trace, "tb_Options_Info_PortTerms");
        assert!(terms.top() >= notice.bottom(), "{terms:?} {notice:?} {at}");
    }
    let (mut h, urls) = url_harness_on(OptionsTab::Info, &Settings::default());
    for _ in 0..3 {
        h.run();
    }
    assert!(h.query_by_label(addendum).is_some(), "addendum drawn");
    assert!(urls.borrow().is_empty(), "opened {:?}", urls.borrow());
}

#[test]
fn info_matches_designer() {
    let reference = gui_ref::load("OptionsDlg");
    for (size, ppp) in RENDER_SETTINGS {
        let trace = trace_options_with_ppp(OptionsTab::Info, size, ppp, |_| {});
        let at = format!("Info at {size:?} ppp {ppp}");
        assert_designer_rects("OptionsDlg", &trace, &INFO_CONTROLS);
        // The runtime texts of `tab_Options_Info_Enter`; every other control its Designer text.
        let runtime = [
            (
                "lbl_Options_Version",
                format!("Version: {}", env!("CARGO_PKG_VERSION")),
            ),
            ("lbl_Options_Elevation_SRTM3", INFO_SRTM3.to_string()),
            ("lbl_Options_Map", INFO_MAP.to_string()),
        ];
        for name in INFO_CONTROLS {
            let expected = runtime
                .iter()
                .find(|(n, _)| *n == name)
                .map(|(_, t)| t.clone())
                .unwrap_or_else(|| {
                    reference
                        .controls
                        .iter()
                        .find(|c| c.name == name)
                        .and_then(|c| c.text.clone())
                        .unwrap_or_default()
                });
            assert_eq!(rect_text(&trace, name), expected, "{name}, {at}");
        }
        // The port block follows the Designer controls, below the license button.
        let button = rect_of(&trace, "btn_Options_License");
        for name in INFO_PORT_BLOCK {
            let r = rect_of(&trace, name);
            assert!(
                r.top() >= button.bottom(),
                "{name} {r:?} above {button:?}, {at}"
            );
        }
        assert!(
            trace
                .iter()
                .filter(|e| e.path.iter().any(|p| p == "tab_Options_Info"))
                .all(|e| INFO_CONTROLS.contains(&e.name.as_str())
                    || INFO_PORT_BLOCK.contains(&e.name.as_str())
                    || INFO_DONATE.iter().any(|(n, _)| *n == e.name)),
            "{at}: a control outside the Designer, the port block and the donation links"
        );
    }

    // Each link opens its URL once, only on a click.
    let (mut h, urls) = url_harness_on(OptionsTab::Info, &Settings::default());
    let trace = settled_trace(&mut h);
    for _ in 0..3 {
        h.run();
    }
    assert!(urls.borrow().is_empty(), "opened {:?}", urls.borrow());
    for (label, text, url) in INFO_LINKS {
        let bounds = rect_of(&trace, label);
        let row = egui::Rect::from_x_y_ranges(bounds.left()..=f32::INFINITY, bounds.y_range());
        let links: Vec<_> = h
            .get_all_by_role_and_label(egui::accesskit::Role::Link, text)
            .filter(|n| row.contains(n.rect().center()))
            .collect();
        assert_eq!(links.len(), 1, "{label}: link {text:?}");
        links[0].click();
        h.run();
        assert_eq!(*urls.borrow(), vec![url.to_string()], "{label}: {text:?}");
        urls.borrow_mut().clear();
        h.run();
        assert!(urls.borrow().is_empty(), "{label}: opened again");
    }
}

#[test]
fn info_controls_fit() {
    // Every Info label stays on one line inside the page, clear of the others; the license
    // button keeps its text on one line.
    use egui::accesskit::Role;
    for (size, ppp) in RENDER_SETTINGS {
        let (mut h, _) = url_harness_on(OptionsTab::Info, &Settings::default());
        h.set_size(size);
        h.ctx.set_pixels_per_point(ppp);
        let trace = settled_trace(&mut h);
        let at = format!("Info at {size:?} ppp {ppp}");
        let page = trace
            .iter()
            .find(|e| e.name == "tab_Options_Info" && e.kind == Kind::Container)
            .expect("tab_Options_Info body")
            .rect
            .expand(0.5);
        let button = rect_of(&trace, "btn_Options_License");
        let style = h.ctx.global_style();
        let one_line = 17f32.max(style.spacing.interact_size.y) + style.spacing.item_spacing.y;
        let labels: Vec<(String, egui::Rect)> = h
            .get_all_by_role(Role::Label)
            .map(|n| (n.accesskit_node().label().unwrap_or_default(), n.rect()))
            .filter(|(_, r)| page.contains(r.center()) && r.bottom() <= button.top())
            .collect();
        // The 18 Designer labels and the two donation links (D-064).
        assert_eq!(labels.len(), 20, "Info labels drawn, {at}: {labels:?}");
        for (text, r) in &labels {
            assert!(r.height() <= one_line, "{text:?} {r:?} wraps, {at}");
            assert!(
                page.contains_rect(*r),
                "{text:?} {r:?} outside {page:?}, {at}"
            );
        }
        for (i, (a, ra)) in labels.iter().enumerate() {
            for (b, rb) in &labels[i + 1..] {
                let o = ra.intersect(*rb);
                assert!(
                    o.width() <= 0.5 || o.height() <= 0.5,
                    "{a:?} {ra:?} overlaps {b:?} {rb:?}, {at}"
                );
            }
        }
        let license = h
            .get_by_role_and_label(
                Role::Button,
                "Click here to see the complete license information.",
            )
            .rect();
        assert!(
            button.expand(0.5).contains_rect(license) || license.height() <= button.height(),
            "license button {license:?}, {at}"
        );
        assert!(
            page.contains_rect(license),
            "license button {license:?}, {at}"
        );
    }
}

#[test]
fn info_license_button_opens_license() {
    let mut h = dialog_harness(OptionsTab::Info, &Settings::default());
    assert!(h
        .query_by_label_contains("GNU GENERAL PUBLIC LICENSE")
        .is_none());
    h.get_by_role_and_label(
        egui::accesskit::Role::Button,
        "Click here to see the complete license information.",
    )
    .click();
    h.run();
    h.get_by_label_contains("GNU GENERAL PUBLIC LICENSE");
}

#[test]
fn info_allowlist_entries() {
    let allow = load_allow("OptionsDlg");
    for name in [
        "lbl_Options_Version",
        "lbl_Options_Elevation_SRTM3",
        "lbl_Options_Map",
    ] {
        assert!(
            allow
                .iter()
                .any(|a| a.name == name && a.what == "text" && a.deviation == "D-041"),
            "{name} has no D-041 text entry"
        );
    }
    for name in INFO_PORT_BLOCK {
        assert!(
            allow
                .iter()
                .any(|a| a.name == name && a.what == "extra" && a.deviation == "D-042"),
            "{name} has no D-042 extra entry"
        );
    }
    for (name, _) in INFO_DONATE {
        assert!(
            allow
                .iter()
                .any(|a| a.name == name && a.what == "extra" && a.deviation == "D-064"),
            "{name} has no D-064 extra entry"
        );
    }
}

/// Services that count every call that could reach the network.
#[derive(Clone, Default)]
struct NetCalls(Rc<RefCell<Vec<String>>>);

impl NetCalls {
    fn push(&self, call: impl Into<String>) {
        self.0.borrow_mut().push(call.into());
    }
}

impl airscout::app::Services for NetCalls {
    fn request_path(&mut self, _req: airscout::services::PathRequest) {}
    fn start_feed(
        &mut self,
        _id: u64,
        _s: &Settings,
        _c: std::sync::Arc<as_aircraft::PlaneInfoCache>,
    ) -> Result<(), String> {
        self.push("start_feed");
        Ok(())
    }
    fn stop_feed(&mut self) {}
    fn check_news(&mut self, url: &str) {
        self.push(format!("check_news {url}"));
    }
    fn restart_background(&mut self, _s: &Settings, _g: u64) {
        self.push("restart_background");
    }
    fn start_background(&mut self, _s: &Settings, _g: u64) {
        self.push("start_background");
    }
    fn request_qrz_lookup(&mut self, _id: u64, _who: airscout::station_edits::Who, _url: String) {
        self.push("request_qrz_lookup");
    }
    fn import_callsigns(&mut self, _id: u64, _path: std::path::PathBuf) {
        self.push("import_callsigns");
    }
    fn start_speclab(&mut self, _s: &Settings, _r: std::sync::Arc<std::sync::atomic::AtomicBool>) {
        self.push("start_speclab");
    }
    fn run_maintenance(&mut self, _id: u64, job: airscout::maintenance::MaintenanceJob) {
        self.push(format!("run_maintenance {job:?}"));
    }
    fn start_integrations(
        &mut self,
        _s: &Settings,
        _g: u64,
        _c: std::sync::Arc<as_aircraft::PlaneInfoCache>,
    ) {
        self.push("start_integrations");
    }
    fn set_web_settings(&mut self, _s: &Settings) {
        self.push("set_web_settings");
    }
}

#[test]
fn no_options_page_makes_network_requests() {
    // With the default settings and "Download missing elevation data" off (the elevation
    // pages load their catalogue while it is on), opening Options and entering all nineteen
    // pages starts no feed, download, lookup or server and opens no link: only the local
    // `Sizes` job runs.
    use airscout::app::AppState;
    let calls = NetCalls::default();
    let st = AppState::new(
        without_download(),
        None,
        Box::new(calls.clone()),
        std::sync::Arc::new(as_aircraft::PlaneInfoCache::new()),
    );
    let urls = Rc::new(RefCell::new(Vec::new()));
    let slot = urls.clone();
    let mut h = Harness::builder()
        .with_size(egui::vec2(1366.0, 768.0))
        .build_ui_state(
            move |ui, st: &mut AppState| {
                airscout::ui::control::show(ui, st);
                airscout::ui::dialogs::show(ui.ctx(), st);
                ui.ctx().output(|o| {
                    for c in &o.commands {
                        if let egui::OutputCommand::OpenUrl(open) = c {
                            slot.borrow_mut().push(open.url.clone());
                        }
                    }
                });
            },
            st,
        );
    h.run();
    calls.0.borrow_mut().clear();
    h.get_by_label("Options").click();
    h.run();
    assert_eq!(*calls.0.borrow(), vec!["run_maintenance Sizes".to_string()]);
    calls.0.borrow_mut().clear();
    let mut entered = 0;
    for tab in OptionsTab::all() {
        let dlg = h.state_mut().options_dlg.as_mut().expect("Options open");
        if dlg.try_select_tab(tab) {
            entered += 1;
        }
        h.run();
        h.run();
        assert!(
            calls.0.borrow().is_empty(),
            "{tab:?}: {:?}",
            *calls.0.borrow()
        );
        assert!(
            urls.borrow().is_empty(),
            "{tab:?}: opened {:?}",
            urls.borrow()
        );
        assert_eq!(h.state().options_dlg.as_ref().map(|d| d.tab), Some(tab));
    }
    assert_eq!(entered, 19);
}

/// An empty station coordinate (NaN after a call miss) keeps a minus typed first, key by key, so
/// a west or south position keeps its sign.
#[test]
fn empty_station_coordinate_keeps_a_typed_minus() {
    use egui::accesskit::Role;
    let s = Settings {
        my_lat: f64::NAN,
        my_lon: f64::NAN,
        ..Settings::default()
    };
    let mut h = dialog_harness(OptionsTab::Stations, &s);
    for (label, text, want) in [("Lon:", "-75", -75.0), ("Lat:", "-33.5", -33.5)] {
        // My station's box comes first.
        h.get_all_by_role_and_label(Role::SpinButton, label)
            .next()
            .unwrap_or_else(|| panic!("{label}"))
            .click();
        h.run();
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        h.run();
        for key in text.chars() {
            h.get_all_by_role(Role::SpinButton)
                .find(|n| n.accesskit_node().is_focused())
                .unwrap_or_else(|| panic!("{label} has focus"))
                .type_text(&key.to_string());
            h.run();
        }
        h.key_press(egui::Key::Enter);
        h.run();
        let d = &h.state().draft;
        let got = if label == "Lon:" { d.my_lon } else { d.my_lat };
        assert_eq!(got, want, "{label}");
    }
}

#[test]
fn options_map_opacity_bare_number_is_a_fraction() {
    // *(preservation)* `ud_Options_Map_Opacity` reads a bare number as the fraction and clamps
    // it: "30" saves 1.0, as before `widgets::percentage_field`.
    let mut dlg = OptionsDlg::new(&Settings::default());
    dlg.tab = OptionsTab::Map;
    let outcomes = Rc::new(RefCell::new(Vec::new()));
    let slot = outcomes.clone();
    let mut h = Harness::builder()
        .with_size(egui::vec2(1366.0, 768.0))
        .build_ui_state(
            move |ui, dlg: &mut OptionsDlg| {
                if let Some(o) = dlg.show(ui.ctx()) {
                    slot.borrow_mut().push(o);
                }
            },
            dlg,
        );
    h.run();
    type_spin(&mut h, "Map Opacity:", "30");
    h.get_by_label("OK").click();
    h.run();
    let outcomes = outcomes.borrow();
    let Some(airscout::ui::options::OptionsOutcome::Ok(d)) = outcomes.first() else {
        panic!("OK refused: {outcomes:?}");
    };
    assert_eq!(d.gui.map_opacity, 1.0);
}

/// `cb_Options_Map_Provider` once the terms are accepted: a click drops the full list down at
/// once, and a pick in it sets the draft (`tab_Options_Map_Enter`, `OptionsDlg.cs:1194-1210`).
#[test]
fn accepted_provider_list_opens_directly() {
    use egui::accesskit::Role;
    let mut s = Settings::default();
    s.gui.map_provider_accepted = true;
    let mut h = dialog_harness(OptionsTab::Map, &s);
    h.get_by(|n| {
        n.role() == Role::ComboBox
            && n.label()
                .is_some_and(|l| l.starts_with("You can select different map provider"))
    })
    .click();
    h.run();
    assert!(!h.state().map_provider_dlg_open(), "no terms once accepted");
    assert!(egui::ComboBox::is_open(
        &h.ctx,
        h.state().map_provider_combo_id()
    ));
    h.get_by_label("OpenTopoMap").click();
    h.run();
    assert_eq!(h.state().draft.gui.map_provider, "OpenTopoMap");
    assert!(h.state().draft.gui.map_provider_accepted);
}

/// The main window size of the shell tests: the MapDlg client plus the menu bar.
const SHELL_SIZE: egui::Vec2 = egui::vec2(1008.0, 754.0);

/// Pick `theme` in the General tab's "Appearance" combo of the open Options dialog.
fn pick_appearance(sh: &mut Shell, theme: &str) {
    use egui::accesskit::Role;
    sh.harness
        .get_by_role_and_label(Role::ComboBox, "Appearance:")
        .click();
    sh.settle();
    sh.harness
        .get_by_role_and_label(Role::Button, theme)
        .click();
    sh.settle();
}

fn click_footer(sh: &mut Shell, button: &str) {
    sh.harness
        .get_by_role_and_label(egui::accesskit::Role::Button, button)
        .click();
    sh.settle();
}

/// The Appearance combo edits the draft: Cancel keeps the stored theme, OK takes it and the
/// window switches to it.
#[test]
fn appearance_combo_applies_on_ok() {
    let mut sh = shell(Settings::default(), SHELL_SIZE);
    sh.open_options(OptionsTab::General);
    // "System", the longest name, fits the combo on one line
    let bounds = sh
        .harness
        .get_by_role_and_label(egui::accesskit::Role::ComboBox, "Appearance:")
        .accesskit_node()
        .raw_bounds()
        .expect("the combo has bounds");
    assert!(bounds.height() <= 21.0, "{bounds:?}");
    pick_appearance(&mut sh, "Dark");
    assert_eq!(
        sh.state().options_dlg.as_ref().map(|d| d.draft.gui.theme),
        Some(Theme::Dark)
    );
    click_footer(&mut sh, "Cancel");
    assert!(sh.state().options_dlg.is_none(), "Cancel closes Options");
    assert_eq!(sh.state().settings.gui.theme, Theme::System);

    sh.open_options(OptionsTab::General);
    pick_appearance(&mut sh, "Light");
    click_footer(&mut sh, "OK");
    assert!(sh.state().options_dlg.is_none(), "OK closes Options");
    assert_eq!(sh.state().settings.gui.theme, Theme::Light);
    assert!(!sh.harness.ctx.global_style().visuals.dark_mode);

    sh.open_options(OptionsTab::General);
    pick_appearance(&mut sh, "Dark");
    click_footer(&mut sh, "OK");
    assert_eq!(sh.state().settings.gui.theme, Theme::Dark);
    assert!(sh.harness.ctx.global_style().visuals.dark_mode);
}

/// A theme set while Options is open is not reverted by OK. The modal Options window blocks the
/// menu bar (D-067), so the test sets the theme through `AppState::set_theme`, the path the menu
/// uses.
#[test]
fn menu_theme_while_options_open_survives_ok() {
    let mut sh = shell(Settings::default(), SHELL_SIZE);
    let path = sh.data_dir.path().join("settings.toml");
    sh.state().settings_path = Some(path.clone());
    sh.open_options(OptionsTab::General);
    sh.state().set_theme(Theme::Light);
    assert_eq!(sh.state().settings.gui.theme, Theme::Light);
    assert_eq!(
        sh.state().options_dlg.as_ref().map(|d| d.draft.gui.theme),
        Some(Theme::Light)
    );
    let text = std::fs::read_to_string(&path).expect("set_theme saved the settings");
    assert!(text.contains("theme = \"Light\""), "{text}");
    sh.settle();
    click_footer(&mut sh, "OK");
    assert!(sh.state().options_dlg.is_none(), "OK closes Options");
    assert_eq!(sh.state().settings.gui.theme, Theme::Light);
}
