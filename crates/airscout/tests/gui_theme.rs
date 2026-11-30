//! The main window in the light and the dark theme: dark mode keeps every text readable, light
//! mode keeps the Designer layout.

mod gui_ref;

use airscout::app::{BottomTab, ControlTab, MapTab, PathEntry};
use airscout::ui::forms::trace::{self, Entry, Kind};
use as_aircraft::{PlaneCategory, PlaneInfo};
use as_geo::maidenhead::{lat_lon_from_loc, PositionInRectangle};
use as_propagation::{PathParams, PropagationPath};
use as_settings::{Settings, Theme, WatchlistItem};
use eframe::egui::{self, Color32};
use gui_ref::contrast::{disabled_rects, low_contrast, LowText};
use gui_ref::fidelity::assert_window;
use gui_ref::shell::{shell, Shell};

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
        // A full decade of heights, so the profile's label spacing crosses the fade band.
        sh.state().settings.planes_max_alt_m = (1_500.0 * 1.1f64.powi(i32::from(step))) as i32;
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
