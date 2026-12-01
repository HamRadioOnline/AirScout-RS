//! `MapStationDlg` (`MapStationDlg.cs`): move a station on the shared station map, at its
//! Designer layout on the shared dialog frame (D-051, D-061).
//!
//! The map is the [`StationMap`] of the wizard's user page: the store-first + HTTP tiles of the
//! main map while it may download, else cache-only (owner 2026-11-30), the magenta
//! locator square, the needle that drags only with a valid call, the whole-step zoom and the
//! scale info. `ValidateDetails` runs after each edit: the locator box follows the position and
//! the map recentres on the locator. `tb_Elevation` shows the ground elevation of the position,
//! looked up off the UI thread in the C# model order ([`ELEVATION_ORDER`]): the dialog asks
//! through [`MapStationDlg::elevation`] and shows only the answer to its latest lookup. The
//! elevation grid overlay (zoom 17 and above, `MapStationDlg.cs:269-424`) is calculated by a job
//! the app runs: the dialog says what it wants ([`MapStationDlg::take_grid_request`]) and draws
//! what arrives ([`MapStationDlg::set_grid`]).

use crate::app::ElevationRequests;
use crate::coverage::{GridRequest, GridState};
use crate::tiles::{self, MapTiles, TileProvider};
use crate::ui::forms::dialog::{self, DesignerDialog};
use crate::ui::forms::geometry::designer_rect;
use crate::ui::forms::trace::{self, Kind};
use crate::ui::forms::widgets;
use crate::ui::options::fields::{fitted_wrapped_label, read_only_text};
use crate::ui::options::stations::{loc_is_valid, station_coordinate, station_text};
use crate::ui::palette::{self, Pair};
use crate::ui::station_map::StationMap;
use as_elevation::ElevationModel;
use as_geo::latlon::{GPoint, GRect};
use as_geo::maidenhead::{self, PositionInRectangle};
use as_settings::{ElevationEnabled, Settings};
use as_stations::callsign;
use eframe::egui::{
    self, vec2, Align2, Color32, FontId, Pos2, Rect, Stroke, StrokeKind, TextEdit, Ui,
};
use walkers::{lon_lat, Projector};

/// The modal id of the dialog.
pub const DIALOG_ID: &str = "map_station_dlg";

/// The Designer caption (`MapStationDlg.Designer.cs`), a visible placeholder.
pub const CAPTION: &str = "MapStationDlg";

/// `ClientSize`.
const CLIENT: egui::Vec2 = vec2(1008.0, 729.0);

/// `label19` (`MapStationDlg.resx`, `\r\n` normalised).
const INTRO: &str = "Update station details here. Exact lat/long values are essential for calculation of the radio horizon.\nUse the lat/lon textboxes for numeric input or enter a valid Maidenhead Locator.\nDrag the needle on the map for exact location. Use mouse wheel or +/- buttons to zoom in and out.";

/// `cb_Options_StationsMap_OverlayElevation.Text`, `\r\n` normalised.
const OVERLAY_LABEL: &str = "Overlay Elevation Grid \n(on zom levels >= 17)";

/// `tsl_Status.Text`: the Designer text stays until the grid job reports.
const STATUS: &str = "Status";

/// `GetElevation` (`MapStationDlg.cs:75-91`): SRTM1, then SRTM3, then GLOBE, each only when
/// enabled.
pub const ELEVATION_ORDER: [ElevationModel; 3] = [
    ElevationModel::Srtm1,
    ElevationModel::Srtm3,
    ElevationModel::Globe,
];

/// A grid cell narrower than this [px] gets no elevation label.
const LABEL_MIN_CELL_PX: f32 = 28.0;

/// What OK writes: only what the user edited, `None` for the rest (a stored setting is never
/// rewritten by a control the user did not edit). `Debug` never shows the position.
#[derive(Clone, Copy, Default, PartialEq)]
pub struct MapStationEdits {
    /// `StationLocation` after an edit that `ValidateDetails` accepted.
    pub position: Option<GPoint>,
    /// `cb_Options_StationsMap_OverlayElevation`, when the user toggled it.
    pub overlay: Option<bool>,
}

impl std::fmt::Debug for MapStationEdits {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        /// Stands in for the position.
        struct Redacted;
        impl std::fmt::Debug for Redacted {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("<redacted>")
            }
        }
        f.debug_struct("MapStationEdits")
            .field("position", &self.position.map(|_| Redacted))
            .field("overlay", &self.overlay)
            .finish()
    }
}

/// What the user did with the dialog this frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MapStationResult {
    Open,
    /// OK (or Enter) with the edits.
    Ok(MapStationEdits),
    /// Cancel, Escape or the ×: nothing is written.
    Cancel,
}

/// The dialog: the station's fields, the map and the elevation lookups.
pub struct MapStationDlg {
    /// `tb_Callsign` (read-only).
    call: String,
    /// `tb_Latitude` / `tb_Longitude`; NaN while the locator box holds no valid locator.
    lat: f64,
    lon: f64,
    /// `tb_Locator`.
    loc: String,
    /// Whether `tb_Locator` had the focus at the end of the last frame (`tb_Locator.Focused`).
    loc_focused: bool,
    small_letters: bool,
    max_length: i32,
    map: StationMap,
    /// `ValidateDetails` asked to recentre the map; done before the next draw.
    recentre: bool,
    provider: TileProvider,
    tiles: MapTiles,
    opacity: f32,
    enabled: ElevationEnabled,
    /// The point elevation lookups of `tb_Elevation`; the owner dispatches
    /// [`ElevationRequests::take`] and offers each answer to [`ElevationRequests::accept`]
    /// ([`Self::set_elevation`]).
    pub elevation: ElevationRequests,
    /// `tb_Elevation.Value` [m].
    elevation_m: f64,
    /// The position of the latest elevation lookup, answered or not; `None` before the first
    /// one and after an invalid position dropped it.
    asked: Option<(f64, f64)>,
    /// `StationLocation` after a user edit that `ValidateDetails` accepted.
    station: Option<GPoint>,
    grid: GridState,
    overlay_edited: bool,
    /// The job the grid wants started or stopped; the app takes it.
    grid_req: Option<GridRequest>,
    /// `tsl_Status`.
    status: String,
}

impl MapStationDlg {
    /// `new MapStationDlg(ld)` (`MapStationDlg.cs:32-62`) for `call` at `lat`/`lon` with the
    /// locator format, the elevation models, the overlay setting, the map provider and the map
    /// opacity of `s` (the Options draft). The map starts at zoom 1; the first `ValidateDetails`
    /// recentres it. The elevation of a valid position is asked at once.
    pub fn new(call: &str, lat: f64, lon: f64, s: &Settings) -> Self {
        let gui = &s.gui;
        let mut dlg = Self {
            call: call.to_owned(),
            lat,
            lon,
            loc: maidenhead::loc_from_lat_lon(
                lat,
                lon,
                gui.locator_small_letters_for_subsquares,
                gui.locator_max_length.clamp(6, 14) / 2,
                gui.locator_auto_length,
            )
            .ok()
            .flatten()
            .unwrap_or_default(),
            loc_focused: false,
            small_letters: gui.locator_small_letters_for_subsquares,
            max_length: gui.locator_max_length,
            map: StationMap::new(),
            recentre: false,
            provider: tiles::provider_by_name(&gui.map_provider, &gui.thunderforest_api_key),
            tiles: MapTiles::default(),
            opacity: gui.map_opacity,
            enabled: s.elevation_enabled,
            elevation: ElevationRequests::default(),
            elevation_m: 0.0,
            asked: None,
            station: None,
            grid: GridState::new(
                gui.stations_map_overlay_elevation,
                s.elevation_enabled.effective_model(),
            ),
            overlay_edited: false,
            grid_req: None,
            status: STATUS.to_owned(),
        };
        // `tb_Elevation.SilentValue = GetElevation(...)`, then `ValidateDetails()`.
        if !dlg.validate(false) && maidenhead::check_lat_lon(lat, lon) {
            dlg.ask_elevation();
        }
        dlg
    }

    /// The tiles of the map: the local store first, and over HTTP like the main map unless
    /// `tiles` is cache-only (the default; without a store the map is then blank).
    pub fn with_map_tiles(mut self, tiles: MapTiles) -> Self {
        self.tiles = tiles;
        self
    }

    /// The tile provider of the map (the app's dialog provider).
    pub fn with_tile_provider(mut self, provider: TileProvider) -> Self {
        self.provider = provider;
        self
    }

    /// The elevation overlay setting and the model the grid reads (the effective one).
    pub fn with_elevation(mut self, overlay: bool, model: ElevationModel) -> Self {
        self.grid = GridState::new(overlay, model);
        self
    }

    /// The overlay check box.
    pub fn overlay(&self) -> bool {
        self.grid.overlay()
    }

    /// The position the fields show (`tb_Latitude`, `tb_Longitude`).
    pub fn position(&self) -> GPoint {
        GPoint::new(self.lat, self.lon)
    }

    /// Zoom the map to `zoom`, keeping its centre.
    pub fn set_zoom(&mut self, zoom: f64) {
        let centre = self.map.center();
        self.map.recentre(centre, zoom);
    }

    /// The map zoom. Test hook.
    #[doc(hidden)]
    pub fn zoom(&self) -> f64 {
        self.map.zoom()
    }

    /// The map centre. Test hook.
    #[doc(hidden)]
    pub fn map_center(&self) -> GPoint {
        self.map.center()
    }

    /// The `tb_Locator` text. Test hook.
    #[doc(hidden)]
    pub fn locator_text(&self) -> String {
        self.loc.clone()
    }

    /// The locator square as `[min_lat, min_lon, max_lat, max_lon]`. Test hook.
    #[doc(hidden)]
    pub fn square(&self) -> Option<[f64; 4]> {
        self.map.square()
    }

    /// The `tb_Locator` (background, text): PaleGreen when the position is more precise than
    /// its 6-character locator, else FloralWhite (`MapStationDlg.cs:98-108`). Test hook too.
    #[doc(hidden)]
    pub fn locator_fill(&self) -> (Pair, Pair) {
        if matches!(maidenhead::is_precise(self.lat, self.lon, 3), Ok(true)) {
            (palette::VALID_BG, palette::VALID_TEXT)
        } else {
            (palette::FIELD_BG, palette::FIELD_TEXT)
        }
    }

    /// The `tb_Elevation` text: the value with no decimals (`FormatSpecifier = "F0"`). Test hook
    /// too.
    #[doc(hidden)]
    pub fn elevation_text(&self) -> String {
        // .NET rounds half away from zero, as `f64::round` does; never "-0".
        let m = self.elevation_m.round();
        format!("{:.0}", if m == 0.0 { 0.0 } else { m })
    }

    /// An elevation answer that [`ElevationRequests::accept`] took.
    pub fn set_elevation(&mut self, m: f64) {
        self.elevation_m = m;
    }

    /// The job to start (a newer one supersedes the older) or to cancel, since the last call.
    pub fn take_grid_request(&mut self) -> Option<GridRequest> {
        self.grid_req.take()
    }

    /// The grid job's answer.
    pub fn set_grid(&mut self, cells: Vec<(GRect, i16)>) {
        self.grid.set_cells(cells);
        self.status = "Calculating elevation grid finished.".into();
    }

    pub fn grid_failed(&mut self, text: &str) {
        self.status = format!("elevation grid: {text}");
    }

    pub fn grid_cells(&self) -> &[(GRect, i16)] {
        self.grid.cells()
    }

    /// `GetElevation` for the position, off the UI thread. The C# looks the elevation up again
    /// on every accepted edit; the answer for an unchanged position is the same, so a lookup is
    /// queued only when the position differs from the latest asked one.
    fn ask_elevation(&mut self) {
        let at = (self.lat, self.lon);
        if self.asked.is_some_and(|(lat, lon)| {
            lat.to_bits() == at.0.to_bits() && lon.to_bits() == at.1.to_bits()
        }) {
            return;
        }
        self.asked = Some(at);
        self.elevation
            .ask(self.lat, self.lon, self.enabled, &ELEVATION_ORDER);
    }

    /// `ValidateDetails` (`MapStationDlg.cs:94-171`). With a valid position the locator box
    /// follows it (auto length, unless the box is being edited), the needle and the locator
    /// square of the box move, and, unless the needle is being dragged, the next draw recentres
    /// the map. With a valid call, a valid locator and a position, `StationLocation` takes the
    /// position (only after a user `edit`) and its elevation is asked (when the position
    /// changed). A position is valid only in range (-90..=90, -180..=180). Without a valid
    /// locator and position the outstanding lookup is dropped, so a late answer leaves
    /// `tb_Elevation` as it is. Returns whether the position was accepted.
    fn validate(&mut self, edit: bool) -> bool {
        let (lat, lon) = (self.lat, self.lon);
        if maidenhead::check_lat_lon(lat, lon) {
            if !self.loc_focused {
                if let Ok(Some(loc)) = maidenhead::loc_from_lat_lon(
                    lat,
                    lon,
                    self.small_letters,
                    self.max_length.clamp(6, 14) / 2,
                    true,
                ) {
                    self.loc = loc;
                }
            }
            let square = maidenhead::bounds_from_loc(self.loc.trim())
                .ok()
                .map(|b| [b.min_lat, b.min_lon, b.max_lat, b.max_lon]);
            self.map.set_position(GPoint::new(lat, lon), square);
            if !self.map.dragging() {
                self.recentre = true;
            }
        }
        // `DoubleTextBox.SilentValue` ignores a value out of its bounds (`CheckBounds`,
        // `SpecialTextBoxes.cs:534-559`, set from `MapStationDlg.cs:56-57`) and keeps its
        // previous one, at first the Designer position (`MapStationDlg.Designer.cs:196,210`),
        // which `ValidateDetails` copies into `StationLocation` (`MapStationDlg.cs:158-161`);
        // the port takes no position instead.
        let valid_position =
            maidenhead::check(self.loc.trim()) && maidenhead::check_lat_lon(lat, lon);
        if callsign::check(&self.call) && valid_position {
            if edit {
                self.station = Some(GPoint::new(lat, lon));
            }
            self.ask_elevation();
            return true;
        }
        if !valid_position {
            self.elevation.clear();
            self.asked = None;
        }
        false
    }

    /// The recentre of `ValidateDetails` (`MapStationDlg.cs:136-155`), once after it asked for
    /// one: the centre of the position's locator (auto length) and zoom 12, 15 or 17 for a 6, 8
    /// or 10 character locator; other lengths keep the zoom.
    fn apply_recentre(&mut self) {
        if !std::mem::take(&mut self.recentre) {
            return;
        }
        let Ok(Some(loc)) = maidenhead::loc_from_lat_lon(
            self.lat,
            self.lon,
            self.small_letters,
            self.max_length.clamp(6, 14) / 2,
            true,
        ) else {
            return;
        };
        let Ok((mlat, mlon)) =
            maidenhead::lat_lon_from_loc(&loc, PositionInRectangle::MiddleMiddle)
        else {
            return;
        };
        let zoom = match loc.len() {
            6 => 12.0,
            8 => 15.0,
            10 => 17.0,
            _ => self.map.zoom(),
        };
        self.map.recentre(GPoint::new(mlat, mlon), zoom);
    }

    /// `tb_Latitude_TextChanged` / `tb_Longitude_TextChanged`: the typed position.
    fn edit_position(&mut self, lat: f64, lon: f64) {
        self.lat = lat;
        self.lon = lon;
        self.validate(true);
    }

    /// `tb_Locator_TextChanged` while the box is focused (`MapStationDlg.cs:187-207`): a valid
    /// locator of at least six characters moves the position to its centre, any other text
    /// clears it.
    fn edit_locator(&mut self, text: String) {
        (self.lat, self.lon) =
            maidenhead::lat_lon_from_loc(text.trim(), PositionInRectangle::MiddleMiddle)
                .ok()
                .filter(|_| loc_is_valid(&text))
                .unwrap_or((f64::NAN, f64::NAN));
        self.loc = text;
        self.validate(true);
    }

    /// The needle was dragged to `p` with a valid call (`gm_Callsign_MouseMove`,
    /// `MapStationDlg.cs:219-235`), clamped to the valid range; a non-finite point is ignored.
    pub fn drag_needle(&mut self, p: GPoint) {
        if !p.lat.is_finite() || !p.lon.is_finite() {
            return;
        }
        self.edit_position(
            p.lat.clamp(-89.999_999, 89.999_999),
            p.lon.clamp(-180.0, 179.999_999),
        );
    }

    /// What OK writes now.
    fn edits(&self) -> MapStationEdits {
        MapStationEdits {
            position: self.station,
            overlay: self.overlay_edited.then_some(self.grid.overlay()),
        }
    }

    /// Draw the dialog at its Designer layout (1008×729). OK and Enter (the `AcceptButton`) give
    /// [`Self::edits`], read after every control took this pass's input; Cancel, Escape (the
    /// `CancelButton`) and the × cancel.
    pub fn show(&mut self, ctx: &egui::Context) -> MapStationResult {
        self.apply_recentre();
        let ((ok, cancel), input) = DesignerDialog::new(DIALOG_ID, CAPTION, CLIENT)
            .accept_button(true)
            .cancel_button(true)
            .show(ctx, |ui, client| self.body(ui, client.rect));
        if ok || input.enter {
            self.map.stop_dragging();
            MapStationResult::Ok(self.edits())
        } else if cancel || input.escape || input.close {
            self.map.stop_dragging();
            MapStationResult::Cancel
        } else {
            MapStationResult::Open
        }
    }

    /// The client `r`, in Designer TabIndex order: `gm_Callsign` (29), `tb_Callsign` (30),
    /// `tb_Latitude` (32), `tb_Longitude` (33), `tb_Locator` (35), `btn_Zoom_In` (39),
    /// `btn_Zoom_Out` (40), `tb_Zoom` (41), `btn_Cancel` (44), `btn_OK` (45), `tb_Elevation`
    /// (48), `cb_Options_StationsMap_OverlayElevation` (51); the labels before the fields they
    /// caption. Returns whether OK and Cancel were clicked.
    fn body(&mut self, ui: &mut Ui, r: Rect) -> (bool, bool) {
        // `gm_Callsign`: the needle drag's start, tooltip and stop are kept by the map.
        let Self {
            map,
            provider,
            tiles,
            call,
            opacity,
            grid,
            grid_req,
            status,
            ..
        } = self;
        let drag = map.show_with(
            ui,
            "gm_Callsign",
            designer_rect(r, [15, 87], [760, 617]),
            provider,
            tiles,
            call,
            *opacity,
            |ui, projector| elevation_grid(ui, projector, grid, grid_req, status),
        );
        if let Some(p) = drag.to {
            self.drag_needle(p);
        }

        fitted_wrapped_label(ui, "label19", INTRO, designer_rect(r, [12, 9], [702, 60]));
        let call_caption = grown_label(ui, "label8", "Callsign:", r, [801, 117], [46, 13]);
        let loc_caption = grown_label(ui, "label11", "Locator:", r, [801, 144], [46, 13]);
        let lat_caption = grown_label(ui, "label9", "Latitude:", r, [801, 172], [48, 13]);
        let lon_caption = grown_label(ui, "label10", "Longitude:", r, [801, 201], [57, 13]);
        let field = |y| designer_rect(r, [875, y], [107, 21]);

        read_only_text(ui, "tb_Callsign", &self.call, field(113)).labelled_by(call_caption.id);

        // `tb_Latitude` / `tb_Longitude`: a stored value outside the range, or with more
        // decimals than the box shows, is kept until the user types.
        let (mut lat, mut lon) = (self.lat, self.lon);
        let lat_changed =
            station_coordinate(ui, "tb_Latitude", &mut lat, 90.0, field(167), lat_caption);
        let lon_changed =
            station_coordinate(ui, "tb_Longitude", &mut lon, 180.0, field(197), lon_caption);
        if lat_changed || lon_changed {
            self.edit_position(lat, lon);
            ui.ctx().request_repaint();
        }

        let fill = self.locator_fill();
        let mut loc = self.loc.clone();
        let response = station_text(
            ui,
            "tb_Locator",
            &mut loc,
            loc_is_valid(&self.loc),
            field(140),
            loc_caption,
            Some(fill),
        );
        // A single-line box: Enter in it is the dialog's Enter (the `AcceptButton`).
        dialog::note_single_line(ui.ctx(), response.id);
        self.loc_focused = response.has_focus();
        if response.changed() {
            self.edit_locator(loc);
            ui.ctx().request_repaint();
        }

        // `btn_Zoom_In_Click` / `btn_Zoom_Out_Click` (`MapStationDlg.cs:257-267`).
        let zoom_in = designer_rect(r, [875, 345], [30, 25]);
        let zoom_caption = grown_label(ui, "label18", "Map Zoom:", r, [801, 352], [61, 13]);
        if widgets::button(ui, "btn_Zoom_In", "+", zoom_in).clicked() {
            self.map.zoom_in();
        }
        if widgets::button(
            ui,
            "btn_Zoom_Out",
            "-",
            designer_rect(r, [952, 345], [30, 25]),
        )
        .clicked()
        {
            self.map.zoom_out();
        }
        // `gm_Callsign_OnMapZoomChanged`: `Zoom.ToString()`; FloralWhite and read-only (D-048).
        let rect = designer_rect(r, [914, 346], [30, 20]);
        let text = format!("{}", self.map.zoom());
        trace::record(ui, "tb_Zoom", Kind::Text, "", rect);
        let mut shown = text.as_str();
        widgets::single_line(
            ui,
            rect,
            TextEdit::singleline(&mut shown)
                .id_salt("tb_Zoom")
                .background_color(palette::FIELD_BG.of(ui))
                .text_color(palette::FIELD_TEXT.of(ui))
                .desired_width(rect.width())
                .min_size(rect.size()),
        )
        .labelled_by(zoom_caption.id);

        let cancel = widgets::button(
            ui,
            "btn_Cancel",
            "Cancel",
            designer_rect(r, [804, 665], [75, 23]),
        )
        .clicked();
        let ok =
            widgets::button(ui, "btn_OK", "OK", designer_rect(r, [907, 665], [75, 23])).clicked();

        let elevation_caption = grown_label(ui, "label1", "Elevation:", r, [801, 228], [54, 13]);
        read_only_text(
            ui,
            "tb_Elevation",
            &self.elevation_text(),
            designer_rect(r, [875, 223], [53, 21]),
        )
        .labelled_by(elevation_caption.id);
        grown_label(ui, "label2", "m asl", r, [938, 227], [31, 13]);

        widgets::status_strip(
            ui,
            "ss_Main",
            "tsl_Status",
            &self.status,
            designer_rect(r, [0, 707], [1008, 22]),
        );

        // `cb_Options_StationsMap_OverlayElevation_CheckedChanged` → `ShowElevationGrid`: the
        // grid follows on the next draw of the map. The box edits the dialog's own copy.
        let mut on = self.grid.overlay();
        if grown_checkbox(
            ui,
            "cb_Options_StationsMap_OverlayElevation",
            OVERLAY_LABEL,
            &mut on,
            designer_rect(r, [804, 267], [178, 46]),
        )
        .changed()
        {
            self.grid.set_overlay(on);
            self.overlay_edited = true;
            ui.ctx().request_repaint();
        }
        (ok, cancel)
    }
}

/// The `Elevationgrid` overlay over the map's view (`ShowElevationGrid`,
/// `bw_Elevationgrid_DoWork`): the grid job follows the view and the zoom, and the cells of the
/// view are drawn.
fn elevation_grid(
    ui: &Ui,
    projector: &Projector<'_>,
    grid: &mut GridState,
    grid_req: &mut Option<GridRequest>,
    status: &mut String,
) {
    let rect = projector.map_rect();
    let tl = projector.unproject(rect.left_top().to_vec2());
    let br = projector.unproject(rect.right_bottom().to_vec2());
    let view = GRect::new(br.y(), tl.x(), tl.y(), br.x());
    if let Some(r) = grid.update(view, projector.zoom()) {
        if matches!(r, GridRequest::Run { .. }) {
            *status = "Calculating elevation grid...".into();
        }
        *grid_req = Some(r);
    }
    let to_pos = |p: GPoint| -> Pos2 { projector.project(lon_lat(p.lon, p.lat)).to_pos2() };
    draw_grid(ui, &grid.visible(view), &to_pos, rect);
}

/// The cells of the grid: filled and stroked in their colour at alpha 100, with the elevation
/// as black text in the middle (`bw_Elevationgrid_DoWork`, `GMapTextPolygon.OnRender`); dark:
/// white text on a dark backing.
fn draw_grid(
    ui: &Ui,
    cells: &[crate::coverage::GridCell],
    to_pos: &dyn Fn(GPoint) -> Pos2,
    clip: Rect,
) {
    let painter = ui.painter();
    for c in cells {
        let r = Rect::from_two_pos(
            to_pos(GPoint::new(c.rect.max_lat, c.rect.min_lon)),
            to_pos(GPoint::new(c.rect.min_lat, c.rect.max_lon)),
        );
        if !r.intersects(clip) {
            continue;
        }
        let [red, green, blue] = c.colour;
        let col = Color32::from_rgba_unmultiplied(red, green, blue, 100);
        painter.rect_filled(r, 0.0, col);
        painter.rect_stroke(r, 0.0, Stroke::new(1.0, col), StrokeKind::Middle);
        if r.width() >= LABEL_MIN_CELL_PX {
            let ink = palette::MAP_ELEVATION_TEXT.of(ui);
            let galley =
                painter.layout_no_wrap(format!("{} m", c.elv), FontId::proportional(9.0), ink);
            let at = Align2::CENTER_CENTER.anchor_size(r.center(), galley.size());
            let backing = palette::MAP_LABEL_BACKING.of(ui);
            if backing != Color32::TRANSPARENT {
                painter.rect_filled(at.expand(2.0), 2.0, backing);
            }
            painter.galley(at.min, galley, ink);
        }
    }
}

/// A label at its Designer `at`/`size` in `r`, grown to fit its egui text on one line (never
/// below the Designer size, D-004). It records its painted text.
fn grown_label(
    ui: &mut Ui,
    name: &str,
    text: &str,
    r: Rect,
    at: [i32; 2],
    size: [i32; 2],
) -> egui::Response {
    let rect = designer_rect(r, at, size);
    let font = egui::TextStyle::Body.resolve(ui.style());
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font, Color32::WHITE);
    let rect = Rect::from_min_size(rect.min, rect.size().max(galley.size().ceil()));
    widgets::label(ui, name, text, rect)
}

/// A check box at its Designer `rect`, left-aligned, grown to the right and down to fit its
/// egui text (never below the Designer size, D-004). It records its painted text.
fn grown_checkbox(
    ui: &mut Ui,
    name: &str,
    text: &str,
    value: &mut bool,
    rect: Rect,
) -> egui::Response {
    let spacing = ui.spacing();
    let icon = spacing.icon_width + spacing.icon_spacing + 2.0 * spacing.button_padding.x;
    let font = egui::TextStyle::Body.resolve(ui.style());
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
    trace::record(ui, name, Kind::Text, text, rect);
    trace::painted(ui, name, None, |ui| {
        widgets::put_left(ui, rect, egui::Checkbox::new(value, text))
    })
}

#[cfg(test)]
mod tests {
    use super::MapStationDlg;
    use as_settings::Settings;

    /// Review Important 5: the elevation labels read on every colour of the elevation ramp
    /// over dark tiles; light mode keeps them black on the cells alone.
    #[test]
    fn elevation_labels_read_on_dark_tiles() {
        use crate::coverage::GridCell;
        use crate::ui::palette::on_tiles::{dark_grounds, painted};
        use as_geo::latlon::{GPoint, GRect};
        use eframe::egui::{pos2, Color32, Pos2, Rect, Theme, Ui};
        // The stops of the elevation ramp (`as_elevation::palette`).
        let ramp: [[u8; 3]; 7] = [
            [0, 97, 71],
            [16, 122, 47],
            [232, 215, 125],
            [161, 67, 0],
            [158, 0, 0],
            [110, 110, 110],
            [255, 255, 255],
        ];
        let cells: Vec<GridCell> = (0..ramp.len())
            .map(|i| GridCell {
                rect: GRect::new(0.0, i as f64, 1.0, i as f64 + 1.0),
                elv: 1234,
                colour: ramp[i],
            })
            .collect();
        let to_pos =
            |p: GPoint| -> Pos2 { pos2(10.0 + p.lon as f32 * 60.0, 300.0 - p.lat as f32 * 60.0) };
        let paint = |ui: &Ui, map: Rect| super::draw_grid(ui, &cells, &to_pos, map);
        for ground in dark_grounds() {
            let ink = painted(Theme::Dark, ground, &paint);
            let texts: Vec<_> = ink.iter().filter(|i| i.text.is_some()).collect();
            assert_eq!(texts.len(), ramp.len(), "{ink:?}");
            for i in texts {
                assert!(i.ratio >= 4.5, "{i:?} on {ground:?}");
            }
        }
        let light = painted(Theme::Light, Color32::WHITE, &paint);
        let texts: Vec<_> = light.iter().filter(|i| i.text.is_some()).collect();
        assert_eq!(texts.len(), ramp.len());
        assert!(texts.iter().all(|i| i.raw == Color32::BLACK), "{texts:?}");
    }

    /// A stored position out of range is no position, also with a valid locator: the C#
    /// `DoubleTextBox.SilentValue` ignores it (`CheckBounds`, `SpecialTextBoxes.cs:534-559`)
    /// and keeps its previous value, at first the Designer position
    /// (`MapStationDlg.Designer.cs:196,210`), which `ValidateDetails` copies
    /// (`MapStationDlg.cs:158-161`); the port takes no position and OK writes none.
    #[test]
    fn validate_refuses_an_out_of_range_position() {
        for (lat, lon) in [(95.0, 10.0), (50.0, 181.25)] {
            let mut dlg = MapStationDlg::new("TE1ST", lat, lon, &Settings::default());
            dlg.loc = "JO50AA".to_owned();
            assert!(!dlg.validate(true), "{lat} {lon}");
            assert_eq!(dlg.edits().position, None, "{lat} {lon}");
        }
        // a position in range with the same locator is taken
        let mut dlg = MapStationDlg::new("TE1ST", 50.0, 10.0, &Settings::default());
        dlg.loc = "JO50AA".to_owned();
        dlg.loc_focused = true;
        assert!(dlg.validate(true));
        assert!(dlg.edits().position.is_some());
    }
}
