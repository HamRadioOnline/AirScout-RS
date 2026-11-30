//! The main window in the light and the dark theme: dark mode keeps every text readable, light
//! mode keeps the Designer layout.

mod gui_ref;

use airscout::app::{BottomTab, ControlTab, MapTab};
use airscout::ui::forms::trace::{self, Entry, Kind};
use as_geo::maidenhead::{lat_lon_from_loc, PositionInRectangle};
use as_settings::{Settings, Theme};
use eframe::egui::{self, Color32};
use gui_ref::contrast::{disabled_rects, low_contrast};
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

#[test]
fn main_window_text_is_readable_in_dark_mode() {
    let mut sh = shell(settings(Theme::Dark), MAPDLG_TEST_SIZE);
    sh.settle();
    assert!(sh.harness.ctx.global_style().visuals.dark_mode);
    let base = sh.harness.ctx.global_style().visuals.panel_fill;
    let mut low = Vec::new();
    for tabs in tab_combinations() {
        let t = show_tabs(&mut sh, tabs);
        let mut skip = map_rects(&t);
        skip.extend(disabled_rects(&sh.harness));
        low.extend(
            low_contrast(sh.harness.output(), base, &skip)
                .into_iter()
                .map(|l| (tabs, l)),
        );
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
