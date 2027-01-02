//! The main window and every Options page in the light and the dark theme: dark mode keeps
//! every text readable, light mode keeps the Designer layout.

mod gui_ref;

use airscout::app::{BottomTab, ControlTab, MapTab, PathEntry};
use airscout::services::ServiceEvent;
use airscout::tiles::{take_map_probes, transport_dark, DarkTilesCheck, MapProbe};
use airscout::ui::forms::trace::{self, Entry, Kind};
use airscout::ui::options::OptionsTab;
use airscout::ui::palette::contrast_ratio;
use as_aircraft::{PlaneCategory, PlaneInfo};
use as_geo::maidenhead::{lat_lon_from_loc, PositionInRectangle};
use as_propagation::{PathParams, PropagationPath};
use as_settings::{Secret, Settings, Theme, WatchlistItem};
use eframe::egui::{self, Color32};
use egui_kittest::kittest::{NodeT, Queryable};
use gui_ref::contrast::{disabled_rects, low_contrast, low_contrast_from, LowText};
use gui_ref::fidelity::assert_window;
use gui_ref::options_pages::{assert_page_matches_designer, CAT_ENGINES};
use gui_ref::shell::{shell, tile_server, tile_server_answering, Args, Call, Shell, TileServer};
use std::time::{Duration, Instant};

/// The test window: the reference client is 1008×730, plus the 24 pt menu bar.
const MAPDLG_TEST_SIZE: egui::Vec2 = egui::vec2(1008.0, 754.0);

/// Settings with the theme `theme` and the stations TE1ST/JO50AA and TE2ST/JO60AA.
fn settings(theme: Theme) -> Settings {
    let mut s = Settings::default();
    s.gui.theme = theme;
    let at = |loc| lat_lon_from_loc(loc, PositionInRectangle::MiddleMiddle).expect("locator");
    s.my_call = "TE1ST".into();
    (s.my_lat, s.my_lon) = at("JO50AA");
    s.dx_call = "TE2ST".into();
    (s.dx_lat, s.dx_lon) = at("JO60AA");
    s
}

/// Every combination of the map, bottom and control tabs.
fn tab_combinations() -> Vec<(MapTab, BottomTab, ControlTab)> {
    let mut all = Vec::new();
    for map in [MapTab::Map, MapTab::News] {
        for bottom in [
            BottomTab::Profile,
            BottomTab::Spectrum,
            BottomTab::Analysis,
            BottomTab::Planes,
        ] {
            for control in [ControlTab::Single, ControlTab::Multi, ControlTab::Opt] {
                all.push((map, bottom, control));
            }
        }
    }
    all
}

/// Switch `sh` to the tabs and settle; the trace of the last pass.
fn show_tabs(
    sh: &mut Shell,
    (map, bottom, control): (MapTab, BottomTab, ControlTab),
) -> Vec<Entry> {
    let st = sh.state();
    st.map_tab = map;
    st.bottom_tab = bottom;
    st.control_tab = control;
    sh.settle();
    trace::take(&sh.harness.ctx)
}

/// The map controls of the trace: the main map page and the Spectrum map.
fn map_rects(t: &[Entry]) -> Vec<egui::Rect> {
    t.iter()
        .filter(|e| {
            e.kind == Kind::Container
                && (e.name == "gm_Nearest"
                    || (e.name == "tp_Map" && e.path.contains(&"tc_Map".into())))
        })
        .map(|e| e.rect)
        .collect()
}

/// The dark main window shell with a synthetic TE1ST–TE2ST path over flat terrain, so the
/// path profile chart is drawn; settled.
fn dark_shell() -> Shell {
    let mut sh = shell(settings(Theme::Dark), MAPDLG_TEST_SIZE);
    let st = sh.state();
    let path = PropagationPath::new(
        PathParams {
            lat1: st.settings.my_lat,
            lon1: st.settings.my_lon,
            h1: 100.0,
            lat2: st.settings.dx_lat,
            lon2: st.settings.dx_lon,
            h2: 100.0,
            qrg_ghz: 0.144,
            radius_km: 6371.0 * 1.33,
            f1_clearance: 0.6,
            step_width_m: 1000.0,
            local_obstruction: f64::MIN,
        },
        0.0,
        0.0,
        true,
    );
    let n = path.info_points().expect("path points").len();
    st.paths = vec![PathEntry {
        index: 0,
        call: "TE2ST".into(),
        path,
        terrain: vec![300.0; n],
        my_gain_dbi: 10.0,
        dx_gain_dbi: 10.0,
    }];
    sh.settle();
    assert!(sh.harness.ctx.global_style().visuals.dark_mode);
    sh
}

/// The low-contrast texts of `sh` with the tabs shown, outside the maps and disabled widgets.
fn low_texts(sh: &mut Shell, tabs: (MapTab, BottomTab, ControlTab)) -> Vec<LowText> {
    let base = sh.harness.ctx.global_style().visuals.panel_fill;
    let t = show_tabs(sh, tabs);
    let mut skip = map_rects(&t);
    skip.extend(disabled_rects(&sh.harness));
    low_contrast(sh.harness.output(), base, &skip)
}

/// A synthetic plane with the hex `hex` and the crossing potential `potential`.
fn plane(hex: &str, potential: i32) -> PlaneInfo {
    PlaneInfo {
        hex: hex.into(),
        call: format!("TE{hex}ST"),
        potential,
        int_qrb: 12.0,
        alt_ft: 30_000.0,
        speed_kts: 400.0,
        category: PlaneCategory::Medium,
        model: "A320".into(),
        ..PlaneInfo::default()
    }
}

#[test]
fn main_window_text_is_readable_in_dark_mode() {
    let mut sh = dark_shell();
    let mut low = Vec::new();
    for tabs in tab_combinations() {
        low.extend(low_texts(&mut sh, tabs).into_iter().map(|l| (tabs, l)));
    }
    assert!(low.is_empty(), "{low:#?}");
}

/// The Alarms box is filled while an alarm is active; its title and check box stay readable.
#[test]
fn active_alarm_box_is_readable_in_dark_mode() {
    let mut sh = dark_shell();
    sh.state().tick.alarm = Some(plane("1", 100));
    let tabs = (MapTab::Map, BottomTab::Profile, ControlTab::Opt);
    let low = low_texts(&mut sh, tabs);
    assert!(sh.state().alarm_text().is_some());
    assert!(low.is_empty(), "{low:#?}");
}

/// A selected plane of every potential keeps a readable call in the Planes table.
#[test]
fn selected_planes_are_readable_in_dark_mode() {
    let mut sh = dark_shell();
    let planes = [
        plane("1", 100),
        plane("2", 75),
        plane("3", 50),
        plane("4", 0),
    ];
    let mut low = Vec::new();
    for p in &planes {
        let st = sh.state();
        st.tick.shown = planes.to_vec();
        st.selected = Some(p.hex.clone());
        let tabs = (MapTab::Map, BottomTab::Planes, ControlTab::Single);
        low.extend(
            low_texts(&mut sh, tabs)
                .into_iter()
                .map(|l| (p.potential, l)),
        );
    }
    assert!(low.is_empty(), "{low:#?}");
}

/// egui_plot fades tick labels in as their spacing grows. Over a sweep of window sizes and
/// profile heights some labels would be mid-fade; none may fall below the contrast minimum.
#[test]
fn chart_ticks_are_readable_in_dark_mode_at_every_size() {
    let mut sh = dark_shell();
    let mut low = Vec::new();
    for step in 0..24u16 {
        let size = MAPDLG_TEST_SIZE + egui::vec2(f32::from(step) * 9.0, f32::from(step) * 7.0);
        sh.harness.set_size(size);
        // A full decade of heights, so the label spacing of both profile charts crosses the
        // fade band.
        let scale = 1.1f64.powi(i32::from(step));
        let st = sh.state();
        st.settings.planes_max_alt_m = (15_000.0 * scale) as i32;
        st.paths[0].terrain.fill(300.0 * scale);
        for bottom in [BottomTab::Profile, BottomTab::Spectrum] {
            let tabs = (MapTab::Map, bottom, ControlTab::Single);
            low.extend(
                low_texts(&mut sh, tabs)
                    .into_iter()
                    .map(|l| (step, bottom, l)),
            );
        }
    }
    assert!(low.is_empty(), "{low:#?}");
}

/// One call with two locators: one in range, one out of range on the row tinted by the call's
/// potential. Both rows stay readable for every potential, and so does an untinted row.
#[test]
fn watch_rows_are_readable_in_dark_mode() {
    let mut sh = dark_shell();
    let item = |loc: &str, out_of_range: bool| WatchlistItem {
        call: "TE2ST".into(),
        loc: loc.into(),
        checked: !out_of_range,
        out_of_range,
        ..WatchlistItem::default()
    };
    let mut low = Vec::new();
    for potential in [None, Some(50), Some(75), Some(100)] {
        let st = sh.state();
        st.settings.watchlist.0 = vec![item("JO60AA", false), item("JO61AA", true)];
        st.watch_potential.clear();
        if let Some(p) = potential {
            st.watch_potential.insert("TE2ST".into(), p);
        }
        let tabs = (MapTab::Map, BottomTab::Profile, ControlTab::Multi);
        low.extend(low_texts(&mut sh, tabs).into_iter().map(|l| (potential, l)));
    }
    assert!(low.is_empty(), "{low:#?}");
}

/// A text shape at (10, 10) laid out from `job`.
fn text_shape(job: egui::text::LayoutJob) -> egui::epaint::TextShape {
    let ctx = egui::Context::default();
    ctx.run_ui(Default::default(), |_| {})
        .textures_delta
        .clear();
    let galley = ctx.fonts_mut(|f| f.layout_job(job));
    egui::epaint::TextShape::new(egui::pos2(10.0, 10.0), galley, Color32::PLACEHOLDER)
}

/// A pass that paints `shapes` in order, unclipped.
fn output_of(shapes: Vec<egui::Shape>) -> egui::FullOutput {
    egui::FullOutput {
        shapes: shapes
            .into_iter()
            .map(|shape| egui::epaint::ClippedShape {
                clip_rect: egui::Rect::EVERYTHING,
                shape,
                transform_after_tessellation: egui::emath::TSTransform::IDENTITY,
            })
            .collect(),
        ..Default::default()
    }
}

/// epaint fades the inline background of a text with its glyphs.
#[test]
fn contrast_fades_the_inline_background_with_the_text() {
    let mut job = egui::text::LayoutJob::single_section(
        "TE1ST".into(),
        egui::TextFormat {
            color: Color32::BLACK,
            background: Color32::WHITE,
            ..Default::default()
        },
    );
    job.wrap.max_width = f32::INFINITY;
    let text = text_shape(job).with_opacity_factor(0.6);
    let low = low_contrast(&output_of(vec![text.into()]), Color32::BLACK, &[]);
    assert_eq!(low.len(), 1, "{low:?}");
    assert!((low[0].ratio - 3.81).abs() < 0.05, "{low:?}");
}

/// A rect drawn over a texture is the background: it is blended over the base, and only a
/// text whose last container is the texture is skipped.
#[test]
fn contrast_uses_a_rect_drawn_over_a_texture() {
    let text = text_shape(egui::text::LayoutJob::simple_singleline(
        "TE2ST".into(),
        egui::FontId::default(),
        Color32::from_gray(140),
    ));
    let area = text.visual_bounding_rect().expand(4.0);
    let mut tile = egui::epaint::Mesh::with_texture(egui::TextureId::User(1));
    tile.add_rect_with_uv(
        area,
        egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)),
        Color32::WHITE,
    );
    let veil = egui::Shape::rect_filled(area, 0.0, Color32::from_white_alpha(128));
    let base = Color32::BLACK;
    let over_tile = vec![tile.clone().into(), text.clone().into()];
    assert!(low_contrast(&output_of(over_tile), base, &[]).is_empty());
    let veiled = vec![tile.into(), veil, text.into()];
    let low = low_contrast(&output_of(veiled), base, &[]);
    assert_eq!(low.len(), 1, "{low:?}");
    assert_eq!(low[0].bg, Color32::from_gray(128), "{low:?}");
}

#[test]
fn main_window_keeps_its_designer_layout_in_light_mode() {
    let mut sh = shell(settings(Theme::Light), MAPDLG_TEST_SIZE);
    sh.settle();
    assert!(!sh.harness.ctx.global_style().visuals.dark_mode);
    // Tab headers and bodies share a name, so keep one entry of each kind per path.
    let mut merged: Vec<Entry> = Vec::new();
    for tabs in tab_combinations() {
        for entry in show_tabs(&mut sh, tabs) {
            if !merged
                .iter()
                .any(|p| p.path == entry.path && p.name == entry.name && p.kind == entry.kind)
            {
                merged.push(entry);
            }
        }
    }
    assert_window("MapDlg", &merged);
}

/// The window for the Options tests: the Options reference size.
const OPTIONS_TEST_SIZE: egui::Vec2 = egui::vec2(1366.0, 768.0);

/// The Options window part of a shell trace: the main window is traced first, so the entries
/// from the last top-level `$this` on.
fn options_part(t: &[Entry]) -> Vec<Entry> {
    let start = t
        .iter()
        .rposition(|e| e.path.is_empty() && e.name == "$this")
        .expect("the Options window is traced");
    assert!(start > 0, "the main window is traced before Options");
    t[start..].to_vec()
}

/// A shell with `s` and Options open on `tab`, settled; the trace of the last pass.
fn options_shell(s: Settings, tab: OptionsTab) -> (Shell, Vec<Entry>) {
    let dark = s.gui.theme == Theme::Dark;
    let mut sh = shell(s, OPTIONS_TEST_SIZE);
    sh.open_options(tab);
    sh.settle();
    assert_eq!(sh.harness.ctx.global_style().visuals.dark_mode, dark);
    let t = trace::take(&sh.harness.ctx);
    (sh, t)
}

#[test]
fn every_options_page_is_readable_in_dark_mode() {
    let mut low = Vec::new();
    for tab in OptionsTab::all() {
        low.extend(options_low_texts(tab, |_| {}).into_iter().map(|l| (tab, l)));
    }
    assert!(low.is_empty(), "{low:#?}");
}

/// The low-contrast texts of Options open on `tab` in dark mode with `edit` applied to the
/// settings, outside the maps and disabled widgets.
fn options_low_texts(tab: OptionsTab, edit: impl FnOnce(&mut Settings)) -> Vec<LowText> {
    let mut s = settings(Theme::Dark);
    edit(&mut s);
    let mut sh = shell(s, OPTIONS_TEST_SIZE);
    sh.open_options(tab);
    sh.settle();
    assert!(sh.harness.ctx.global_style().visuals.dark_mode);
    let t = trace::take(&sh.harness.ctx);
    options_low(&sh, &t, sh.harness.output())
}

/// The low-contrast texts of `output`, a pass of `sh` with Options open and trace `t`: the
/// texts of the dialog layer (from the modal backdrop on), outside the map previews of the
/// pages and the disabled widgets. The main window below the dialog is not judged here.
fn options_low(sh: &Shell, t: &[Entry], output: &egui::FullOutput) -> Vec<LowText> {
    let base = sh.harness.ctx.global_style().visuals.panel_fill;
    let window = sh.harness.ctx.content_rect();
    let mut skip = options_previews(t);
    skip.extend(disabled_rects(&sh.harness));
    low_contrast_from(output, base, &skip, |s| is_modal_backdrop(s, window))
}

/// The map previews of the Options pages in trace `t`.
fn options_previews(t: &[Entry]) -> Vec<egui::Rect> {
    options_part(t)
        .iter()
        .filter(|e| e.kind == Kind::Container && e.name.starts_with("gm_"))
        .map(|e| e.rect)
        .collect()
}

/// Whether `shape` is the backdrop of a modal dialog: a translucent rect over the whole
/// window. The dialog layer starts with it.
fn is_modal_backdrop(shape: &egui::Shape, window: egui::Rect) -> bool {
    matches!(shape, egui::Shape::Rect(r) if r.rect == window && r.fill.a() > 0 && r.fill.a() < 255)
}

/// Give the first text of the dialog layer of `output` whose centre lies inside one of `area`
/// and outside all of `outside` the colour `colour`; its text.
fn recolour_dialog_text(
    output: &mut egui::FullOutput,
    window: egui::Rect,
    area: &[egui::Rect],
    outside: &[egui::Rect],
    colour: Color32,
) -> Option<String> {
    fn walk(
        shape: &mut egui::Shape,
        on_dialog: &mut bool,
        pick: &dyn Fn(egui::Pos2) -> bool,
        window: egui::Rect,
        colour: Color32,
    ) -> Option<String> {
        match shape {
            egui::Shape::Vec(v) => v
                .iter_mut()
                .find_map(|s| walk(s, on_dialog, pick, window, colour)),
            s if is_modal_backdrop(s, window) => {
                *on_dialog = true;
                None
            }
            egui::Shape::Text(t)
                if *on_dialog
                    && !t.galley.job.text.trim().is_empty()
                    && pick(t.visual_bounding_rect().center()) =>
            {
                t.override_text_color = Some(colour);
                Some(t.galley.job.text.clone())
            }
            _ => None,
        }
    }
    let pick = |c: egui::Pos2| {
        area.iter().any(|r| r.contains(c)) && !outside.iter().any(|r| r.contains(c))
    };
    let mut on_dialog = false;
    output
        .shapes
        .iter_mut()
        .find_map(|c| walk(&mut c.shape, &mut on_dialog, &pick, window, colour))
}

/// An active Options text over the main map is judged: made unreadable, it is reported.
#[test]
fn options_text_over_the_main_map_is_judged_in_dark_mode() {
    let mut sh = shell(settings(Theme::Dark), OPTIONS_TEST_SIZE);
    sh.open_options(OptionsTab::General);
    sh.settle();
    let t = trace::take(&sh.harness.ctx);
    let maps = map_rects(&t);
    assert!(!maps.is_empty(), "the main map is drawn");
    let window = sh.harness.ctx.content_rect();
    let mut outside = options_previews(&t);
    outside.extend(disabled_rects(&sh.harness));
    let fill = sh.harness.ctx.global_style().visuals.window_fill;
    let faint = fill.lerp_to_gamma(Color32::WHITE, 0.05);
    let mut output = sh.harness.output().clone();
    let text = recolour_dialog_text(&mut output, window, &maps, &outside, faint)
        .expect("an active Options text lies over the main map");
    let low = options_low(&sh, &t, &output);
    assert!(
        low.iter().any(|l| l.text.trim() == text.trim()),
        "{text:?} not reported: {low:#?}"
    );
}

/// Texts the pages draw only in some states: invalid station entries and their messages, and
/// the rigctld rows of an active CAT.
#[test]
fn options_page_states_are_readable_in_dark_mode() {
    let mut low = Vec::new();
    let invalid = |s: &mut Settings| {
        s.my_call = "TE1ST!".into();
        s.dx_call = "TE2ST!".into();
    };
    low.extend(options_low_texts(OptionsTab::Stations, invalid));
    let rigctld = |s: &mut Settings| {
        s.cat.activate = true;
        s.cat.engine = as_settings::CatEngine::Rigctld;
    };
    low.extend(options_low_texts(OptionsTab::Cat, rigctld));
    assert!(low.is_empty(), "{low:#?}");
}

/// The strokes of the filled rects of `shapes` (nested ones included) whose fill is `fill`.
fn strokes_around(shapes: &[egui::epaint::ClippedShape], fill: Color32) -> Vec<egui::Stroke> {
    fn walk(shape: &egui::Shape, fill: Color32, out: &mut Vec<egui::Stroke>) {
        match shape {
            egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, fill, out)),
            egui::Shape::Rect(r) if r.fill == fill && r.stroke.width > 0.0 => out.push(r.stroke),
            _ => {}
        }
    }
    let mut out = Vec::new();
    shapes.iter().for_each(|c| walk(&c.shape, fill, &mut out));
    out
}

/// The open Gauge ForeColor list keeps its texts readable, and the border of the black swatch
/// stands out from the popup (WCAG 1.4.11: 3:1 for a graphical object).
#[test]
fn gauge_colour_list_is_readable_in_dark_mode() {
    let mut sh = shell(settings(Theme::Dark), OPTIONS_TEST_SIZE);
    sh.open_options(OptionsTab::Map);
    sh.harness
        .get_by_role_and_label(egui::accesskit::Role::ComboBox, "Gauge ForeColor:")
        .click();
    sh.settle();
    sh.harness.get_by_label("Color [Black]");
    let first = sh.harness.get_by_label("Color [ActiveBorder]").rect();
    let visuals = sh.harness.ctx.global_style().visuals.clone();
    let t = trace::take(&sh.harness.ctx);
    // The list is drawn above the dialog backdrop, so its texts are judged.
    let window = sh.harness.ctx.content_rect();
    let mut probe = sh.harness.output().clone();
    assert!(recolour_dialog_text(&mut probe, window, &[first], &[], Color32::BLACK).is_some());
    let low = options_low(&sh, &t, sh.harness.output());
    assert!(low.is_empty(), "{low:#?}");
    let strokes = strokes_around(&sh.harness.output().shapes, Color32::BLACK);
    assert!(!strokes.is_empty(), "the black swatch is drawn");
    for stroke in strokes {
        let ratio = contrast_ratio(stroke.color, visuals.window_fill);
        assert!(ratio >= 3.0, "{stroke:?}: {ratio:.2}");
    }
}

/// A change to the settings before a shell opens.
type Edit = Box<dyn Fn(&mut Settings)>;

/// The settings edits the page tests of `gui_optionsdlg.rs` trace a page with for its
/// Designer checks; none for the pages they trace as opened.
fn designer_edits(tab: OptionsTab) -> Vec<Edit> {
    match tab {
        OptionsTab::Track => vec![Box::new(|s: &mut Settings| {
            s.track.activate = true;
            s.cat.activate = true;
        })],
        OptionsTab::Cat => CAT_ENGINES
            .into_iter()
            .map(|engine| {
                Box::new(move |s: &mut Settings| {
                    s.cat.activate = true;
                    s.cat.engine = engine;
                }) as Edit
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// Each page in light mode passes its own Designer checks on its own trace, before any merge;
/// then the pages as opened together match the whole-window reference.
#[test]
fn every_options_page_keeps_its_layout_in_light_mode() {
    let mut merged: Vec<Entry> = Vec::new();
    for tab in OptionsTab::all() {
        let (_, t) = options_shell(settings(Theme::Light), tab);
        let page = options_part(&t);
        let edits = designer_edits(tab);
        if edits.is_empty() {
            assert_page_matches_designer(tab, &page);
        }
        for edit in edits {
            let mut s = settings(Theme::Light);
            edit(&mut s);
            let (_, t) = options_shell(s, tab);
            assert_page_matches_designer(tab, &options_part(&t));
        }
        for entry in page {
            if !merged
                .iter()
                .any(|p| p.path == entry.path && p.name == entry.name && p.kind == entry.kind)
            {
                merged.push(entry);
            }
        }
    }
    assert_window("OptionsDlg", &merged);
}

/// A shell with `s` whose chosen provider is `chosen` on localhost. Transport Dark stays the
/// real provider, but its tile requests go to `dark` on localhost
/// ([`airscout::tiles::TilePolicy::set_dark_request_url`]), so tests never reach Thunderforest.
/// With `download` the maps may download into the shell's tile cache.
fn map_shell(s: Settings, chosen: &TileServer, dark: &TileServer, download: bool) -> Shell {
    // As `main` does before the first HTTP client.
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();
    let mut sh = shell(s, OPTIONS_TEST_SIZE);
    let dir = airscout::tiles::tiles_cache_dir(sh.data_dir.path());
    let policy = &sh.state().tile_policy;
    policy.set_provider_override(Some(chosen.provider()));
    policy.set_dark_request_url(Some(dark.url.clone()));
    policy.set_http_cache(download.then_some(dir));
    sh
}

/// The map probes of one pass of every map: the main map with the Spectrum map below it, then
/// Options open on the General tab with its coverage map.
fn every_map_probe(sh: &mut Shell) -> Vec<MapProbe> {
    let st = sh.state();
    st.map_tab = MapTab::Map;
    st.bottom_tab = BottomTab::Spectrum;
    sh.settle();
    take_map_probes(&sh.harness.ctx);
    sh.harness.step();
    let mut probes = take_map_probes(&sh.harness.ctx);
    sh.open_options(OptionsTab::General);
    take_map_probes(&sh.harness.ctx);
    sh.harness.step();
    probes.extend(take_map_probes(&sh.harness.ctx));
    for name in ["gm_Main", "gm_Nearest", "gm_Options_Coverage"] {
        assert!(probes.iter().any(|p| p.name == name), "{name}: {probes:?}");
    }
    probes
}

/// The probes of `probes` that differ from `url`, `darkened` and `cached_only`.
fn other_probes(
    probes: &[MapProbe],
    url: &str,
    darkened: bool,
    cached_only: bool,
) -> Vec<MapProbe> {
    probes
        .iter()
        .filter(|p| p.url != url || p.darkened != darkened || p.cached_only != cached_only)
        .cloned()
        .collect()
}

/// Dark settings with the dark map on and the user's key "TE1STKEY".
fn dark_with_key() -> Settings {
    let mut s = settings(Theme::Dark);
    s.gui.map_dark = true;
    s.gui.thunderforest_api_key = Secret::from("TE1STKEY");
    s
}

/// The key checks the services were asked for so far.
fn key_checks(sh: &Shell) -> Vec<Call> {
    sh.calls.borrow().named("check_dark_tiles")
}

/// Answer the last key check with `result`, as the services would, and settle.
fn answer_key_check(sh: &mut Shell, result: DarkTilesCheck) {
    let key_id = key_checks(sh)
        .last()
        .and_then(|c| c.id)
        .expect("a key check was asked for");
    sh.events
        .send(ServiceEvent::DarkTilesChecked { key_id, result })
        .expect("the shell holds the receiver");
    sh.settle();
}

/// With a key and downloads allowed every dark map draws the real Transport Dark, not darkened,
/// once the key check said Ok: the probe keeps the `{apikey}` template and never the key. The
/// store has no Transport Dark tiles, so they load over HTTP; the requests go to the localhost
/// stand-in only.
#[test]
fn dark_maps_probe_transport_dark_with_a_key() {
    let (chosen, dark) = (tile_server(), tile_server());
    let mut sh = map_shell(dark_with_key(), &chosen, &dark, true);
    sh.settle();
    answer_key_check(&mut sh, DarkTilesCheck::Ok);
    let probes = every_map_probe(&mut sh);
    let template = "https://tile.thunderforest.com/transport-dark/{z}/{x}/{y}.png?apikey={apikey}";
    assert_eq!(transport_dark(&Secret::from("TE1STKEY")).url, template);
    let other = other_probes(&probes, template, false, false);
    assert!(other.is_empty(), "{other:#?}");
    assert!(probes.iter().all(|p| !p.url.contains("TE1STKEY")));
    let until = Instant::now() + Duration::from_secs(5);
    while dark.hits() == 0 && Instant::now() < until {
        sh.harness.step();
        std::thread::sleep(Duration::from_millis(10));
    }
    // The chosen tiles may have loaded too: they are drawn darkened until the check says Ok.
    assert!(dark.hits() > 0, "Transport Dark tiles load over HTTP");
}

/// Dark mode with a key asks for one key check (Transport Dark tile 0/0/0, from the localhost
/// stand-in) and draws darkened tiles until it says Ok; then Transport Dark, with no second
/// check.
#[test]
fn dark_mode_requests_one_key_check_and_draws_darkened_until_ok() {
    let (chosen, dark) = (tile_server(), tile_server());
    let mut sh = map_shell(dark_with_key(), &chosen, &dark, true);
    let st = sh.state();
    st.map_tab = MapTab::Map;
    st.bottom_tab = BottomTab::Spectrum;
    sh.settle();
    take_map_probes(&sh.harness.ctx);
    sh.harness.step();
    let probes = take_map_probes(&sh.harness.ctx);
    assert!(probes.iter().any(|p| p.name == "gm_Main"), "{probes:?}");
    let other = other_probes(&probes, &chosen.url, true, false);
    assert!(other.is_empty(), "{other:#?}");
    // Before a verdict the cached Transport Dark tiles come first (Ruling A).
    assert!(probes.iter().all(|p| p.cached_dark), "{probes:#?}");
    let checks = key_checks(&sh);
    assert_eq!(checks.len(), 1, "{checks:?}");
    assert!(checks[0].is_network());
    match &checks[0].args {
        Args::Url(url) => assert_eq!(url, &dark.url),
        other => panic!("{other:?}"),
    }
    answer_key_check(&mut sh, DarkTilesCheck::Ok);
    let probes = every_map_probe(&mut sh);
    let template = transport_dark(&Secret::from("TE1STKEY")).url;
    let other = other_probes(&probes, &template, false, false);
    assert!(other.is_empty(), "{other:#?}");
    assert_eq!(key_checks(&sh).len(), 1);
}

/// A refused key falls back to darkened tiles for the session.
#[test]
fn refused_key_check_keeps_the_dark_maps_darkened() {
    let (chosen, dark) = (tile_server(), tile_server());
    let mut sh = map_shell(dark_with_key(), &chosen, &dark, true);
    sh.settle();
    answer_key_check(&mut sh, DarkTilesCheck::Refused);
    let probes = every_map_probe(&mut sh);
    let other = other_probes(&probes, &chosen.url, true, false);
    assert!(other.is_empty(), "{other:#?}");
    assert!(probes.iter().all(|p| !p.cached_dark), "{probes:#?}");
    assert_eq!(key_checks(&sh).len(), 1);
}

/// Review (Ruling C): refuse the built-in key, check a personal key, clear it: the built-in key
/// is not checked again in the session and the maps stay darkened.
#[test]
fn refused_builtin_key_is_not_checked_again_after_a_personal_key() {
    let (chosen, dark) = (tile_server(), tile_server());
    let mut s = dark_with_key();
    s.gui.thunderforest_api_key = Secret::default();
    let mut sh = map_shell(s, &chosen, &dark, true);
    sh.state()
        .tile_policy
        .set_builtin_key(Some(Secret::from("BUILTIN")));
    sh.settle();
    assert_eq!(key_checks(&sh).len(), 1);
    answer_key_check(&mut sh, DarkTilesCheck::Refused);
    sh.state().settings.gui.thunderforest_api_key = Secret::from("TE1STKEY");
    sh.settle();
    assert_eq!(key_checks(&sh).len(), 2);
    answer_key_check(&mut sh, DarkTilesCheck::Ok);
    sh.state().settings.gui.thunderforest_api_key = Secret::default();
    for _ in 0..3 {
        sh.settle();
    }
    let probes = every_map_probe(&mut sh);
    let other = other_probes(&probes, &chosen.url, true, false);
    assert!(other.is_empty(), "{other:#?}");
    assert_eq!(key_checks(&sh).len(), 2);
}

/// Review Important 2 (Ruling A): Thunderforest accepts the key check, then refuses the tiles
/// (403). Every dark map falls back to darkened tiles, the status tells it once and the key is
/// not checked again.
#[test]
fn a_refused_tile_after_an_ok_check_darkens_every_map() {
    let (chosen, dark) = (tile_server(), tile_server_answering("403 Forbidden"));
    let mut sh = map_shell(dark_with_key(), &chosen, &dark, true);
    let st = sh.state();
    st.map_tab = MapTab::Map;
    st.bottom_tab = BottomTab::Spectrum;
    sh.settle();
    // The pass that takes the Ok draws Transport Dark on the main map; a refused tile may
    // darken the maps drawn after it in the same pass (the worker refuses the key at once).
    let key_id = key_checks(&sh)
        .last()
        .and_then(|c| c.id)
        .expect("a key check was asked for");
    sh.events
        .send(ServiceEvent::DarkTilesChecked {
            key_id,
            result: DarkTilesCheck::Ok,
        })
        .expect("the shell holds the receiver");
    take_map_probes(&sh.harness.ctx);
    sh.harness.step();
    let probes = take_map_probes(&sh.harness.ctx);
    for name in ["gm_Main", "gm_Nearest"] {
        assert!(probes.iter().any(|p| p.name == name), "{name}: {probes:?}");
    }
    let template = transport_dark(&Secret::from("TE1STKEY")).url;
    let main: Vec<_> = probes
        .iter()
        .filter(|p| p.name == "gm_Main")
        .cloned()
        .collect();
    let other = other_probes(&main, &template, false, false);
    assert!(other.is_empty(), "{other:#?}");
    let other: Vec<_> = other_probes(&probes, &template, false, false)
        .into_iter()
        .filter(|p| p.url != chosen.url || !p.darkened || p.cached_only)
        .collect();
    assert!(other.is_empty(), "{other:#?}");
    let until = Instant::now() + Duration::from_secs(5);
    while dark.hits() == 0 && Instant::now() < until {
        sh.harness.step();
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(dark.hits() > 0, "Transport Dark tiles load over HTTP");
    // The refusal reaches the policy and the status; then every map is darkened.
    let until = Instant::now() + Duration::from_secs(5);
    while !sh.state().status.starts_with("Thunderforest") && Instant::now() < until {
        sh.settle();
        std::thread::sleep(Duration::from_millis(10));
    }
    let probes = every_map_probe(&mut sh);
    let other = other_probes(&probes, &chosen.url, true, false);
    assert!(other.is_empty(), "{other:#?}");
    assert!(probes.iter().all(|p| !p.cached_dark), "{probes:#?}");
    let status = sh.state().status.clone();
    assert!(status.starts_with("Thunderforest"), "{status}");
    assert!(!status.contains("TE1STKEY"), "{status}");
    assert_eq!(key_checks(&sh).len(), 1);
    // No more Transport Dark requests once the maps are darkened.
    let hits = dark.hits();
    for _ in 0..5 {
        sh.settle();
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(dark.hits(), hits);
}

/// No key check in light mode, with the box off, without a key or while the maps may not
/// download: no dark map can show Transport Dark then.
#[test]
fn no_key_check_in_light_mode_or_with_the_box_off() {
    let mut light = dark_with_key();
    light.gui.theme = Theme::Light;
    let mut off = dark_with_key();
    off.gui.map_dark = false;
    let mut no_key = dark_with_key();
    no_key.gui.thunderforest_api_key = Secret::default();
    let cases = [
        ("light", light, true),
        ("box off", off, true),
        ("no key", no_key, true),
        ("cache only", dark_with_key(), false),
    ];
    for (at, s, download) in cases {
        let (chosen, dark) = (tile_server(), tile_server());
        let mut sh = map_shell(s, &chosen, &dark, download);
        every_map_probe(&mut sh);
        assert!(key_checks(&sh).is_empty(), "{at}");
    }
}

/// Review: the key check runs only while a dark map is drawn, not for a dark window that shows
/// Latest News and the path profile.
#[test]
fn no_key_check_without_a_drawn_dark_map() {
    let (chosen, dark) = (tile_server(), tile_server());
    let mut sh = map_shell(dark_with_key(), &chosen, &dark, true);
    let st = sh.state();
    st.map_tab = MapTab::News;
    st.bottom_tab = BottomTab::Profile;
    for _ in 0..3 {
        sh.settle();
    }
    assert!(key_checks(&sh).is_empty(), "{:?}", key_checks(&sh));
    sh.state().map_tab = MapTab::Map;
    sh.settle();
    assert_eq!(key_checks(&sh).len(), 1);
}

/// Review: the first-run wizard maps check the key too (without the deferred events) and draw
/// Transport Dark after an Ok.
#[test]
fn wizard_dark_maps_check_the_key_and_draw_transport_dark() {
    use airscout::ui::dialogs::wizard::{WizardPage, WizardState};
    let (chosen, dark) = (tile_server(), tile_server());
    let s = dark_with_key();
    let mut sh = map_shell(s.clone(), &chosen, &dark, true);
    let mut w = WizardState::new(&s);
    w.page = WizardPage::Coverage;
    sh.state().wizard = Some(w);
    sh.settle();
    let checks = key_checks(&sh);
    assert_eq!(checks.len(), 1, "{checks:?}");
    let coverage = |sh: &mut Shell| {
        take_map_probes(&sh.harness.ctx);
        sh.harness.step();
        take_map_probes(&sh.harness.ctx)
            .into_iter()
            .filter(|p| p.name == "gm_Coverage")
            .collect::<Vec<_>>()
    };
    let probes = coverage(&mut sh);
    assert!(
        !probes.is_empty() && probes.iter().all(|p| p.url == chosen.url && p.darkened),
        "{probes:?}"
    );
    answer_key_check(&mut sh, DarkTilesCheck::Ok);
    assert_eq!(sh.state().deferred_len(), 0, "the answer is not kept");
    let template = transport_dark(&Secret::from("TE1STKEY")).url;
    let probes = coverage(&mut sh);
    assert!(
        !probes.is_empty() && probes.iter().all(|p| p.url == template && !p.darkened),
        "{probes:?}"
    );
    assert_eq!(key_checks(&sh).len(), 1);
}

/// Review: a failed check leaves the status line alone, an answer for an older key (here one
/// that arrives before the next pass syncs the new key) shows nothing, and only a refusal of
/// the key in effect shows one short text without the key.
#[test]
fn key_check_answers_leave_the_status_line_but_for_a_refusal() {
    let (chosen, dark) = (tile_server(), tile_server());
    let mut sh = map_shell(dark_with_key(), &chosen, &dark, true);
    sh.settle();
    let first = key_checks(&sh);
    assert_eq!(first.len(), 1);
    let status = "TE1ST status".to_owned();
    sh.state().status = status.clone();
    // Options OK replaced the key while the check of the old one runs.
    sh.state().settings.gui.thunderforest_api_key = Secret::from("TE2STKEY");
    sh.events
        .send(ServiceEvent::DarkTilesChecked {
            key_id: first[0].id.expect("a key id"),
            result: DarkTilesCheck::Refused,
        })
        .expect("the shell holds the receiver");
    sh.settle();
    assert_eq!(sh.state().status, status);
    // Only now the new key is checked.
    let checks = key_checks(&sh);
    assert_eq!(checks.len(), 2, "{checks:?}");
    assert_ne!(checks[1].id, first[0].id);
    answer_key_check(&mut sh, DarkTilesCheck::Failed);
    assert_eq!(sh.state().status, status);
    // A refusal of the key in effect shows once.
    sh.state().settings.gui.thunderforest_api_key = Secret::from("TE3STKEY");
    sh.settle();
    assert_eq!(key_checks(&sh).len(), 3);
    answer_key_check(&mut sh, DarkTilesCheck::Refused);
    let refused = sh.state().status.clone();
    assert_ne!(refused, status);
    assert!(refused.starts_with("Thunderforest"), "{refused}");
    assert!(!refused.contains("TE3STKEY"), "{refused}");
    let probes = every_map_probe(&mut sh);
    let other = other_probes(&probes, &chosen.url, true, false);
    assert!(other.is_empty(), "{other:#?}");
    assert_eq!(key_checks(&sh).len(), 3);
    // Ruling C: the first key, refused by the late answer, is not checked again once back in
    // effect; its maps stay darkened.
    sh.state().settings.gui.thunderforest_api_key = Secret::from("TE1STKEY");
    sh.settle();
    take_map_probes(&sh.harness.ctx);
    sh.harness.step();
    let probes = take_map_probes(&sh.harness.ctx);
    assert!(probes.iter().any(|p| p.name == "gm_Main"), "{probes:?}");
    let other = other_probes(&probes, &chosen.url, true, false);
    assert!(other.is_empty(), "{other:#?}");
    assert_eq!(key_checks(&sh).len(), 3);
}

/// Review: after a refused key, a replacement key that Thunderforest accepts clears the refusal
/// text, so the status line does not claim darkened tiles while Transport Dark is drawn.
#[test]
fn accepted_replacement_key_clears_the_refusal_status() {
    let (chosen, dark) = (tile_server(), tile_server());
    let mut sh = map_shell(dark_with_key(), &chosen, &dark, true);
    sh.settle();
    answer_key_check(&mut sh, DarkTilesCheck::Refused);
    assert!(sh.state().status.starts_with("Thunderforest"));
    sh.state().settings.gui.thunderforest_api_key = Secret::from("TE2STKEY");
    sh.settle();
    answer_key_check(&mut sh, DarkTilesCheck::Ok);
    assert!(
        !sh.state().status.starts_with("Thunderforest"),
        "{}",
        sh.state().status
    );
}

/// Without a key the dark maps darken the chosen provider's tiles.
#[test]
fn dark_maps_probe_darkened_tiles_without_a_key() {
    let (chosen, dark) = (tile_server(), tile_server());
    let mut s = dark_with_key();
    s.gui.thunderforest_api_key = Secret::default();
    let mut sh = map_shell(s, &chosen, &dark, true);
    let probes = every_map_probe(&mut sh);
    let other = other_probes(&probes, &chosen.url, true, false);
    assert!(other.is_empty(), "{other:#?}");
    assert_eq!(dark.hits(), 0);
}

/// In light mode, or with the box off, the maps draw the chosen tiles as they are.
#[test]
fn light_or_box_off_probes_the_chosen_tiles() {
    let mut light = dark_with_key();
    light.gui.theme = Theme::Light;
    let mut off = dark_with_key();
    off.gui.map_dark = false;
    for (at, s) in [("light", light), ("box off", off)] {
        let (chosen, dark) = (tile_server(), tile_server());
        let mut sh = map_shell(s, &chosen, &dark, true);
        let probes = every_map_probe(&mut sh);
        let other = other_probes(&probes, &chosen.url, false, false);
        assert!(other.is_empty(), "{at}: {other:#?}");
        assert_eq!(dark.hits(), 0, "{at}");
    }
}

/// Review Focus 3: without an HTTP cache the maps are cache-only, so a key does not give a
/// Transport Dark layer that could only stay blank; they darken the chosen provider's stored
/// tiles.
#[test]
fn cache_only_dark_maps_are_darkened() {
    let (chosen, dark) = (tile_server(), tile_server());
    let mut sh = map_shell(dark_with_key(), &chosen, &dark, false);
    let probes = every_map_probe(&mut sh);
    let other = other_probes(&probes, &chosen.url, true, true);
    assert!(other.is_empty(), "{other:#?}");
    assert_eq!(dark.hits() + chosen.hits(), 0);
}

/// "Dark map in dark mode" edits the draft: Cancel keeps the stored value, OK takes it and the
/// dark maps draw the chosen tiles as they are.
#[test]
fn dark_map_check_box_applies_on_ok() {
    use egui::accesskit::{Role, Toggled};
    let (chosen, dark) = (tile_server(), tile_server());
    let mut sh = map_shell(dark_with_key(), &chosen, &dark, false);
    let click = |sh: &mut Shell, name: &str| {
        sh.harness.get_by_role_and_label(Role::Button, name).click();
        sh.settle();
    };
    sh.open_options(OptionsTab::Map);
    // The Rust-only rows lie below the Designer page: scroll there first.
    let toggle = |sh: &mut Shell| {
        let label = "Dark map in dark mode";
        sh.harness
            .get_by_role_and_label(Role::CheckBox, label)
            .scroll_to_me();
        sh.settle();
        sh.harness
            .get_by_role_and_label(Role::CheckBox, label)
            .click();
        sh.settle();
    };
    let toggled = |sh: &Shell| {
        sh.harness
            .get_by_role_and_label(Role::CheckBox, "Dark map in dark mode")
            .accesskit_node()
            .toggled()
    };
    assert_eq!(toggled(&sh), Some(Toggled::True));
    toggle(&mut sh);
    assert_eq!(toggled(&sh), Some(Toggled::False));
    assert_eq!(
        sh.state()
            .options_dlg
            .as_ref()
            .map(|d| d.draft.gui.map_dark),
        Some(false)
    );
    click(&mut sh, "Cancel");
    assert!(sh.state().options_dlg.is_none(), "Cancel closes Options");
    assert!(sh.state().settings.gui.map_dark);

    sh.open_options(OptionsTab::Map);
    toggle(&mut sh);
    click(&mut sh, "OK");
    assert!(sh.state().options_dlg.is_none(), "OK closes Options");
    assert!(!sh.state().settings.gui.map_dark);
    let probes = every_map_probe(&mut sh);
    let other = other_probes(&probes, &chosen.url, false, true);
    assert!(other.is_empty(), "{other:#?}");
}
