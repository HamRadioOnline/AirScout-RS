//! `HorizonDlg` (`HorizonDlg.cs`): the radio horizon of a station out to 500 km, at its Designer
//! layout on the shared dialog frame (D-051, D-061, D-062, D-063).
//!
//! Three views: the elevation angle (Eps_Min) and the distance over the bearing, polar or
//! cartesian, in `gb_Elevation` and `gb_Distance`, or the horizon as a red route around the
//! station on the map `gm_Horizon` in `gb_Map`. The plot groups sit where `HorizonDlg_SizeChanged`
//! puts them ([`plot_rects`]) and follow the live client. The plots and the route fill while the
//! calculation runs. `tb_Horizon_Elevation` and the elevation of the map tooltip are looked up
//! off the UI thread: the dialog asks through [`HorizonDlg::station_elevation`] and
//! [`HorizonDlg::pointer_elevation`], two independent request states, and shows only the answer
//! to each one's latest lookup.

use crate::app::ElevationRequests;
use crate::horizon_service::HorizonRequest;
use crate::tiles::{self, MapTiles, TileProvider};
use crate::ui::forms::dialog::DesignerDialog;
use crate::ui::forms::geometry::designer_rect;
use crate::ui::forms::trace::{self, Kind};
use crate::ui::forms::widgets;
use crate::ui::options::fields::read_only_text;
use crate::ui::palette;
use crate::ui::station_map::StationMap;
use as_elevation::ElevationModel;
use as_geo::latlon::{self, GPoint};
use as_propagation::{HorizonPoint, PropagationHorizon};
use as_settings::{ElevationEnabled, Settings};
use eframe::egui::{
    self, pos2, vec2, Color32, Order, Pos2, Rect, RichText, Shape, Stroke, TextStyle, Ui,
    UiBuilder, Vec2,
};
use egui_plot::{Axis, AxisHints, Line, Plot, PlotPoint, PlotPoints, Text};
use std::path::{Path, PathBuf};
use std::time::Instant;
use walkers::lon_lat;

/// `SupportFunctions.GetCSVSeparator` is ";" for a locale with a decimal comma and "," else.
/// The port does not read the locale: numbers are always written with a decimal point, so the
/// separator is a constant ";" (never ambiguous).
pub const CSV_SEPARATOR: &str = ";";

/// The modal id of the dialog.
pub const DIALOG_ID: &str = "horizon_dlg";

/// `ClientSize`.
const CLIENT: Vec2 = vec2(784.0, 562.0);

/// The WinForms frame of the 800×600 form around the 784×562 client.
const FRAME: Vec2 = vec2(16.0, 38.0);

/// `gb_Parameter.Height` and `pa_Buttons.Height`.
const PARAMETER_HEIGHT: i32 = 126;
const BUTTONS_HEIGHT: i32 = 50;

/// Decision 11: the plot groups end where `pa_Buttons` starts, 6 pt above the C# formula.
const OVERLAP_FIX: i32 = 6;

/// `ss_Main`: docked Bottom, 22 pt high.
const STRIP_HEIGHT: f32 = 22.0;

/// `tsl_Main.Text` in the Designer.
const STATUS: &str = "Press Calculate to begin calculation.";

/// The C# models of the map tooltip, in its order (`gm_Horizon_MouseDown`): SRTM1, then SRTM3,
/// then GLOBE, each only when enabled.
pub const POINTER_ORDER: [ElevationModel; 3] = [
    ElevationModel::Srtm1,
    ElevationModel::Srtm3,
    ElevationModel::Globe,
];

/// `gm_Horizon.Zoom = 8` at load; `MaxZoom = 20`.
const MAP_ZOOM: f64 = 8.0;
const MAP_MAX_ZOOM: i32 = 20;

/// The tooltip stands this far right of and below the pointer (`loc += Cursor.Size`).
const CURSOR: Vec2 = vec2(32.0, 32.0);

/// `horizon.Stroke = new Pen(Color.Red, 3)`: map content.
const ROUTE: Stroke = Stroke {
    width: 3.0,
    color: Color32::from_rgb(255, 0, 0),
};

/// `(bearing, value)` pairs.
type Series = Vec<(f64, f64)>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HorizonState {
    Idle,
    Running,
    Done,
    Failed,
}

/// What the user asked for this frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HorizonAction {
    None,
    Calculate,
    Export,
    /// Back or the ×.
    Close,
}

/// `rb_Horizon_Plot_Polar`, `rb_Horizon_Plot_Cartesian` and `rb_Horizon_Plot_Map`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlotMode {
    Polar,
    Cartesian,
    Map,
}

/// `gb_Elevation`, `gb_Distance` and `gb_Map` on the live `client`, by `HorizonDlg_SizeChanged`
/// (`HorizonDlg.cs:340-355`) with `Form.Width = client.w + 16` and `Form.Height = client.h + 38`
/// and the groups 6 pt shorter (Decision 11), so they end where `pa_Buttons` starts.
pub fn plot_rects(client: Rect) -> (Rect, Rect, Rect) {
    let form_w = (client.width() + FRAME.x).round() as i32;
    let form_h = (client.height() + FRAME.y).round() as i32;
    let width = (form_w - 50) / 2;
    let top = PARAMETER_HEIGHT + 16;
    let height = form_h - PARAMETER_HEIGHT - BUTTONS_HEIGHT - 70 - OVERLAP_FIX;
    let at = |left: i32, w: i32| designer_rect(client, [left, top], [w, height]);
    (
        at(10, width),
        at(width + 30, width),
        at(10, width + width + 15),
    )
}

/// The C# file name of the export (`btn_Horizon_Export_Click`, `HorizonDlg.cs:292-313`):
/// `<CALL>_Horizon`, then `_SRTM1` and `_SRTM3` when enabled, `_GLOBE` when enabled, else `_NONE`,
/// then `_<step width of model, F0>m.csv`. The call is upper-cased and every character that is
/// not a letter, a digit or `-` becomes `_`, so a call with `/` names a file, not a directory.
pub fn export_file_name(call: &str, enabled: &ElevationEnabled, model: ElevationModel) -> String {
    let call: String = call
        .to_uppercase()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let mut name = format!("{call}_Horizon");
    if enabled.srtm1 {
        name.push_str("_SRTM1");
    }
    if enabled.srtm3 {
        name.push_str("_SRTM3");
    }
    name.push_str(if enabled.globe { "_GLOBE" } else { "_NONE" });
    format!("{name}_{:.0}m.csv", model.default_step_width_m())
}

/// The tooltip of a press on the map.
struct Tip {
    /// Where the pointer was pressed.
    at: Pos2,
    /// The geographic point under it.
    point: GPoint,
    /// The answer of its elevation lookup [m], `None` until it arrives.
    elv: Option<f64>,
}

/// A label and its text box in `gb_Parameter`: the label's name, text, Designer location and
/// size, and the text box's name and location (every box is 100×20).
struct Parameter {
    label: &'static str,
    text: &'static str,
    at: [i32; 2],
    size: [i32; 2],
    field: &'static str,
    field_at: [i32; 2],
}

/// The eight pairs of `gb_Parameter` (`HorizonDlg.Designer.cs`), in the order of their values
/// in [`HorizonDlg::parameters`].
const PARAMETERS: [Parameter; 8] = [
    Parameter {
        label: "label1",
        text: "Latitude:",
        at: [6, 16],
        size: [48, 13],
        field: "tb_Horizon_Lat",
        field_at: [100, 16],
    },
    Parameter {
        label: "label2",
        text: "Longiitude:",
        at: [6, 42],
        size: [59, 13],
        field: "tb_Horizon_Lon",
        field_at: [100, 42],
    },
    Parameter {
        label: "label3",
        text: "Elevation:",
        at: [6, 72],
        size: [54, 13],
        field: "tb_Horizon_Elevation",
        field_at: [100, 69],
    },
    Parameter {
        label: "label8",
        text: "Antenna Height:",
        at: [6, 97],
        size: [84, 13],
        field: "tb_Horizon_Height",
        field_at: [100, 94],
    },
    Parameter {
        label: "label4",
        text: "K-Factor:",
        at: [224, 16],
        size: [50, 13],
        field: "tb_Horizon_K_Factor",
        field_at: [379, 16],
    },
    Parameter {
        label: "label5",
        text: "QRG:",
        at: [224, 42],
        size: [34, 13],
        field: "tb_Horizon_QRG",
        field_at: [379, 42],
    },
    Parameter {
        label: "label6",
        text: "Fresnel Zone F1-Clearance:",
        at: [224, 68],
        size: [138, 13],
        field: "tb_Horizon_F1_Clearance",
        field_at: [379, 68],
    },
    Parameter {
        label: "label7",
        text: "Elevation Model",
        at: [224, 97],
        size: [83, 13],
        field: "tb_Horizon_ElevationModel",
        field_at: [379, 94],
    },
];

pub struct HorizonDlg {
    pub call: String,
    pub pos: GPoint,
    /// Antenna height above ground [m].
    pub height_m: f64,
    pub with_obstruction: bool,
    /// Settings the calculation uses (a copy; the dialog edits nothing of them).
    pub settings: Settings,
    /// Request the answers are for.
    pub id: u64,
    pub state: HorizonState,
    /// The plot view (`Horizon_Plot_Map`, else `Horizon_Plot_Polar`, else Cartesian).
    pub mode: PlotMode,
    /// The user clicked a plot view: only then is it written back.
    pub mode_edited: bool,
    /// The open-time lookup of `tb_Horizon_Elevation` (the dialog's model only). The owner
    /// dispatches [`ElevationRequests::take`] and offers each answer to
    /// [`ElevationRequests::accept`] ([`Self::set_station_elevation`]).
    pub station_elevation: ElevationRequests,
    /// The lookups of the map tooltip ([`POINTER_ORDER`]); dispatched and answered like
    /// [`Self::station_elevation`] ([`Self::set_pointer_elevation`]).
    pub pointer_elevation: ElevationRequests,
    /// `tsl_Main`: the Designer text, the result, the export path or the error.
    pub status: String,
    /// `tb_Horizon_Elevation.Text` [m].
    elevation_m: f64,
    slots: Vec<Option<HorizonPoint>>,
    horizon: Option<PropagationHorizon>,
    /// Why nothing can be calculated.
    error: Option<String>,
    started: Option<Instant>,
    map: StationMap,
    provider: TileProvider,
    tiles: MapTiles,
    /// New horizon points arrived: the map fits them on its next draw (`SetZoomToFitRect`).
    fit: bool,
    tip: Option<Tip>,
}

impl HorizonDlg {
    /// `new HorizonDlg(call, lat, lon, ..)` (`HorizonDlg.cs:77-133`) for the station `call` at
    /// `pos` with the antenna `height_m`, on the settings `settings` (the Options draft). The
    /// elevation of the station is asked at once in the dialog's model; the map opens on the
    /// station at zoom 8 with the configured provider (the app passes its dialog provider).
    pub fn new(
        call: &str,
        pos: GPoint,
        height_m: f64,
        with_obstruction: bool,
        settings: &Settings,
    ) -> Self {
        let model = settings.elevation_enabled.effective_model();
        let none = model == ElevationModel::None;
        let gui = &settings.gui;
        let mode = if gui.horizon_plot_map {
            PlotMode::Map
        } else if gui.horizon_plot_polar {
            PlotMode::Polar
        } else {
            PlotMode::Cartesian
        };
        let error = none.then(|| "No elevation model enabled: enable one in Options".to_string());
        let mut map = StationMap::new();
        map.fix_needle(call);
        map.set_position(pos, None);
        map.recentre(pos, MAP_ZOOM);
        let mut station_elevation = ElevationRequests::default();
        // `ElevationData.Database[lat, lon, ElevationModel]`.
        if !none {
            station_elevation.ask(pos.lat, pos.lon, ElevationEnabled::only(model), &[model]);
        }
        Self {
            call: call.to_string(),
            pos,
            height_m,
            with_obstruction,
            settings: settings.clone(),
            id: 0,
            state: HorizonState::Idle,
            mode,
            mode_edited: false,
            station_elevation,
            pointer_elevation: ElevationRequests::default(),
            status: error.clone().unwrap_or_else(|| STATUS.to_string()),
            elevation_m: 0.0,
            slots: vec![None; 360],
            horizon: None,
            error,
            started: None,
            map,
            provider: tiles::provider_by_name(&gui.map_provider, &gui.thunderforest_api_key),
            tiles: MapTiles::default(),
            fit: false,
            tip: None,
        }
    }

    /// The tile provider of the map (the app's dialog provider).
    pub fn with_tile_provider(mut self, provider: TileProvider) -> Self {
        self.provider = provider;
        self
    }

    /// The tiles of the map: the local store first, and over HTTP like the main map unless
    /// `tiles` is cache-only (the default; without a store the map is then blank).
    pub fn with_map_tiles(mut self, tiles: MapTiles) -> Self {
        self.tiles = tiles;
        self
    }

    /// The `tb_Horizon_Elevation` text: the value with no decimals (`ToString("F0")`). Test hook
    /// too.
    #[doc(hidden)]
    pub fn elevation_text(&self) -> String {
        whole(self.elevation_m).to_string()
    }

    /// An answer [`Self::station_elevation`] took.
    pub fn set_station_elevation(&mut self, m: f64) {
        self.elevation_m = m;
    }

    /// An answer [`Self::pointer_elevation`] took: the tooltip shows it.
    pub fn set_pointer_elevation(&mut self, m: f64) {
        if let Some(tip) = &mut self.tip {
            tip.elv = Some(m);
        }
    }

    /// The text of the map tooltip while the pointer is pressed on the map (`TT.Show`,
    /// `HorizonDlg.cs:536-560`). Test hook too.
    #[doc(hidden)]
    pub fn tooltip(&self) -> Option<String> {
        self.tip.as_ref().map(|t| {
            let p = t.point;
            let dist = latlon::distance(self.pos.lat, self.pos.lon, p.lat, p.lon);
            let bearing = latlon::bearing(self.pos.lat, self.pos.lon, p.lat, p.lon);
            let elv = t.elv.map(|m| whole(m).to_string()).unwrap_or_default();
            format!(
                "Lat: {:.8}°\nLon: {:.8}°\nElv: {}m\n\nQRB: {:.2}km\nQTF: {:.0}°",
                p.lat, p.lon, elv, dist, bearing
            )
        })
    }

    /// The point of the last press on the map, while it is held. Test hook.
    #[doc(hidden)]
    pub fn pressed_point(&self) -> Option<GPoint> {
        self.tip.as_ref().map(|t| t.point)
    }

    /// The map zoom. Test hook.
    #[doc(hidden)]
    pub fn map_zoom(&self) -> f64 {
        self.map.zoom()
    }

    /// The map centre. Test hook.
    #[doc(hidden)]
    pub fn map_center(&self) -> GPoint {
        self.map.center()
    }

    /// The calculation cannot run (no elevation model).
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// The request to start, answered with events carrying `id`.
    pub fn begin(&mut self, id: u64) -> HorizonRequest {
        self.id = id;
        self.state = HorizonState::Running;
        self.slots = vec![None; 360];
        self.horizon = None;
        self.started = Some(Instant::now());
        self.status = format!("Calculating the radio horizon of {} ...", self.call);
        HorizonRequest {
            id,
            call: self.call.clone(),
            pos: self.pos,
            height_m: self.height_m,
            with_obstruction: self.with_obstruction,
            settings: self.settings.clone(),
        }
    }

    /// `DrawHorizonPoint` while the calculation runs. The azimuths arrive in any order.
    pub fn on_point(&mut self, id: u64, az: usize, p: HorizonPoint) {
        if id == self.id && self.state == HorizonState::Running && az < 360 {
            self.slots[az] = Some(p);
            self.fit = true;
        }
    }

    /// The complete horizon replaces what was drawn (`bw_Horizon_Calculate_RunWorkerCompleted`).
    pub fn on_done(&mut self, id: u64, h: PropagationHorizon) {
        if id != self.id || self.state != HorizonState::Running {
            return;
        }
        self.slots = h.horizon.iter().map(|p| Some(*p)).collect();
        self.fit = true;
        let ms = self.started.map_or(0, |t| t.elapsed().as_millis());
        self.status = if h.valid {
            format!(
                "Calculation of radio horizon of {} finished, {ms}ms.",
                self.call
            )
        } else {
            format!(
                "Radio horizon of {} is incomplete: elevation data is missing.",
                self.call
            )
        };
        self.horizon = Some(h);
        self.state = HorizonState::Done;
    }

    pub fn on_failed(&mut self, id: u64, error: String) {
        if id == self.id && self.state == HorizonState::Running {
            self.status = error;
            self.state = HorizonState::Failed;
        }
    }

    /// The finished horizon, for the export.
    pub fn horizon(&self) -> Option<&PropagationHorizon> {
        self.horizon.as_ref()
    }

    /// Number of azimuths drawn so far.
    pub fn points_drawn(&self) -> usize {
        self.slots.iter().flatten().count()
    }

    /// Write the CSV into `<data_dir>/Tmp` under the C# name ([`export_file_name`], [`export_csv`]),
    /// replacing a file of that name (Decision 4); the status line gets the path or the refusal.
    pub fn export(&mut self, data_dir: &Path) {
        let Some(h) = &self.horizon else {
            return;
        };
        let name = export_file_name(
            &self.call,
            &self.settings.elevation_enabled,
            self.settings.elevation_enabled.effective_model(),
        );
        self.status = match export_csv(data_dir, &name, &h.horizon) {
            Ok(p) => format!("Exported to {}", p.display()),
            Err(e) => format!("Export failed: {e}"),
        };
    }

    /// Series of the filled azimuths, in bearing order: `(bearing, eps_min [deg])` and
    /// `(bearing, distance [km])`.
    fn series(&self) -> (Series, Series) {
        let mut eps = Vec::new();
        let mut dist = Vec::new();
        for (az, p) in self.slots.iter().enumerate() {
            if let Some(p) = p {
                eps.push((az as f64, p.eps_min.to_degrees()));
                dist.push((az as f64, p.dist));
            }
        }
        (eps, dist)
    }

    /// The horizon as map points in bearing order (`LatLon.DestinationPoint` of each azimuth),
    /// closed to a ring once complete.
    fn route(&self) -> Vec<GPoint> {
        let mut pts: Vec<GPoint> = self
            .slots
            .iter()
            .enumerate()
            .filter_map(|(az, p)| {
                p.map(|p| latlon::destination_point(self.pos.lat, self.pos.lon, az as f64, p.dist))
            })
            .collect();
        if pts.len() == 360 {
            pts.push(pts[0]);
        }
        pts
    }

    /// Draw the dialog at its Designer layout (784×562); the client follows the Resize handle.
    /// The form has no `AcceptButton` and no `CancelButton`: Enter and Escape do nothing, and
    /// the × is Back.
    pub fn show(&mut self, ctx: &egui::Context) -> HorizonAction {
        let caption = format!("Radio Horizon of {}", self.call);
        let (action, input) = DesignerDialog::new(DIALOG_ID, &caption, CLIENT)
            .live_client(true)
            .show(ctx, |ui, client| self.body(ui, client.rect));
        self.show_tip(ctx);
        if input.close {
            HorizonAction::Close
        } else {
            action
        }
    }

    /// The client `r`, in Designer TabIndex order.
    fn body(&mut self, ui: &mut Ui, r: Rect) -> HorizonAction {
        let mut action = HorizonAction::None;
        // `gb_Parameter` is anchored Top, Left and Right in the Designer, `gb_Options` right of
        // it Top and Left: grown with the client it would run under `gb_Options` (6 pt apart).
        // It keeps its Designer rect instead (D-062).
        let group = designer_rect(r, [12, 12], [499, PARAMETER_HEIGHT]);
        widgets::group_box(ui, "gb_Parameter", "Parameters", group, |ui| {
            self.parameters(ui, group);
        });

        // `pa_Buttons`, docked Bottom above `ss_Main`; its buttons anchored Bottom and Right.
        let strip = Rect::from_min_max(pos2(r.min.x, r.max.y - STRIP_HEIGHT), r.max);
        let panel = Rect::from_min_max(
            pos2(r.min.x, strip.min.y - BUTTONS_HEIGHT as f32),
            pos2(r.max.x, strip.min.y),
        );
        trace::scope(ui, "pa_Buttons", panel, |ui| {
            let at = |x: i32, w: i32| {
                Rect::from_min_size(
                    pos2(panel.max.x - (CLIENT.x - x as f32), panel.min.y + 15.0),
                    vec2(w as f32, 23.0),
                )
            };
            let calc = self.error.is_none() && self.state != HorizonState::Running;
            let done = self.state == HorizonState::Done;
            if ui
                .add_enabled_ui(calc, |ui| {
                    widgets::button(ui, "btn_Horizon_Calculate", "Calculate", at(507, 75))
                })
                .inner
                .clicked()
            {
                action = HorizonAction::Calculate;
            }
            if ui
                .add_enabled_ui(done, |ui| {
                    widgets::button(ui, "btn_Horizon_Export", "Export to CSV", at(588, 104))
                })
                .inner
                .clicked()
            {
                action = HorizonAction::Export;
            }
            if widgets::button(ui, "btn_Horizon_Cancel", "Back", at(698, 75)).clicked() {
                action = HorizonAction::Close;
            }
        });

        // `ss_Main` with `tsl_Main` and the empty `toolStripStatusLabel1`.
        widgets::status_strip_with(
            ui,
            "ss_Main",
            "tsl_Main",
            &self.status,
            &["toolStripStatusLabel1"],
            strip,
        );

        let (elevation, distance, map) = plot_rects(r);
        match self.mode {
            PlotMode::Polar | PlotMode::Cartesian => {
                self.plots(ui, elevation, distance);
            }
            PlotMode::Map => {
                widgets::group_box(ui, "gb_Map", "Map", map, |ui| {
                    self.draw_map(ui, inset(map));
                });
            }
        }

        // `gb_Options` with `panel2` docked Fill.
        let options = designer_rect(r, [517, 12], [251, 125]);
        widgets::group_box(ui, "gb_Options", "Plot Options", options, |ui| {
            let panel = inset(options);
            trace::scope(ui, "panel2", panel, |ui| {
                let radios = [
                    ("rb_Horizon_Plot_Map", "Map", PlotMode::Map, 68),
                    ("rb_Horizon_Plot_Polar", "Polar", PlotMode::Polar, 22),
                    (
                        "rb_Horizon_Plot_Cartesian",
                        "Cartesian",
                        PlotMode::Cartesian,
                        45,
                    ),
                ];
                for (name, text, mode, y) in radios {
                    let w = if mode == PlotMode::Cartesian { 69 } else { 49 };
                    let rect = designer_rect(panel, [90, y], [w, 17]);
                    if grown_radio(ui, name, text, self.mode == mode, rect).clicked() {
                        self.choose(mode);
                    }
                }
            });
        });
        action
    }

    /// `rb_Horizon_Plot_*_Click` → `UpdateCharts`: the map view centres on the station.
    fn choose(&mut self, mode: PlotMode) {
        if mode == PlotMode::Map && self.mode != PlotMode::Map {
            let zoom = self.map.zoom();
            self.map.recentre(self.pos, zoom);
        }
        self.mode = mode;
        self.mode_edited = true;
        if mode != PlotMode::Map {
            self.release();
        }
    }

    /// `gm_Horizon_MouseUp`: hide the tooltip and drop its lookup.
    fn release(&mut self) {
        self.tip = None;
        self.pointer_elevation.clear();
    }

    /// The eight label and text box pairs of `gb_Parameter` (`group`), the boxes disabled and
    /// read-only as in the Designer.
    fn parameters(&self, ui: &mut Ui, group: Rect) {
        let s = &self.settings;
        let bs = s.current_band_settings();
        let values = [
            format!("{:.8}", self.pos.lat),
            format!("{:.8}", self.pos.lon),
            self.elevation_text(),
            format!("{:.0}", self.height_m),
            format!("{:.2}", bs.k_factor),
            s.band.name().to_string(),
            format!("{:.2}", bs.f1_clearance),
            s.elevation_enabled.effective_model().dir_name().to_string(),
        ];
        for (p, value) in PARAMETERS.iter().zip(values) {
            let field_rect = designer_rect(group, p.field_at, [100, 20]);
            let caption = grown_label(
                ui,
                p.label,
                p.text,
                designer_rect(group, p.at, p.size),
                field_rect,
            );
            ui.add_enabled_ui(false, |ui| read_only_text(ui, p.field, &value, field_rect))
                .inner
                .labelled_by(caption.id);
        }
    }

    /// `gb_Elevation` and `gb_Distance` at their runtime rects, polar or cartesian.
    fn plots(&self, ui: &mut Ui, elevation: Rect, distance: Rect) {
        let (eps, dist) = self.series();
        // the polar plots are closed to a circle once complete (`DrawHorizonPoint(0, .., true)`)
        let closed = eps.len() == 360;
        let polar = self.mode == PlotMode::Polar;
        widgets::group_box(
            ui,
            "gb_Elevation",
            "Minimum Elevation Angle versus True North [deg]",
            elevation,
            |ui| {
                let at = inset(elevation);
                let colour = palette::CHART_HORIZON_EPS.of(ui);
                if polar {
                    polar_plot(ui, at, "horizon_eps_polar", "Eps_Min", &eps, colour, closed);
                } else {
                    cartesian_plot(ui, at, "horizon_eps_cart", "Eps_Min", &eps, colour);
                }
            },
        );
        widgets::group_box(
            ui,
            "gb_Distance",
            "Horizon Distance versus True North [km]",
            distance,
            |ui| {
                let at = inset(distance);
                let colour = palette::CHART_HORIZON_DIST.of(ui);
                if polar {
                    polar_plot(
                        ui,
                        at,
                        "horizon_dist_polar",
                        "Distance",
                        &dist,
                        colour,
                        closed,
                    );
                } else {
                    cartesian_plot(ui, at, "horizon_dist_cart", "Distance", &dist, colour);
                }
            },
        );
    }

    /// `gm_Horizon` at `rect`: the map (tiles as [`Self::with_map_tiles`]) with the station
    /// marker and the horizon route; a press shows the tooltip of the point under the pointer.
    fn draw_map(&mut self, ui: &mut Ui, rect: Rect) {
        let route = self.route();
        if std::mem::take(&mut self.fit) {
            let mut pts = route.clone();
            pts.push(self.pos);
            if let Some((centre, zoom)) = fit_rect(&pts, rect.size()) {
                self.map.recentre(centre, zoom);
            }
        }
        let mut pressed: Option<(Pos2, GPoint)> = None;
        let Self {
            map,
            provider,
            tiles,
            call,
            ..
        } = self;
        // The route under the marker, as GMap draws an overlay's routes before its markers.
        map.show_layers(
            ui,
            "gm_Horizon",
            rect,
            provider,
            tiles,
            call,
            1.0,
            |ui, projector| {
                let line: Vec<Pos2> = route
                    .iter()
                    .map(|p| projector.project(lon_lat(p.lon, p.lat)).to_pos2())
                    .collect();
                if line.len() > 1 {
                    ui.painter().add(Shape::line(line, ROUTE));
                }
                // `gm_Horizon_MouseDown`: any press of the left button on the map.
                // The place of the last press of that button this frame (`press_origin` may be
                // another button's).
                let press = ui.input(|i| {
                    i.events.iter().rev().find_map(|e| match e {
                        egui::Event::PointerButton {
                            pos,
                            button: egui::PointerButton::Primary,
                            pressed: true,
                            ..
                        } => Some(*pos),
                        _ => None,
                    })
                });
                if let Some(at) = press.filter(|p| projector.map_rect().contains(*p)) {
                    if ui.rect_contains_pointer(projector.map_rect()) {
                        let u = projector.unproject(at.to_vec2());
                        pressed = Some((at, GPoint::new(u.y(), u.x())));
                    }
                }
            },
            |_, _| {},
        );
        if let Some((at, point)) = pressed {
            self.press(at, point);
        }
        // `gm_Horizon_MouseUp`, also for a press released in the same frame: the button that
        // ends the frame up ends the press.
        let up = ui.input(|i| i.pointer.primary_released() && !i.pointer.primary_down());
        if up && self.tip.is_some() {
            self.release();
        }
    }

    /// A press at `at` on the map over `point`: the tooltip shows at once; its elevation comes
    /// from the first enabled model of [`POINTER_ORDER`] with data, 0 with none enabled.
    fn press(&mut self, at: Pos2, point: GPoint) {
        let enabled = self.settings.elevation_enabled;
        let elv = if POINTER_ORDER.iter().any(|m| enabled.is_enabled(*m)) {
            self.pointer_elevation
                .ask(point.lat, point.lon, enabled, &POINTER_ORDER);
            None
        } else {
            self.pointer_elevation.clear();
            Some(0.0)
        };
        self.tip = Some(Tip { at, point, elv });
    }

    /// The tooltip of a held press, beside the pointer.
    fn show_tip(&self, ctx: &egui::Context) {
        let (Some(tip), Some(text)) = (&self.tip, self.tooltip()) else {
            return;
        };
        egui::Area::new(egui::Id::unique("horizon_dlg_tip"))
            .order(Order::Tooltip)
            .interactable(false)
            .fixed_pos(tip.at + CURSOR)
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.add(egui::Label::new(text).extend());
                });
            });
    }
}

/// A value with no decimals as .NET `ToString("F0")` shows it: half away from zero, never "-0".
fn whole(m: f64) -> i64 {
    let m = m.round();
    if m == 0.0 {
        0
    } else {
        m as i64
    }
}

/// The client of a group box whose child is docked Fill: 3 pt left, 16 pt top, 3 pt right and
/// bottom (`panel2` in `gb_Options`, `gm_Horizon` in `gb_Map`).
fn inset(group: Rect) -> Rect {
    Rect::from_min_max(group.min + vec2(3.0, 16.0), group.max - vec2(3.0, 3.0))
}

/// `SetZoomToFitRect` (`GMapControl`): the centre of the bounds of `pts` and the largest zoom up
/// to 20 at which they fit a map of `size` (10 pt slack, `GetMaxZoomToFitRect`). Bounds without
/// width or height (a single point) give zoom 10, as GMap (`Core.cs:540`); `None` for no points
/// or no zoom above 0.
fn fit_rect(pts: &[GPoint], size: Vec2) -> Option<(GPoint, f64)> {
    let first = pts.first()?;
    let (mut min_lat, mut max_lat, mut min_lon, mut max_lon) =
        (first.lat, first.lat, first.lon, first.lon);
    for p in pts {
        min_lat = min_lat.min(p.lat);
        max_lat = max_lat.max(p.lat);
        min_lon = min_lon.min(p.lon);
        max_lon = max_lon.max(p.lon);
    }
    let zoom = if max_lat == min_lat || max_lon == min_lon {
        MAP_MAX_ZOOM / 2
    } else {
        let mut zoom = 0;
        for z in 0..=MAP_MAX_ZOOM {
            let (x1, y1) = pixel(max_lat, min_lon, z);
            let (x2, y2) = pixel(min_lat, max_lon, z);
            if x2 - x1 <= f64::from(size.x) + 10.0 && y2 - y1 <= f64::from(size.y) + 10.0 {
                zoom = z;
            } else {
                break;
            }
        }
        zoom
    };
    (zoom > 0).then(|| {
        let centre = GPoint::new((max_lat + min_lat) / 2.0, (max_lon + min_lon) / 2.0);
        (centre, f64::from(zoom))
    })
}

/// The Mercator pixel of `lat`/`lon` at `zoom` (256 pt tiles).
fn pixel(lat: f64, lon: f64, zoom: i32) -> (f64, f64) {
    let size = 256.0 * 2f64.powi(zoom);
    let lat = lat.clamp(-85.051_128_78, 85.051_128_78).to_radians();
    let x = (lon + 180.0) / 360.0 * size;
    let y = (1.0 - (lat.tan() + 1.0 / lat.cos()).ln() / std::f64::consts::PI) / 2.0 * size;
    (x, y)
}

/// A label at its Designer `rect` on one line, in the body font when it then ends before
/// `field` (the text box right of it), else in the small font; the rect grows to the painted
/// text (never below the Designer size, D-004). It records its painted text.
fn grown_label(ui: &mut Ui, name: &str, text: &str, rect: Rect, field: Rect) -> egui::Response {
    let size = |style: TextStyle| {
        let font = style.resolve(ui.style());
        ui.painter()
            .layout_no_wrap(text.to_owned(), font, Color32::WHITE)
            .size()
    };
    let body = size(TextStyle::Body);
    let (rich, painted) = if rect.min.x + body.x <= field.min.x - 2.0 {
        (RichText::new(text), body)
    } else {
        (RichText::new(text).small(), size(TextStyle::Small))
    };
    let rect = Rect::from_min_size(rect.min, rect.size().max(painted.ceil()));
    trace::record(ui, name, Kind::Text, text, rect);
    trace::painted(ui, name, None, |ui| {
        widgets::put_left(ui, rect, egui::Label::new(rich).extend())
    })
}

/// A radio button at its Designer `rect`, grown to the right and down to fit its egui text
/// (never below the Designer size, D-004).
fn grown_radio(ui: &mut Ui, name: &str, text: &str, selected: bool, rect: Rect) -> egui::Response {
    let spacing = ui.spacing();
    let icon = spacing.icon_width + spacing.icon_spacing + 2.0 * spacing.button_padding.x;
    let font = TextStyle::Body.resolve(ui.style());
    let size = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font, Color32::WHITE)
        .size();
    let rect = Rect::from_min_size(
        rect.min,
        vec2(
            rect.width().max((icon + size.x).ceil()),
            rect.height().max(size.y.ceil()),
        ),
    );
    widgets::radio(ui, name, text, selected, rect)
}

/// A plot filling `rect`.
fn plot_ui<R>(ui: &mut Ui, rect: Rect, f: impl FnOnce(&mut Ui) -> R) -> R {
    ui.scope_builder(UiBuilder::new().max_rect(rect), f).inner
}

fn cartesian_plot(
    ui: &mut Ui,
    rect: Rect,
    id: &str,
    name: &str,
    pts: &[(f64, f64)],
    color: Color32,
) {
    let line: Vec<[f64; 2]> = pts.iter().map(|&(x, y)| [x, y]).collect();
    let dark = ui.visuals().dark_mode;
    plot_ui(ui, rect, |ui| {
        Plot::new(id)
            .width(rect.width())
            .height(rect.height())
            .allow_scroll(false)
            .custom_x_axes(vec![palette::chart_axis(
                AxisHints::new_x().label("Bearing [deg]"),
                Axis::X,
                dark,
            )])
            .custom_y_axes(vec![palette::chart_axis(AxisHints::new_y(), Axis::Y, dark)])
            .include_x(0.0)
            .include_x(360.0)
            .show(ui, |pu| {
                pu.line(
                    Line::new(name, PlotPoints::from(line))
                        .color(color)
                        .width(2.0),
                );
            });
    });
}

/// A "nice" ring step (1, 2, 5 times a power of ten) giving about four rings over `span`.
fn ring_step(span: f64) -> f64 {
    let raw = (span / 4.0).max(1e-9);
    let pow = 10f64.powf(raw.log10().floor());
    let f = raw / pow;
    let m = if f <= 1.0 {
        1.0
    } else if f <= 2.0 {
        2.0
    } else if f <= 5.0 {
        5.0
    } else {
        10.0
    };
    m * pow
}

/// Polar chart: bearing clockwise from the top (north), the value as radius. The centre is the
/// smallest value (at most 0), so negative elevation angles stay visible.
fn polar_plot(
    ui: &mut Ui,
    rect: Rect,
    id: &str,
    name: &str,
    pts: &[(f64, f64)],
    color: Color32,
    closed: bool,
) {
    let lo = pts.iter().map(|p| p.1).fold(0.0, f64::min);
    let hi = pts.iter().map(|p| p.1).fold(lo, f64::max);
    let step = ring_step((hi - lo).max(1e-6));
    let first = (lo / step).ceil() as i64;
    let last = (hi / step).ceil() as i64;
    let outer = last as f64 * step - lo;
    let at = |az: f64, r: f64| {
        let a = az.to_radians();
        [r * a.sin(), r * a.cos()]
    };
    let mut curve: Vec<[f64; 2]> = pts.iter().map(|&(az, v)| at(az, v - lo)).collect();
    if closed {
        if let Some(&p) = curve.first() {
            curve.push(p);
        }
    }
    let grid = palette::CHART_POLAR_GRID.of(ui);
    plot_ui(ui, rect, |ui| {
        Plot::new(id)
            .width(rect.width())
            .height(rect.height())
            .data_aspect(1.0)
            .show_axes(false)
            .show_grid(false)
            .allow_scroll(false)
            .show(ui, |pu| {
                for k in first..=last {
                    let v = k as f64 * step;
                    let r = v - lo;
                    if r <= 0.0 {
                        continue;
                    }
                    let ring: Vec<[f64; 2]> = (0..=72).map(|i| at(f64::from(i) * 5.0, r)).collect();
                    pu.line(
                        Line::new("ring", PlotPoints::from(ring))
                            .color(grid)
                            .width(0.5),
                    );
                    let [x, y] = at(135.0, r);
                    pu.text(Text::new(
                        "ring label",
                        PlotPoint::new(x, y),
                        format!("{v:.0}"),
                    ));
                }
                for az in (0..360).step_by(30) {
                    let a = f64::from(az);
                    pu.line(
                        Line::new("spoke", PlotPoints::from(vec![[0.0, 0.0], at(a, outer)]))
                            .color(grid)
                            .width(0.5),
                    );
                    let [x, y] = at(a, outer * 1.1);
                    pu.text(Text::new("bearing", PlotPoint::new(x, y), az.to_string()));
                }
                pu.line(
                    Line::new(name, PlotPoints::from(curve))
                        .color(color)
                        .width(2.0),
                );
            });
    });
}

/// CSV of the horizon as `HorizonDlg.btn_Horizon_Export_Click` writes it: bearing, Eps_Min [deg],
/// distance [km] and ground elevation [m] of the obstacle, 8 decimals.
pub fn horizon_csv(h: &[HorizonPoint; 360]) -> String {
    let sep = CSV_SEPARATOR;
    let mut s = format!("Bearing[deg]{sep}Eps_Min[deg]{sep}Distance[km]{sep}Elevation[m]\n");
    for (i, p) in h.iter().enumerate() {
        s.push_str(&format!(
            "{i}{sep}{:.8}{sep}{:.8}{sep}{:.8}\n",
            p.eps_min / std::f64::consts::PI * 180.0,
            p.dist,
            f64::from(p.elv)
        ));
    }
    s
}

/// Write the CSV to `<data_dir>/Tmp/<file_name>` (an [`export_file_name`]) and return that path,
/// through the shared containment of the exports (`exports::write_tmp`, D-055): `Tmp` is created
/// when missing, a linked `Tmp` or one outside the data directory is refused, and a file or link
/// of that name is replaced, never written through. The error is one line, `<Tmp>: <reason>`
/// (D-058).
pub fn export_csv(
    data_dir: &Path,
    file_name: &str,
    h: &[HorizonPoint; 360],
) -> Result<PathBuf, String> {
    let csv = horizon_csv(h);
    crate::exports::write_tmp(data_dir, file_name, |w| {
        w.write_all(csv.as_bytes()).map(|()| true)
    })?
    .ok_or_else(|| format!("{}: not written", data_dir.join("Tmp").display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fit_rect_centres_and_zooms_to_fit() {
        let pts = [GPoint::new(50.0, 10.0), GPoint::new(51.0, 12.0)];
        let (c, z) = fit_rect(&pts, vec2(759.0, 329.0)).expect("a fit");
        assert_eq!((c.lat, c.lon), (50.5, 11.0));
        // 2° of longitude at zoom 8 is 364 pt, at zoom 9 728 pt; 1° of latitude near 50° at
        // zoom 8 is about 285 pt, at zoom 9 about 570.
        assert_eq!(z, 8.0);
        assert!(fit_rect(&pts[..1], vec2(100.0, 100.0)).is_some_and(|(_, z)| z == 10.0));
    }

    #[test]
    fn whole_rounds_like_dotnet() {
        assert_eq!(whole(321.6), 322);
        assert_eq!(whole(-0.4), 0);
        assert_eq!(whole(2.5), 3);
    }
}
