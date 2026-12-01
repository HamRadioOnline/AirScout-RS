//! Light and dark values of every fixed UI colour.
//!
//! Each semantic colour is a [`Pair`]. The light value is the exact WinForms colour the port
//! used before themes, so light mode does not change. Neutral dark values come from egui's dark
//! `Visuals`; signal colours are darker, less saturated variants with light text on them.
//!
//! Signal colours drawn over the map tiles (tracks, planes, markers, the area rectangle,
//! coverage) are map content and stay out of the palette. The app's own text and ink on the
//! map (`MAP_*`: scale bars, the locator grid, elevation labels, the tracking readout) are in
//! it: the basemap is dark in the dark theme.

use crate::background::LedState;
use crate::style::PlaneColor;
use eframe::egui::{self, Color32, Rangef};
use egui_plot::{Axis, AxisHints};

/// One semantic colour in the light and in the dark theme.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pair {
    pub light: Color32,
    pub dark: Color32,
}

impl Pair {
    /// The value for the dark (`true`) or the light theme.
    pub const fn get(&self, dark: bool) -> Color32 {
        if dark {
            self.dark
        } else {
            self.light
        }
    }

    /// The value for the theme `ui` draws in.
    pub fn of(&self, ui: &egui::Ui) -> Color32 {
        self.get(ui.visuals().dark_mode)
    }
}

const fn pair(light: Color32, dark: Color32) -> Pair {
    Pair { light, dark }
}

const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied_const(r, g, b, a)
}

const fn gray(l: u8) -> Color32 {
    Color32::from_gray(l)
}

/// A text box (`FloralWhite`); dark: egui's `extreme_bg_color`.
pub const FIELD_BG: Pair = pair(rgb(255, 250, 240), gray(10));
/// Text in a text box; dark: egui's `text_color()`.
pub const FIELD_TEXT: Pair = pair(Color32::BLACK, gray(140));
/// A precise locator (`PaleGreen`).
pub const VALID_BG: Pair = pair(rgb(152, 251, 152), rgb(0x24, 0x4a, 0x24));
pub const VALID_TEXT: Pair = pair(Color32::BLACK, rgb(0xc9, 0xf2, 0xc9));
/// An invalid entry or an error (`Red`).
pub const INVALID_BG: Pair = pair(Color32::RED, rgb(0x5a, 0x20, 0x20));
pub const INVALID_TEXT: Pair = pair(Color32::WHITE, rgb(0xff, 0xd0, 0xd0));
/// The UTC box with online time (`LightSalmon`).
pub const UTC_BG: Pair = pair(rgb(255, 160, 122), rgb(0x6e, 0x2f, 0x24));
pub const UTC_TEXT: Pair = pair(Color32::BLACK, rgb(0xff, 0xd8, 0xcc));
/// An alarm, and the UTC box with offline time (`Plum`).
pub const ALARM_BG: Pair = pair(rgb(221, 160, 221), rgb(0x4f, 0x2a, 0x4f));
pub const ALARM_TEXT: Pair = pair(Color32::BLACK, rgb(0xf5, 0xd5, 0xf5));
/// The status strip's "Settings not loaded" text.
pub const SETTINGS_ERROR_TEXT: Pair = pair(Color32::LIGHT_RED, Color32::LIGHT_RED);
/// TRK, ROT and CAT while running (`DarkGreen`).
pub const SIGNAL_OK_BG: Pair = pair(rgb(0, 100, 0), rgb(0x1e, 0x4a, 0x1e));
pub const SIGNAL_OK_TEXT: Pair = pair(Color32::WHITE, rgb(0xd0, 0xf0, 0xd0));
/// CAT offline (`DarkOrange`).
pub const SIGNAL_WARN_BG: Pair = pair(rgb(255, 140, 0), rgb(0x6b, 0x3f, 0x00));
pub const SIGNAL_WARN_TEXT: Pair = pair(Color32::WHITE, rgb(0xff, 0xe0, 0xb8));
/// TRK, ROT and CAT errors: yellow on [`INVALID_BG`].
pub const SIGNAL_ERROR_TEXT: Pair = pair(rgb(255, 255, 0), rgb(0xff, 0xf0, 0xa0));
/// TRK, ROT and CAT when off (`Control`); dark: egui's `panel_fill`.
pub const STATUS_IDLE_BG: Pair = pair(rgb(240, 240, 240), gray(27));
pub const STATUS_IDLE_TEXT: Pair = pair(rgb(169, 169, 169), gray(140));
/// TRK and ROT when stopped (`DarkGray`).
pub const STATUS_STOPPED_BG: Pair = pair(rgb(169, 169, 169), gray(70));
pub const STATUS_STOPPED_TEXT: Pair = pair(rgb(240, 240, 240), gray(230));
/// The database LEDs ([`led`]).
pub const LED_ERROR: Pair = pair(rgb(255, 0, 0), rgb(200, 60, 60));
pub const LED_OK: Pair = pair(rgb(0, 128, 0), rgb(60, 150, 60));
pub const LED_COMPLETE: Pair = pair(rgb(0, 0, 255), rgb(80, 110, 220));
pub const LED_UPDATING: Pair = pair(rgb(255, 215, 0), rgb(210, 180, 50));
pub const LED_EMPTY: Pair = pair(Color32::BLACK, gray(90));
pub const LED_UNKNOWN: Pair = pair(rgb(221, 160, 221), rgb(170, 120, 170));
/// The Analysis ON button when usable (`YellowGreen`).
pub const ON_BG: Pair = pair(rgb(154, 205, 50), rgb(0x2e, 0x4a, 0x12));
/// The Analysis OFF button when usable (`LightCoral`).
pub const OFF_BG: Pair = pair(rgb(240, 128, 128), rgb(0x5a, 0x26, 0x26));
/// The Analysis ON or OFF button when not usable (`Gray`).
pub const ONOFF_DISABLED_BG: Pair = pair(rgb(128, 128, 128), gray(45));
/// The report ticks under the Analysis time slider.
pub const MARKER_TICK: Pair = pair(Color32::DARK_BLUE, Color32::LIGHT_BLUE);
/// Path profile chart: terrain, minimum heights, line of sight and planes.
pub const CHART_TERRAIN: Pair = pair(rgb(139, 90, 43), rgb(166, 116, 66));
pub const CHART_MIN_H: Pair = pair(rgb(255, 0, 255), rgb(255, 0, 255));
pub const CHART_MIN_H1: Pair = pair(Color32::RED, rgb(255, 90, 90));
pub const CHART_MIN_H2: Pair = pair(rgb(255, 215, 0), rgb(255, 215, 0));
pub const CHART_MAX_H: Pair = pair(rgb(0, 0, 139), rgb(120, 150, 255));
pub const CHART_LOS: Pair = pair(Color32::BLACK, gray(220));
pub const CHART_PLANE_LO: Pair = pair(rgb(128, 128, 128), gray(160));
pub const CHART_PLANE_HI: Pair = pair(rgb(255, 0, 255), rgb(255, 0, 255));
/// Spectrum chart: the level line and the recording bands.
pub const CHART_LEVEL: Pair = pair(rgb(218, 165, 32), rgb(218, 165, 32));
pub const CHART_RECORDING: Pair = pair(rgb(255, 0, 255), rgb(255, 0, 255));
/// Plot tick labels ([`chart_axis`]); the light value is egui's light text colour.
pub const CHART_TICK: Pair = pair(gray(80), gray(215));
/// Watch list rows by the best plane potential ([`crate::ui::multi::watch_row_color`]).
pub const WATCH_ORANGE: Pair = pair(rgb(255, 165, 0), rgb(0x6b, 0x4a, 0x10));
pub const WATCH_RED: Pair = pair(rgb(255, 0, 0), rgb(0x5a, 0x20, 0x20));
pub const WATCH_MAGENTA: Pair = pair(rgb(255, 0, 255), rgb(0x5a, 0x20, 0x5a));
/// Text on a coloured watch list row.
pub const WATCH_TEXT: Pair = pair(Color32::BLACK, gray(235));
/// Text of a watch list row out of range.
pub const WATCH_OUT_TEXT: Pair = pair(Color32::GRAY, gray(135));
/// Text of a watch list row out of range on a coloured row. Light as [`WATCH_OUT_TEXT`]; dark
/// dimmer than [`WATCH_TEXT`] but readable on every row colour.
pub const WATCH_OUT_ON_FILL_TEXT: Pair = pair(Color32::GRAY, gray(200));
/// Planes table text by potential ([`plane_text`]); the light values are [`crate::style::rgb`].
pub const PLANE_MAGENTA_TEXT: Pair = pair(rgb(255, 0, 255), rgb(255, 110, 255));
pub const PLANE_RED_TEXT: Pair = pair(rgb(255, 0, 0), rgb(255, 100, 100));
pub const PLANE_ORANGE_TEXT: Pair = pair(rgb(255, 140, 0), rgb(255, 160, 50));
pub const PLANE_GRAY_TEXT: Pair = pair(rgb(128, 128, 128), gray(150));
/// Tooltips over the maps (`Info` colour).
pub const TOOLTIP_BG: Pair = pair(rgba(255, 255, 225, 240), rgba(44, 44, 34, 240));
pub const TOOLTIP_TEXT: Pair = pair(Color32::BLACK, gray(225));
pub const TOOLTIP_BORDER: Pair = pair(Color32::BLACK, gray(110));
/// The tooltip of a plane without a crossing potential.
pub const TOOLTIP_PLANE_BG: Pair = pair(rgba(255, 255, 255, 180), rgba(32, 32, 32, 230));
/// The tooltip of a plane with potential 100.
pub const TOOLTIP_ALARM_BG: Pair = pair(rgba(221, 160, 221, 150), rgba(79, 42, 79, 230));
/// The tooltip of a plane with potential 75: its plane colour at alpha 150, as the C# draws it.
/// Dark: the colour darkened to a third, nearly opaque.
pub const TOOLTIP_RED_BG: Pair = pair(rgba(255, 0, 0, 150), rgba(85, 0, 0, 230));
/// The tooltip of a plane with potential 50, as [`TOOLTIP_RED_BG`].
pub const TOOLTIP_ORANGE_BG: Pair = pair(rgba(255, 140, 0, 150), rgba(85, 46, 0, 230));
/// A permanent call label on the map; text and border as [`TOOLTIP_TEXT`], [`TOOLTIP_BORDER`].
pub const LABEL_BG: Pair = pair(rgba(255, 255, 225, 230), rgba(44, 44, 34, 230));
/// The map provider credit.
pub const CREDIT_BG: Pair = pair(rgba(255, 255, 255, 190), rgba(20, 20, 20, 200));
pub const CREDIT_TEXT: Pair = pair(Color32::BLACK, gray(210));
/// The caution box of Options → Network (`label86`, `LightSalmon` with white text).
pub const CAUTION_BG: Pair = pair(rgb(255, 160, 122), rgb(0x6e, 0x2f, 0x24));
pub const CAUTION_TEXT: Pair = pair(Color32::WHITE, rgb(0xff, 0xd8, 0xcc));
/// An error message, a red caution label or an invalid entry; light: egui's `error_fg_color`.
/// Dark: light enough for the [`VALID_BG`] fill too, where a needle drag can leave an invalid
/// locator that is still being typed.
pub const ERROR_TEXT: Pair = pair(rgb(255, 0, 0), rgb(255, 150, 150));
/// The border of a colour swatch (Options → Map, Gauge ForeColor).
pub const SWATCH_BORDER: Pair = pair(Color32::BLACK, gray(110));
/// `btn_Delete` of DeleteSingleStationDlg (`Tomato` with bold white text).
pub const DELETE_BG: Pair = pair(rgb(255, 99, 71), rgb(0x8a, 0x2a, 0x1a));
pub const DELETE_TEXT: Pair = pair(Color32::WHITE, Color32::WHITE);
/// The WatchlistDlg banners `label2` (available calls, `Khaki`) and `label3` (selected calls,
/// `PaleGreen`).
pub const BANNER_AVAILABLE_BG: Pair = pair(rgb(240, 230, 140), rgb(0x4a, 0x45, 0x1e));
pub const BANNER_SELECTED_BG: Pair = pair(rgb(152, 251, 152), rgb(0x24, 0x4a, 0x24));
pub const BANNER_TEXT: Pair = pair(Color32::BLACK, gray(230));
/// The cell border of the WatchlistDlg grids (`LightGray`).
pub const CELL_BORDER: Pair = pair(Color32::LIGHT_GRAY, gray(60));
/// Crossing history chart: the low and the high crossing counts.
pub const CHART_COUNT_LO: Pair = pair(Color32::BLUE, rgb(100, 150, 255));
pub const CHART_COUNT_HI: Pair = pair(Color32::RED, rgb(255, 90, 90));
/// Horizon plots: the minimum elevation angle and the horizon distance.
pub const CHART_HORIZON_EPS: Pair = pair(rgb(0, 0, 255), rgb(100, 150, 255));
pub const CHART_HORIZON_DIST: Pair = pair(rgb(255, 0, 0), rgb(255, 90, 90));
/// Horizon polar plots: the rings and the spokes.
pub const CHART_POLAR_GRID: Pair = pair(gray(150), gray(110));

/// The app's ink on the map: the scale bars and their labels, and the tracking readout text in
/// dark mode. Dark: light ink on the dark basemap.
pub const MAP_INK: Pair = pair(Color32::BLACK, gray(230));
/// The lines of the locator grid.
pub const MAP_GRID_LINE: Pair = pair(rgba(80, 80, 160, 120), rgba(180, 180, 255, 220));
/// The locators in the cells of the locator grid.
pub const MAP_GRID_TEXT: Pair = pair(rgba(60, 60, 140, 200), rgba(190, 190, 255, 230));
/// The elevation labels of the station map's elevation grid; dark: on [`MAP_LABEL_BACKING`].
pub const MAP_ELEVATION_TEXT: Pair = pair(Color32::BLACK, Color32::WHITE);
/// Under each elevation label, over the cell colour: none in light mode.
pub const MAP_LABEL_BACKING: Pair = pair(Color32::TRANSPARENT, rgba(0, 0, 0, 170));
/// The plate of the tracking readout and the rig panel.
pub const MAP_READOUT_BG: Pair = pair(rgba(255, 255, 255, 200), rgba(24, 24, 24, 230));
/// The gray (no potential) plane icons on the map ([`map_plane`]); dark: lighter, to read on
/// the dark basemap.
pub const MAP_PLANE_GRAY: Pair = pair(rgb(128, 128, 128), gray(200));

/// Every pair by name, one per line so later windows can add theirs.
pub const ALL: &[(&str, Pair)] = &[
    ("FIELD_BG", FIELD_BG),
    ("FIELD_TEXT", FIELD_TEXT),
    ("VALID_BG", VALID_BG),
    ("VALID_TEXT", VALID_TEXT),
    ("INVALID_BG", INVALID_BG),
    ("INVALID_TEXT", INVALID_TEXT),
    ("UTC_BG", UTC_BG),
    ("UTC_TEXT", UTC_TEXT),
    ("ALARM_BG", ALARM_BG),
    ("ALARM_TEXT", ALARM_TEXT),
    ("SETTINGS_ERROR_TEXT", SETTINGS_ERROR_TEXT),
    ("SIGNAL_OK_BG", SIGNAL_OK_BG),
    ("SIGNAL_OK_TEXT", SIGNAL_OK_TEXT),
    ("SIGNAL_WARN_BG", SIGNAL_WARN_BG),
    ("SIGNAL_WARN_TEXT", SIGNAL_WARN_TEXT),
    ("SIGNAL_ERROR_TEXT", SIGNAL_ERROR_TEXT),
    ("STATUS_IDLE_BG", STATUS_IDLE_BG),
    ("STATUS_IDLE_TEXT", STATUS_IDLE_TEXT),
    ("STATUS_STOPPED_BG", STATUS_STOPPED_BG),
    ("STATUS_STOPPED_TEXT", STATUS_STOPPED_TEXT),
    ("LED_ERROR", LED_ERROR),
    ("LED_OK", LED_OK),
    ("LED_COMPLETE", LED_COMPLETE),
    ("LED_UPDATING", LED_UPDATING),
    ("LED_EMPTY", LED_EMPTY),
    ("LED_UNKNOWN", LED_UNKNOWN),
    ("ON_BG", ON_BG),
    ("OFF_BG", OFF_BG),
    ("ONOFF_DISABLED_BG", ONOFF_DISABLED_BG),
    ("MARKER_TICK", MARKER_TICK),
    ("CHART_TERRAIN", CHART_TERRAIN),
    ("CHART_MIN_H", CHART_MIN_H),
    ("CHART_MIN_H1", CHART_MIN_H1),
    ("CHART_MIN_H2", CHART_MIN_H2),
    ("CHART_MAX_H", CHART_MAX_H),
    ("CHART_LOS", CHART_LOS),
    ("CHART_PLANE_LO", CHART_PLANE_LO),
    ("CHART_PLANE_HI", CHART_PLANE_HI),
    ("CHART_LEVEL", CHART_LEVEL),
    ("CHART_RECORDING", CHART_RECORDING),
    ("CHART_TICK", CHART_TICK),
    ("WATCH_ORANGE", WATCH_ORANGE),
    ("WATCH_RED", WATCH_RED),
    ("WATCH_MAGENTA", WATCH_MAGENTA),
    ("WATCH_TEXT", WATCH_TEXT),
    ("WATCH_OUT_TEXT", WATCH_OUT_TEXT),
    ("WATCH_OUT_ON_FILL_TEXT", WATCH_OUT_ON_FILL_TEXT),
    ("PLANE_MAGENTA_TEXT", PLANE_MAGENTA_TEXT),
    ("PLANE_RED_TEXT", PLANE_RED_TEXT),
    ("PLANE_ORANGE_TEXT", PLANE_ORANGE_TEXT),
    ("PLANE_GRAY_TEXT", PLANE_GRAY_TEXT),
    ("TOOLTIP_BG", TOOLTIP_BG),
    ("TOOLTIP_TEXT", TOOLTIP_TEXT),
    ("TOOLTIP_BORDER", TOOLTIP_BORDER),
    ("TOOLTIP_PLANE_BG", TOOLTIP_PLANE_BG),
    ("TOOLTIP_ALARM_BG", TOOLTIP_ALARM_BG),
    ("TOOLTIP_RED_BG", TOOLTIP_RED_BG),
    ("TOOLTIP_ORANGE_BG", TOOLTIP_ORANGE_BG),
    ("LABEL_BG", LABEL_BG),
    ("CREDIT_BG", CREDIT_BG),
    ("CREDIT_TEXT", CREDIT_TEXT),
    ("CAUTION_BG", CAUTION_BG),
    ("CAUTION_TEXT", CAUTION_TEXT),
    ("ERROR_TEXT", ERROR_TEXT),
    ("SWATCH_BORDER", SWATCH_BORDER),
    ("DELETE_BG", DELETE_BG),
    ("DELETE_TEXT", DELETE_TEXT),
    ("BANNER_AVAILABLE_BG", BANNER_AVAILABLE_BG),
    ("BANNER_SELECTED_BG", BANNER_SELECTED_BG),
    ("BANNER_TEXT", BANNER_TEXT),
    ("CELL_BORDER", CELL_BORDER),
    ("CHART_COUNT_LO", CHART_COUNT_LO),
    ("CHART_COUNT_HI", CHART_COUNT_HI),
    ("CHART_HORIZON_EPS", CHART_HORIZON_EPS),
    ("CHART_HORIZON_DIST", CHART_HORIZON_DIST),
    ("CHART_POLAR_GRID", CHART_POLAR_GRID),
    ("MAP_INK", MAP_INK),
    ("MAP_GRID_LINE", MAP_GRID_LINE),
    ("MAP_GRID_TEXT", MAP_GRID_TEXT),
    ("MAP_ELEVATION_TEXT", MAP_ELEVATION_TEXT),
    ("MAP_LABEL_BACKING", MAP_LABEL_BACKING),
    ("MAP_READOUT_BG", MAP_READOUT_BG),
    ("MAP_PLANE_GRAY", MAP_PLANE_GRAY),
];

/// Every text pair with the background pair it is drawn on, one per line. Translucent
/// backgrounds are judged as drawn over black (their premultiplied value).
pub const TEXT_ON: &[(&str, Pair, Pair)] = &[
    ("field", FIELD_TEXT, FIELD_BG),
    ("valid", VALID_TEXT, VALID_BG),
    ("invalid", INVALID_TEXT, INVALID_BG),
    ("utc", UTC_TEXT, UTC_BG),
    ("alarm", ALARM_TEXT, ALARM_BG),
    ("signal ok", SIGNAL_OK_TEXT, SIGNAL_OK_BG),
    ("signal warn", SIGNAL_WARN_TEXT, SIGNAL_WARN_BG),
    ("signal error", SIGNAL_ERROR_TEXT, INVALID_BG),
    ("status idle", STATUS_IDLE_TEXT, STATUS_IDLE_BG),
    ("status stopped", STATUS_STOPPED_TEXT, STATUS_STOPPED_BG),
    ("watch orange", WATCH_TEXT, WATCH_ORANGE),
    ("watch red", WATCH_TEXT, WATCH_RED),
    ("watch magenta", WATCH_TEXT, WATCH_MAGENTA),
    ("watch out orange", WATCH_OUT_ON_FILL_TEXT, WATCH_ORANGE),
    ("watch out red", WATCH_OUT_ON_FILL_TEXT, WATCH_RED),
    ("watch out magenta", WATCH_OUT_ON_FILL_TEXT, WATCH_MAGENTA),
    ("tooltip", TOOLTIP_TEXT, TOOLTIP_BG),
    ("plane tooltip", TOOLTIP_TEXT, TOOLTIP_PLANE_BG),
    ("alarm tooltip", TOOLTIP_TEXT, TOOLTIP_ALARM_BG),
    ("red tooltip", TOOLTIP_TEXT, TOOLTIP_RED_BG),
    ("orange tooltip", TOOLTIP_TEXT, TOOLTIP_ORANGE_BG),
    ("label", TOOLTIP_TEXT, LABEL_BG),
    ("credit", CREDIT_TEXT, CREDIT_BG),
    ("caution", CAUTION_TEXT, CAUTION_BG),
    ("error in field", ERROR_TEXT, FIELD_BG),
    ("error on valid", ERROR_TEXT, VALID_BG),
    ("delete", DELETE_TEXT, DELETE_BG),
    ("available banner", BANNER_TEXT, BANNER_AVAILABLE_BG),
    ("selected banner", BANNER_TEXT, BANNER_SELECTED_BG),
    ("elevation label", MAP_ELEVATION_TEXT, MAP_LABEL_BACKING),
    ("tracking readout", MAP_INK, MAP_READOUT_BG),
];

/// The colour of a database LED.
pub const fn led(s: LedState) -> Pair {
    match s {
        LedState::Error => LED_ERROR,
        LedState::UpToDate => LED_OK,
        LedState::Complete => LED_COMPLETE,
        LedState::Updating => LED_UPDATING,
        LedState::Empty => LED_EMPTY,
        LedState::Unknown => LED_UNKNOWN,
    }
}

/// The Planes table text of a plane colour class.
pub const fn plane_text(c: PlaneColor) -> Pair {
    match c {
        PlaneColor::Magenta => PLANE_MAGENTA_TEXT,
        PlaneColor::Red => PLANE_RED_TEXT,
        PlaneColor::DarkOrange => PLANE_ORANGE_TEXT,
        PlaneColor::Gray => PLANE_GRAY_TEXT,
    }
}

/// The plane icon colour of a plane colour class on the map, chosen by the tiles: dark on the
/// dark basemap. Only the gray icon changes; the light values are [`crate::style::rgb`].
pub const fn map_plane(c: PlaneColor) -> Pair {
    match c {
        PlaneColor::Magenta => pair(rgb(255, 0, 255), rgb(255, 0, 255)),
        PlaneColor::Red => pair(rgb(255, 0, 0), rgb(255, 0, 0)),
        PlaneColor::DarkOrange => pair(rgb(255, 140, 0), rgb(255, 140, 0)),
        PlaneColor::Gray => MAP_PLANE_GRAY,
    }
}

/// The (text, background) pairs of a TRK, ROT or CAT field from its WinForms colours
/// ([`crate::tracking::status_colors`], [`crate::tracking::rot_colors`],
/// [`crate::cat_service::cat_colors`]). Unknown colours keep their value in both themes.
pub fn status_field(fg: [u8; 3], bg: [u8; 3]) -> (Pair, Pair) {
    let known = [
        (SIGNAL_OK_TEXT, SIGNAL_OK_BG),
        (SIGNAL_WARN_TEXT, SIGNAL_WARN_BG),
        (SIGNAL_ERROR_TEXT, INVALID_BG),
        (STATUS_IDLE_TEXT, STATUS_IDLE_BG),
        (STATUS_STOPPED_TEXT, STATUS_STOPPED_BG),
    ];
    let (fg, bg) = (rgb(fg[0], fg[1], fg[2]), rgb(bg[0], bg[1], bg[2]));
    known
        .into_iter()
        .find(|(t, b)| t.light == fg && b.light == bg)
        .unwrap_or((pair(fg, fg), pair(bg, bg)))
}

/// The tooltip background of a plane by its crossing potential.
pub const fn plane_tooltip(potential: i32) -> Pair {
    match potential {
        100 => TOOLTIP_ALARM_BG,
        75 => TOOLTIP_RED_BG,
        50 => TOOLTIP_ORANGE_BG,
        _ => TOOLTIP_PLANE_BG,
    }
}

/// The plot axis `hints` for the theme: tick labels in [`CHART_TICK`]. egui_plot fades a label
/// in while its spacing grows from the low to the high end of `label_spacing`, and a faded label
/// falls below 4.5:1 on the dark panel. So dark mode shows a label only once it would be at full
/// strength (the high end of egui_plot's default spacing); light mode keeps the default fade.
pub fn chart_axis(hints: AxisHints<'_>, axis: Axis, dark: bool) -> AxisHints<'_> {
    let hints = hints.tick_label_color(CHART_TICK.get(dark));
    if !dark {
        return hints;
    }
    let full = match axis {
        Axis::X => 80.0,
        Axis::Y => 30.0,
    };
    hints.label_spacing(Rangef::point(full))
}

/// The WCAG 2 relative luminance of an sRGB colour.
fn luminance(c: Color32) -> f32 {
    let lin = |v: u8| {
        let s = f32::from(v) / 255.0;
        if s <= 0.04045 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * lin(c.r()) + 0.7152 * lin(c.g()) + 0.0722 * lin(c.b())
}

/// The WCAG 2 contrast ratio of two colours, from 1 to 21. The colours are taken as opaque
/// (a translucent `Color32` counts as drawn over black).
pub fn contrast_ratio(a: Color32, b: Color32) -> f32 {
    let (la, lb) = (luminance(a), luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

/// The app's own text and ink painted over synthetic map tiles, judged for contrast. Provider
/// artwork is not judged: the tile is one flat colour.
#[cfg(test)]
pub(crate) mod on_tiles {
    use super::*;
    use eframe::egui::epaint::ColorMode;
    use eframe::egui::{Pos2, Rect, Shape};

    /// A text (`text` is `Some`) or a line drawn on the tile: its colour as painted and its
    /// contrast against the colour under it.
    #[derive(Debug)]
    pub struct Ink {
        pub text: Option<String>,
        pub raw: Color32,
        pub ratio: f32,
    }

    /// The dark grounds the map text must read on: a white tile darkened as the maps draw it
    /// (about `#0f0f0f`) and gray 60, lighter than Transport Dark's dark land and water.
    pub fn dark_grounds() -> [Color32; 2] {
        let [r, g, b] = crate::tiles::darken_rgb([255; 3]);
        [rgb(r, g, b), gray(60)]
    }

    /// Fill a 600×400 map with `ground` in `theme`, let `paint` draw on it, and judge every
    /// text and line: against `ground` with the filled rects drawn before it blended on.
    pub fn painted(
        theme: egui::Theme,
        ground: Color32,
        paint: &dyn Fn(&egui::Ui, Rect),
    ) -> Vec<Ink> {
        let ctx = egui::Context::default();
        ctx.set_theme(theme);
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(600.0, 400.0))),
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| {
            let map = ui.max_rect();
            ui.painter().rect_filled(map, 0.0, ground);
            paint(ui, map);
        });
        out.textures_delta.clear();
        let mut flat = Vec::new();
        for c in &out.shapes {
            flatten(&c.shape, &mut flat);
        }
        let mut ink = Vec::new();
        for (i, shape) in flat.iter().enumerate() {
            let under = |at: Pos2| background(&flat[..i], at);
            let mut line = |raw: Color32, at: Pos2| {
                let bg = under(at);
                let ratio = contrast_ratio(over(raw, bg), bg);
                ink.push(Ink {
                    text: None,
                    raw,
                    ratio,
                });
            };
            match shape {
                Shape::LineSegment { points, stroke } => line(stroke.color, points[0]),
                Shape::Path(p) => {
                    if let ColorMode::Solid(c) = p.stroke.color {
                        line(c, p.points[0]);
                    }
                }
                Shape::Rect(r) if r.stroke.width > 0.0 && r.fill == Color32::TRANSPARENT => {
                    line(r.stroke.color, r.rect.min);
                }
                Shape::Text(t) => {
                    let bg = under(t.visual_bounding_rect().center());
                    for section in &t.galley.job.sections {
                        let range = section.byte_range.start.0..section.byte_range.end.0;
                        let text = &t.galley.job.text[range];
                        if text.trim().is_empty() {
                            continue;
                        }
                        let raw = match t.override_text_color {
                            Some(c) => c,
                            None if section.format.color == Color32::PLACEHOLDER => {
                                t.fallback_color
                            }
                            None => section.format.color,
                        };
                        let fg = over(raw.gamma_multiply(t.opacity_factor), bg);
                        ink.push(Ink {
                            text: Some(text.to_owned()),
                            raw,
                            ratio: contrast_ratio(fg, bg),
                        });
                    }
                }
                _ => {}
            }
        }
        ink
    }

    fn flatten<'a>(shape: &'a Shape, out: &mut Vec<&'a Shape>) {
        match shape {
            Shape::Vec(shapes) => shapes.iter().for_each(|s| flatten(s, out)),
            s => out.push(s),
        }
    }

    /// The opaque colour under `at` after the `earlier` shapes: their filled rects over black.
    fn background(earlier: &[&Shape], at: Pos2) -> Color32 {
        earlier.iter().fold(Color32::BLACK, |under, s| match s {
            Shape::Rect(r) if r.rect.contains(at) && r.fill.a() > 0 => over(r.fill, under),
            _ => under,
        })
    }

    /// The premultiplied colour `src` drawn over the opaque colour `dst`.
    fn over(src: Color32, dst: Color32) -> Color32 {
        let keep = 1.0 - f32::from(src.a()) / 255.0;
        let mix = |s: u8, d: u8| (f32::from(s) + f32::from(d) * keep).round().min(255.0) as u8;
        Color32::from_rgb(
            mix(src.r(), dst.r()),
            mix(src.g(), dst.g()),
            mix(src.b(), dst.b()),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::Color32;

    #[test]
    fn contrast_ratio_matches_wcag() {
        assert!((contrast_ratio(Color32::BLACK, Color32::WHITE) - 21.0).abs() < 0.01);
        assert!((contrast_ratio(Color32::WHITE, Color32::WHITE) - 1.0).abs() < 0.01);
        assert!((contrast_ratio(Color32::WHITE, Color32::BLACK) - 21.0).abs() < 0.01);
    }

    /// The colour each pair replaced, as written at the replaced line.
    const REPLACED: &[(&str, Color32)] = &[
        ("FIELD_BG", Color32::from_rgb(255, 250, 240)),
        ("FIELD_TEXT", Color32::BLACK),
        ("VALID_BG", Color32::from_rgb(152, 251, 152)),
        ("VALID_TEXT", Color32::BLACK),
        ("INVALID_BG", Color32::RED),
        ("INVALID_TEXT", Color32::WHITE),
        ("UTC_BG", Color32::from_rgb(255, 160, 122)),
        ("UTC_TEXT", Color32::BLACK),
        ("ALARM_BG", Color32::from_rgb(221, 160, 221)),
        ("ALARM_TEXT", Color32::BLACK),
        ("SETTINGS_ERROR_TEXT", Color32::LIGHT_RED),
        ("SIGNAL_OK_BG", Color32::from_rgb(0, 100, 0)),
        ("SIGNAL_OK_TEXT", Color32::from_rgb(255, 255, 255)),
        ("SIGNAL_WARN_BG", Color32::from_rgb(255, 140, 0)),
        ("SIGNAL_WARN_TEXT", Color32::from_rgb(255, 255, 255)),
        ("SIGNAL_ERROR_TEXT", Color32::from_rgb(255, 255, 0)),
        ("STATUS_IDLE_BG", Color32::from_rgb(240, 240, 240)),
        ("STATUS_IDLE_TEXT", Color32::from_rgb(169, 169, 169)),
        ("STATUS_STOPPED_BG", Color32::from_rgb(169, 169, 169)),
        ("STATUS_STOPPED_TEXT", Color32::from_rgb(240, 240, 240)),
        ("LED_ERROR", Color32::from_rgb(255, 0, 0)),
        ("LED_OK", Color32::from_rgb(0, 128, 0)),
        ("LED_COMPLETE", Color32::from_rgb(0, 0, 255)),
        ("LED_UPDATING", Color32::from_rgb(255, 215, 0)),
        ("LED_EMPTY", Color32::BLACK),
        ("LED_UNKNOWN", Color32::from_rgb(221, 160, 221)),
        ("ON_BG", Color32::from_rgb(154, 205, 50)),
        ("OFF_BG", Color32::from_rgb(240, 128, 128)),
        ("ONOFF_DISABLED_BG", Color32::from_rgb(128, 128, 128)),
        ("MARKER_TICK", Color32::DARK_BLUE),
        ("CHART_TERRAIN", Color32::from_rgb(139, 90, 43)),
        ("CHART_MIN_H", Color32::from_rgb(255, 0, 255)),
        ("CHART_MIN_H1", Color32::RED),
        ("CHART_MIN_H2", Color32::from_rgb(255, 215, 0)),
        ("CHART_MAX_H", Color32::from_rgb(0, 0, 139)),
        ("CHART_LOS", Color32::BLACK),
        ("CHART_PLANE_LO", Color32::from_rgb(128, 128, 128)),
        ("CHART_PLANE_HI", Color32::from_rgb(255, 0, 255)),
        ("CHART_LEVEL", Color32::from_rgb(218, 165, 32)),
        ("CHART_RECORDING", Color32::from_rgb(255, 0, 255)),
        ("CHART_TICK", Color32::from_gray(80)),
        ("WATCH_ORANGE", Color32::from_rgb(255, 165, 0)),
        ("WATCH_RED", Color32::from_rgb(255, 0, 0)),
        ("WATCH_MAGENTA", Color32::from_rgb(255, 0, 255)),
        ("WATCH_TEXT", Color32::BLACK),
        ("WATCH_OUT_TEXT", Color32::GRAY),
        ("WATCH_OUT_ON_FILL_TEXT", Color32::GRAY),
        ("PLANE_MAGENTA_TEXT", Color32::from_rgb(255, 0, 255)),
        ("PLANE_RED_TEXT", Color32::from_rgb(255, 0, 0)),
        ("PLANE_ORANGE_TEXT", Color32::from_rgb(255, 140, 0)),
        ("PLANE_GRAY_TEXT", Color32::from_rgb(128, 128, 128)),
        (
            "TOOLTIP_BG",
            Color32::from_rgba_unmultiplied_const(255, 255, 225, 240),
        ),
        ("TOOLTIP_TEXT", Color32::BLACK),
        ("TOOLTIP_BORDER", Color32::BLACK),
        (
            "TOOLTIP_PLANE_BG",
            Color32::from_rgba_unmultiplied_const(255, 255, 255, 180),
        ),
        (
            "TOOLTIP_ALARM_BG",
            Color32::from_rgba_unmultiplied_const(221, 160, 221, 150),
        ),
        (
            "TOOLTIP_RED_BG",
            Color32::from_rgba_unmultiplied_const(255, 0, 0, 150),
        ),
        (
            "TOOLTIP_ORANGE_BG",
            Color32::from_rgba_unmultiplied_const(255, 140, 0, 150),
        ),
        (
            "LABEL_BG",
            Color32::from_rgba_unmultiplied_const(255, 255, 225, 230),
        ),
        (
            "CREDIT_BG",
            Color32::from_rgba_unmultiplied_const(255, 255, 255, 190),
        ),
        ("CREDIT_TEXT", Color32::BLACK),
        ("CAUTION_BG", Color32::from_rgb(255, 160, 122)),
        ("CAUTION_TEXT", Color32::WHITE),
        ("ERROR_TEXT", Color32::from_rgb(255, 0, 0)),
        ("SWATCH_BORDER", Color32::BLACK),
        ("DELETE_BG", Color32::from_rgb(255, 99, 71)),
        ("DELETE_TEXT", Color32::WHITE),
        ("BANNER_AVAILABLE_BG", Color32::from_rgb(240, 230, 140)),
        ("BANNER_SELECTED_BG", Color32::from_rgb(152, 251, 152)),
        ("BANNER_TEXT", Color32::BLACK),
        ("CELL_BORDER", Color32::LIGHT_GRAY),
        ("CHART_COUNT_LO", Color32::BLUE),
        ("CHART_COUNT_HI", Color32::RED),
        ("CHART_HORIZON_EPS", Color32::from_rgb(0, 0, 255)),
        ("CHART_HORIZON_DIST", Color32::from_rgb(255, 0, 0)),
        ("CHART_POLAR_GRID", Color32::from_gray(150)),
        ("MAP_INK", Color32::BLACK),
        (
            "MAP_GRID_LINE",
            Color32::from_rgba_unmultiplied_const(80, 80, 160, 120),
        ),
        (
            "MAP_GRID_TEXT",
            Color32::from_rgba_unmultiplied_const(60, 60, 140, 200),
        ),
        ("MAP_ELEVATION_TEXT", Color32::BLACK),
        // Light mode draws no backing.
        ("MAP_LABEL_BACKING", Color32::TRANSPARENT),
        (
            "MAP_READOUT_BG",
            Color32::from_rgba_unmultiplied_const(255, 255, 255, 200),
        ),
        ("MAP_PLANE_GRAY", Color32::from_rgb(128, 128, 128)),
    ];

    #[test]
    fn light_values_are_the_replaced_colours() {
        for (name, pair) in ALL {
            let replaced = REPLACED
                .iter()
                .find(|(n, _)| n == name)
                .unwrap_or_else(|| panic!("{name} has no replaced colour in the table"));
            assert_eq!(pair.light, replaced.1, "{name}");
        }
        for (name, _) in REPLACED {
            assert!(ALL.iter().any(|(n, _)| n == name), "{name} is not in ALL");
        }
        assert_eq!(ALL.len(), REPLACED.len(), "a name is in ALL twice");
    }

    #[test]
    fn dark_text_pairs_reach_4_5() {
        for (n, fg, bg) in TEXT_ON {
            let ratio = contrast_ratio(fg.dark, bg.dark);
            assert!(ratio >= 4.5, "{n}: {ratio:.2}");
        }
    }

    /// Every text pair of `TEXT_ON` is a named pair of `ALL`.
    #[test]
    fn text_pairs_are_named_pairs() {
        for (n, fg, bg) in TEXT_ON {
            assert!(ALL.iter().any(|(_, p)| p == fg), "{n}: text");
            assert!(ALL.iter().any(|(_, p)| p == bg), "{n}: background");
        }
    }

    #[test]
    fn dark_neutrals_follow_egui() {
        let v = eframe::egui::Visuals::dark();
        assert_eq!(FIELD_BG.dark, v.extreme_bg_color);
        assert_eq!(FIELD_TEXT.dark, v.text_color());
        assert_eq!(STATUS_IDLE_BG.dark, v.panel_fill);
        assert_eq!(
            ERROR_TEXT.light,
            eframe::egui::Visuals::light().error_fg_color
        );
        assert!(contrast_ratio(ERROR_TEXT.dark, v.window_fill) >= 4.5);
        assert_eq!(
            CHART_TICK.light,
            eframe::egui::Visuals::light().text_color()
        );
    }

    #[test]
    fn get_picks_the_theme_value() {
        assert_eq!(FIELD_BG.get(false), FIELD_BG.light);
        assert_eq!(FIELD_BG.get(true), FIELD_BG.dark);
    }

    #[test]
    fn led_and_plane_pairs_keep_the_shared_colours() {
        use crate::background::{led_color, LedState};
        use crate::style::{rgb, PlaneColor};
        for s in [
            LedState::Error,
            LedState::UpToDate,
            LedState::Complete,
            LedState::Updating,
            LedState::Empty,
            LedState::Unknown,
        ] {
            assert_eq!(led(s).light, led_color(s), "{s:?}");
        }
        for c in [
            PlaneColor::Magenta,
            PlaneColor::Red,
            PlaneColor::DarkOrange,
            PlaneColor::Gray,
        ] {
            let [r, g, b] = rgb(c);
            assert_eq!(plane_text(c).light, Color32::from_rgb(r, g, b), "{c:?}");
        }
    }

    /// Every TRK, ROT and CAT colour pair maps to palette pairs with the same light values.
    #[test]
    fn status_field_pairs_keep_the_shared_colours() {
        use crate::cat_service::cat_colors;
        use crate::tracking::{rot_colors, status_colors, RotStatus, TrackStatus};
        use as_cat::RigStatus;
        let mut all: Vec<([u8; 3], [u8; 3])> = [
            TrackStatus::None,
            TrackStatus::Stopped,
            TrackStatus::Single,
            TrackStatus::Tracking,
            TrackStatus::Error,
        ]
        .into_iter()
        .map(status_colors)
        .collect();
        all.extend(
            [
                RotStatus::None,
                RotStatus::Stopped,
                RotStatus::Tracking,
                RotStatus::Error,
            ]
            .map(rot_colors),
        );
        all.extend(
            [
                RigStatus::Online,
                RigStatus::Error,
                RigStatus::NoCat,
                RigStatus::NoPort,
                RigStatus::NoRig,
                RigStatus::NotSuitable,
                RigStatus::Offline,
                RigStatus::None,
            ]
            .map(cat_colors),
        );
        let rgb = |c: [u8; 3]| Color32::from_rgb(c[0], c[1], c[2]);
        for (fg, bg) in all {
            let (text, back) = status_field(fg, bg);
            assert_eq!(text.light, rgb(fg), "{fg:?} on {bg:?}");
            assert_eq!(back.light, rgb(bg), "{fg:?} on {bg:?}");
            assert!(
                TEXT_ON.iter().any(|(_, t, b)| *t == text && *b == back),
                "{fg:?} on {bg:?} is not in TEXT_ON"
            );
        }
    }

    /// The plane icons on the map: light keeps the plane colour; on the dark basemap the gray
    /// (no potential) icon is lighter and reads as a graphic (3:1), the others keep their colour.
    #[test]
    fn gray_plane_icons_read_on_dark_tiles() {
        use crate::style::{rgb, PlaneColor};
        for c in [
            PlaneColor::Magenta,
            PlaneColor::Red,
            PlaneColor::DarkOrange,
            PlaneColor::Gray,
        ] {
            let [r, g, b] = rgb(c);
            let plane = Color32::from_rgb(r, g, b);
            assert_eq!(map_plane(c).light, plane, "{c:?}");
            if c != PlaneColor::Gray {
                assert_eq!(map_plane(c).dark, plane, "{c:?}");
            }
        }
        for ground in on_tiles::dark_grounds() {
            let ratio = contrast_ratio(map_plane(PlaneColor::Gray).dark, ground);
            assert!(ratio >= 3.0, "{ground:?}: {ratio:.2}");
        }
    }

    /// The 75 and 50 tooltips keep their plane colour at alpha 150 in light mode, and every
    /// plane tooltip is a text pair.
    #[test]
    fn plane_tooltips_keep_the_plane_colour() {
        use crate::style::{plane_color, rgb};
        for p in [75, 50] {
            let [r, g, b] = rgb(plane_color(p));
            let light = Color32::from_rgba_unmultiplied(r, g, b, 150);
            assert_eq!(plane_tooltip(p).light, light, "{p}");
        }
        for p in [100, 75, 50, 0] {
            let bg = plane_tooltip(p);
            assert!(
                TEXT_ON
                    .iter()
                    .any(|(_, t, b)| *t == TOOLTIP_TEXT && *b == bg),
                "{p} is not in TEXT_ON"
            );
        }
    }
}
