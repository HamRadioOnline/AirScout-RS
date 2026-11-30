//! The main window in the light and the dark theme: dark mode keeps every text readable, light
//! mode keeps the Designer layout.

mod gui_ref;

use airscout::app::{BottomTab, ControlTab, MapTab};
use airscout::ui::forms::trace::{self, Entry, Kind};
use as_geo::maidenhead::{lat_lon_from_loc, PositionInRectangle};
use as_settings::{Settings, Theme};
use eframe::egui;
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
