//! The station map of the wizard's `gm_Callsign` (`FirstRunWizard.cs:1127-1394`), shared with
//! the dialogs that place a station on a map: the camera, the basemap, the locator square, the
//! needle and its drag, the whole-step zoom and the scale bars. The basemap comes from the
//! caller's [`MapTiles`]: in the dialogs and the first-run wizard the main map's store-first +
//! HTTP layer while the main map may download (owner 2026-11-30, D-046), else only the locally
//! cached tiles, opening no socket.

use crate::tiles::{MapLayer, MapTiles, TileProvider};
use crate::ui::forms::trace;
use crate::ui::forms::widgets;
use crate::ui::palette;
use as_geo::latlon::GPoint;
use as_stations::callsign;
use eframe::egui::{
    self, Color32, DragPanButtons, FontId, MouseWheelUnit, PointerButton, Pos2, Rect, Sense, Shape,
    Stroke, Ui, Vec2, ViewportCommand,
};
use walkers::{lon_lat, Map, MapMemory, Projector};

/// The needle's hover text without a valid call (`gm_Callsign_MouseMove`,
/// `FirstRunWizard.cs:1309-1313`).
const NO_CALL: &str = "Please enter a valid callsign first.";

/// `gm_Callsign.MaxZoom` (`FirstRunWizard.cs:165`); `MinZoom` is 0.
const MAX_ZOOM: f64 = 20.0;

/// The locator square: magenta, 3 pt, no fill (`FirstRunWizard.cs:1174-1176`).
const SQUARE: Stroke = Stroke {
    width: 3.0,
    color: Color32::from_rgb(255, 0, 255),
};

/// `gm_Callsign.ScalePen`: black, 3 pt (`FirstRunWizard.cs:170`).
const SCALE_PEN: Stroke = Stroke {
    width: 3.0,
    color: Color32::BLACK,
};

/// `PureProjection.Axis` of the Mercator projection (WGS-84 semi-major axis, metres).
const AXIS: f64 = 6_378_137.0;

/// The needle (`GMarkerGoogleType.red_dot`): a red head on a stem that stands on the position.
const NEEDLE_RED: Color32 = Color32::from_rgb(220, 40, 40);
const NEEDLE_HEAD_R: f32 = 6.0;
const NEEDLE_STEM: f32 = 14.0;

/// A station map: the camera, the basemap and the needle drag.
pub(crate) struct StationMap {
    memory: MapMemory,
    layer: MapLayer,
    /// A drag that started on the needle is running (`IsDraggingMarker`): the map neither
    /// pans nor recentres.
    dragging: bool,
    /// `UserPos`: where the needle stands as `(lat, lon)`. It starts at (0, 0) and moves only
    /// with a valid position (`FirstRunWizard.cs:38, 1177`).
    needle: (f64, f64),
    /// `Callsignpolygons`: the locator square as `[min_lat, min_lon, max_lat, max_lon]`, set
    /// only with a valid position (`FirstRunWizard.cs:1162-1176`).
    square: Option<[f64; 4]>,
    /// `UserPos.ToolTipText`: none until a drag on the needle sets it
    /// (`FirstRunWizard.cs:1289-1314`).
    tip: Option<String>,
    /// Wheel scrolling in points not yet counted as a step.
    wheel_points: f32,
    /// `Core.mouseLastZoom`: where the pointer stood at the last wheel step that took the
    /// point under it; cleared by a zoom that is not a wheel step (`Core.cs:681`).
    last_wheel: Option<Pos2>,
    /// `Core.position` that a wheel step at the zoom limit set without moving the camera
    /// (`GMapControl.cs:2418-2423`): the next zoom change centres on it (`Core.cs:104-134`); a pan
    /// or a recentre replaces it.
    held: Option<walkers::Position>,
    /// The scale bar labels drawn in the last frame.
    scale: Vec<&'static str>,
    /// A needle that never drags and always shows this hover text (`gm_Horizon`'s marker, whose
    /// `ToolTipText` is the call); `None` for the draggable needle.
    fixed: Option<String>,
}

/// What the needle did this frame. [`StationMap::show`] has already applied `started`, `tip`
/// and `stopped` to the map; the caller moves the position to `to`.
#[derive(Default)]
pub(crate) struct NeedleDrag {
    pub(crate) started: bool,
    /// Where a drag with a valid call moved the position.
    pub(crate) to: Option<GPoint>,
    /// The tooltip a running drag set.
    pub(crate) tip: Option<String>,
    pub(crate) stopped: bool,
}

impl StationMap {
    /// `gm_Callsign.Zoom = 1` at load (`FirstRunWizard.cs:166`), over (0, 0) until a valid
    /// position recentres it.
    pub(crate) fn new() -> Self {
        let mut memory = MapMemory::default();
        let _ = memory.set_zoom(1.0);
        Self {
            memory,
            layer: MapLayer::default(),
            dragging: false,
            needle: (0.0, 0.0),
            square: None,
            tip: None,
            wheel_points: 0.0,
            last_wheel: None,
            held: None,
            scale: Vec::new(),
            fixed: None,
        }
    }

    /// Make the needle a plain marker: it never drags, and hovering it shows `tip`
    /// (`GMarkerGoogle.ToolTipText`).
    pub(crate) fn fix_needle(&mut self, tip: &str) {
        self.fixed = Some(tip.to_owned());
        self.dragging = false;
    }

    /// Whether a basemap layer exists (with a local tile store or the HTTP source).
    pub(crate) fn has_tile_layer(&self) -> bool {
        self.layer.is_some()
    }

    /// Whether a drag that started on the needle is running.
    pub(crate) fn dragging(&self) -> bool {
        self.dragging
    }

    /// End a running needle drag, as the page or dialog is left.
    pub(crate) fn stop_dragging(&mut self) {
        self.dragging = false;
    }

    /// Put the needle on `pos` and the locator square on `square` (`[min_lat, min_lon,
    /// max_lat, max_lon]`, `None` for none).
    pub(crate) fn set_position(&mut self, pos: GPoint, square: Option<[f64; 4]>) {
        self.needle = (pos.lat, pos.lon);
        self.square = square;
    }

    /// Where the needle stands, as `(lat, lon)`.
    pub(crate) fn needle(&self) -> (f64, f64) {
        self.needle
    }

    /// The locator square as `[min_lat, min_lon, max_lat, max_lon]`.
    pub(crate) fn square(&self) -> Option<[f64; 4]> {
        self.square
    }

    /// The scale bar labels drawn in the last frame.
    pub(crate) fn scale_labels(&self) -> Vec<&'static str> {
        self.scale.clone()
    }

    /// The camera's detached centre as `(lon, lat)` and its zoom.
    pub(crate) fn camera(&self) -> (Option<(f64, f64)>, f64) {
        (
            self.memory.detached().map(|p| (p.x(), p.y())),
            self.memory.zoom(),
        )
    }

    /// The map centre: the detached centre, else (0, 0), which the map shows until it is
    /// recentred or panned.
    pub(crate) fn center(&self) -> GPoint {
        let (lon, lat) = self.camera().0.unwrap_or((0.0, 0.0));
        GPoint::new(lat, lon)
    }

    /// The current zoom.
    pub(crate) fn zoom(&self) -> f64 {
        self.memory.zoom()
    }

    /// Centre the camera at `(lon, lat)` with `zoom`, as a pan and a zoom by the user do.
    pub(crate) fn move_camera(&mut self, lon: f64, lat: f64, zoom: f64) {
        self.memory.center_at(lon_lat(lon, lat));
        let _ = self.memory.set_zoom(zoom);
        self.held = None;
    }

    /// Centre the map on `center` and zoom to `zoom` as a zoom that is not a wheel step
    /// (`gm_Callsign.Position = ...; gm_Callsign.Zoom = ...`, `FirstRunWizard.cs:1180-1197`).
    /// The current zoom keeps the zoom.
    pub(crate) fn recentre(&mut self, center: GPoint, zoom: f64) {
        self.memory.center_at(lon_lat(center.lon, center.lat));
        self.held = None;
        self.zoom_to(zoom);
    }

    /// A zoom change that is not a wheel step (`gm_Callsign.Zoom = ...`).
    fn zoom_to(&mut self, to: f64) {
        zoom_on(
            &mut self.memory,
            &mut self.held,
            &mut self.last_wheel,
            to,
            false,
        );
    }

    /// `btn_Zoom_In_Click`: one step up while below 20.
    pub(crate) fn zoom_in(&mut self) {
        let zoom = self.memory.zoom();
        if zoom < MAX_ZOOM {
            self.zoom_to((zoom + 1.0).min(MAX_ZOOM));
        }
    }

    /// `btn_Zoom_Out_Click`: one step down while above 0.
    pub(crate) fn zoom_out(&mut self) {
        let zoom = self.memory.zoom();
        if zoom > 0.0 {
            self.zoom_to((zoom - 1.0).max(0.0));
        }
    }

    /// The map `name` at `rect`: the basemap from `source` at `opacity` (its provider: the
    /// app's committed one for [`MapTiles::like_main_map`], else `provider`), the locator square,
    /// the needle, the scale info and the provider credit as on the main map. A left-button drag that starts on the
    /// needle moves it only with a valid `call` and sets its tooltip; meanwhile the map does not
    /// pan. The plain wheel zooms in whole steps within `0..=20` around the point under the
    /// pointer. The drag's start, tooltip and stop are applied here; the caller moves the
    /// position to the returned `to`.
    // The map's inputs are the wizard's draft fields of today; they stay separate parameters.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn show(
        &mut self,
        ui: &mut Ui,
        name: &str,
        rect: Rect,
        provider: &TileProvider,
        source: &MapTiles,
        call: &str,
        opacity: f32,
    ) -> NeedleDrag {
        self.show_with(ui, name, rect, provider, source, call, opacity, |_, _| {})
    }

    /// [`Self::show`] with an `overlay` painted over the needle, before the scale info, with the
    /// map's projector (the `Elevationgrid` overlay of `MapStationDlg`, which GMap draws after
    /// the polygons and the markers).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn show_with(
        &mut self,
        ui: &mut Ui,
        name: &str,
        rect: Rect,
        provider: &TileProvider,
        source: &MapTiles,
        call: &str,
        opacity: f32,
        overlay: impl FnOnce(&Ui, &Projector<'_>),
    ) -> NeedleDrag {
        self.show_layers(
            ui,
            name,
            rect,
            provider,
            source,
            call,
            opacity,
            |_, _| {},
            overlay,
        )
    }

    /// [`Self::show_with`] with also an `underlay` painted under the needle, with the map's
    /// projector (the routes of a GMap overlay, which GMap draws before its markers: the
    /// horizon route of `HorizonDlg`).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn show_layers(
        &mut self,
        ui: &mut Ui,
        name: &str,
        rect: Rect,
        provider: &TileProvider,
        source: &MapTiles,
        call: &str,
        opacity: f32,
        underlay: impl FnOnce(&Ui, &Projector<'_>),
        overlay: impl FnOnce(&Ui, &Projector<'_>),
    ) -> NeedleDrag {
        self.layer.update(ui, name, source, provider.clone());
        let drag = self.draw(ui, name, rect, call, opacity, underlay, overlay);
        if drag.started {
            self.dragging = true;
        }
        if let Some(tip) = &drag.tip {
            self.tip = Some(tip.clone());
        }
        if drag.stopped {
            self.dragging = false;
        }
        drag
    }

    /// The drawing and the input of [`Self::show`].
    #[allow(clippy::too_many_arguments)]
    fn draw(
        &mut self,
        ui: &mut Ui,
        name: &str,
        rect: Rect,
        call: &str,
        opacity: f32,
        underlay: impl FnOnce(&Ui, &Projector<'_>),
        overlay: impl FnOnce(&Ui, &Projector<'_>),
    ) -> NeedleDrag {
        let valid_call = callsign::check(call);
        let credit = self.layer.credit();
        // The ink over the map: for the drawn tiles, or the theme's without a layer.
        let tiles_dark = self
            .layer
            .tiles_dark()
            .unwrap_or_else(|| ui.visuals().dark_mode);
        let Self {
            memory,
            layer,
            dragging,
            needle,
            square,
            tip,
            wheel_points,
            last_wheel,
            held,
            scale,
            fixed,
            ..
        } = self;
        let dragging = *dragging;
        let (needle, square) = (*needle, *square);
        let tip = fixed.clone().or_else(|| tip.clone());
        // A fixed marker only shows its hover text; the map under it pans.
        let needle_sense = if fixed.is_some() {
            Sense::hover()
        } else {
            Sense::drag()
        };
        let mut drag = NeedleDrag::default();
        // Wheel steps of this frame over the map, `true` for up (one per notch; pixel scrolling
        // counts one per line height). `IgnoreMarkerOnMouseWheel`: also over the needle; not
        // while the map is panned (`!Core.IsDragging`).
        let mut steps: Vec<bool> = Vec::new();
        let pointer = ui.input(|i| i.pointer.hover_pos());
        let map_dragging = ui.input(|i| i.pointer.is_decidedly_dragging()) && !dragging;
        if ui.rect_contains_pointer(rect) && !map_dragging {
            let line = ui
                .ctx()
                .options(|o| o.input_options.line_scroll_speed)
                .max(1.0);
            for (unit, dy) in ui.input(|i| {
                i.events
                    .iter()
                    .filter_map(|e| match e {
                        egui::Event::MouseWheel { unit, delta, .. } => Some((*unit, delta.y)),
                        _ => None,
                    })
                    .collect::<Vec<_>>()
            }) {
                match unit {
                    MouseWheelUnit::Point => {
                        *wheel_points += dy;
                        while wheel_points.abs() >= line {
                            steps.push(*wheel_points > 0.0);
                            *wheel_points -= line.copysign(*wheel_points);
                        }
                    }
                    MouseWheelUnit::Line | MouseWheelUnit::Page => {
                        if dy != 0.0 {
                            steps.push(dy > 0.0);
                        }
                    }
                }
            }
            // The map uses the wheel; nothing around it scrolls.
            ui.input_mut(|i| i.smooth_scroll_delta = Vec2::ZERO);
        }
        let mut under: Option<(Pos2, walkers::Position)> = None;
        let camera = memory.detached();
        let needle_id = format!("{name}_needle");
        trace::scope(ui, name, rect, |ui| {
            // Until a valid position recentres it, the map stays over (0, 0); it never follows
            // the needle.
            let mut map = Map::new(None, memory, lon_lat(0.0, 0.0))
                .zoom_gesture(false)
                .zoom_with_ctrl(false)
                .panning(!dragging);
            if dragging {
                map = map.drag_pan_buttons(DragPanButtons::empty());
            }
            if let Some(t) = layer.tiles_mut() {
                map = map.with_layer(t, opacity);
            }
            widgets::scoped(ui, rect, |ui| {
                map.show(ui, |ui, response, projector, memory| {
                    let to_pos = |lat: f64, lon: f64| -> Pos2 {
                        projector.project(lon_lat(lon, lat)).to_pos2()
                    };
                    if let Some([min_lat, min_lon, max_lat, max_lon]) = square {
                        let corners = vec![
                            to_pos(max_lat, min_lon),
                            to_pos(max_lat, max_lon),
                            to_pos(min_lat, max_lon),
                            to_pos(min_lat, min_lon),
                        ];
                        ui.painter().add(Shape::closed_line(corners, SQUARE));
                    }
                    underlay(ui, projector);
                    let tip_pos = to_pos(needle.0, needle.1);
                    let head = tip_pos - Vec2::new(0.0, NEEDLE_STEM);
                    let mut hit = ui.interact(
                        Rect::from_min_max(
                            head - Vec2::splat(NEEDLE_HEAD_R + 1.0),
                            tip_pos + Vec2::new(NEEDLE_HEAD_R + 1.0, 1.0),
                        ),
                        ui.scope_id().with(&needle_id),
                        needle_sense,
                    );
                    if let Some(t) = tip.as_deref() {
                        hit = hit.on_hover_text(t);
                    }
                    let painter = ui.painter();
                    painter.line_segment([tip_pos, head], Stroke::new(2.0, Color32::BLACK));
                    painter.circle(
                        head,
                        NEEDLE_HEAD_R,
                        NEEDLE_RED,
                        Stroke::new(1.0, Color32::BLACK),
                    );
                    // `gm_Callsign_MouseDown`: only the left button grabs the needle.
                    drag.started = hit.drag_started_by(PointerButton::Primary);
                    drag.stopped = hit.drag_stopped();
                    // `gm_Callsign_MouseMove`: only a pointer move during the drag moves the
                    // needle and sets its tooltip; egui reports the press itself as a drag.
                    let moved = hit.drag_delta() != Vec2::ZERO;
                    if (dragging || drag.started) && hit.dragged_by(PointerButton::Primary) && moved
                    {
                        if valid_call {
                            drag.tip = Some(call.to_owned());
                            if let Some(p) = hit.interact_pointer_pos() {
                                let u = projector.unproject(p.to_vec2());
                                drag.to = Some(GPoint::new(u.y(), u.x()));
                            }
                        } else {
                            drag.tip = Some(NO_CALL.to_string());
                        }
                    }
                    overlay(ui, projector);
                    if let Some(p) = pointer.filter(|_| !steps.is_empty()) {
                        under = Some((p, projector.unproject(p.to_vec2())));
                    }
                    let centre = projector.unproject(response.rect.center().to_vec2());
                    let bars = scale_bars(memory.zoom(), centre.y(), response.rect.width());
                    paint_scale(ui, response.rect.min, &bars, tiles_dark);
                    *scale = bars.iter().map(|b| b.0).collect();
                    crate::ui::map::draw_credit(ui.painter(), response.rect, credit.as_deref());
                });
            });
        });
        // A pan sets `Core.Position` to the new centre (`Core.Drag`, `Core.cs:744`).
        if memory.detached() != camera {
            *held = None;
        }
        if let Some((p, at)) = under {
            for up in steps {
                wheel_step_on(memory, held, last_wheel, up, p, at);
            }
            // `MousePositionAndCenter` puts the pointer on the map centre at every step, also at
            // the zoom limit (`SetCursorPos`, `GMapControl.cs:2437-2445`).
            ui.ctx()
                .send_viewport_cmd(ViewportCommand::CursorPosition(rect.center()));
            ui.ctx().request_repaint();
        }
        // `MaxZoom = 20`: walkers zooms up to 26.
        if memory.zoom() > MAX_ZOOM {
            let _ = memory.set_zoom(MAX_ZOOM);
        }
        drag
    }
}

/// `Core.Zoom = to` (`Core.cs:96-140`): nothing unless the zoom changes. A `held` position
/// becomes the centre first (`GoToCurrentPositionOnZoom` centres on `Core.position`); a zoom
/// that is not a `wheel` step clears the wheel anchor (`Core.cs:681`). Returns whether the zoom
/// changed.
fn zoom_on(
    memory: &mut MapMemory,
    held: &mut Option<walkers::Position>,
    last_wheel: &mut Option<Pos2>,
    to: f64,
    wheel: bool,
) -> bool {
    if to == memory.zoom() {
        return false;
    }
    if let Some(centre) = held.take() {
        memory.center_at(centre);
    }
    if !wheel {
        *last_wheel = None;
    }
    let _ = memory.set_zoom(to);
    true
}

/// One wheel step of `GMapControl.OnMouseWheel` (`GMapControl.cs:2412-2474`) with
/// `MousePositionAndCenter`: unless the pointer stands where it stood at the last step
/// (`Core.mouseLastZoom`, both coordinates differ), the point under it (`under`) becomes
/// `Core.position` (`held`); then the zoom goes one whole step up or down within `0..=20` and
/// centres on that position. At the limit the zoom and the camera stay and the position is
/// kept for the next zoom change. Returns whether the zoom changed.
fn wheel_step_on(
    memory: &mut MapMemory,
    held: &mut Option<walkers::Position>,
    last_wheel: &mut Option<Pos2>,
    up: bool,
    pointer: Pos2,
    under: walkers::Position,
) -> bool {
    if last_wheel.is_none_or(|last| last.x != pointer.x && last.y != pointer.y) {
        *held = Some(under);
        *last_wheel = Some(pointer);
    }
    let zoom = memory.zoom();
    let to = if up {
        (zoom + 1.0).min(MAX_ZOOM)
    } else {
        (zoom - 1.0).max(0.0)
    };
    zoom_on(memory, held, last_wheel, to, true)
}

/// The bars `GMapControl` draws with `MapScaleInfoEnabled` (`GMapControl.cs:1737-1813`) on a map
/// `width` points wide at whole `zoom` over latitude `lat`: each label with its length in
/// points and the offset of its text, in drawing order. The ground resolution is
/// `PureProjection.GetGroundResolution` (`Core.UpdateGroundResolution`).
fn scale_bars(zoom: f64, lat: f64, width: f32) -> Vec<(&'static str, f32, f32)> {
    let rez = lat.to_radians().cos() * 2.0 * std::f64::consts::PI * AXIS / (256.0 * zoom.exp2());
    let px = |metres: f64| (metres / rez) as i32;
    [
        ("5000Km", 5_000_000.0, 40.0, true),
        ("1000Km", 1_000_000.0, 40.0, true),
        ("100Km", 100_000.0, 35.0, zoom > 5.0),
        ("10Km", 10_000.0, 30.0, zoom > 8.0),
        ("1km", 1_000.0, 25.0, zoom >= 12.0),
        ("100m", 100.0, 30.0, zoom > 14.0),
    ]
    .into_iter()
    .filter_map(|(label, metres, dx, zoom_ok)| {
        let n = px(metres);
        (n > 0 && width > n as f32 && zoom_ok).then_some((label, n as f32, dx))
    })
    .collect()
}

/// Paint the `scale_bars` at the top left of the map at `origin` (`ScalePen`, the 8 pt
/// `ScaleFont` in black; light ink if `tiles_dark`, on the dark basemap).
fn paint_scale(ui: &egui::Ui, origin: Pos2, bars: &[(&'static str, f32, f32)], tiles_dark: bool) {
    let painter = ui.painter();
    let ink = palette::MAP_INK.get(tiles_dark);
    let pen = Stroke::new(SCALE_PEN.width, ink);
    for &(label, n, dx) in bars {
        let at = |x: f32, y: f32| origin + Vec2::new(x, y);
        painter.line_segment([at(10.0, 10.0), at(10.0, 20.0)], pen);
        painter.line_segment([at(10.0, 10.0), at(n + 10.0, 10.0)], pen);
        painter.line_segment([at(n + 10.0, 10.0), at(n + 10.0, 20.0)], pen);
        painter.text(
            at(n - dx, 13.0),
            egui::Align2::LEFT_TOP,
            label,
            FontId::proportional(11.0),
            ink,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Review Important 5: the scale bars of the station and wizard maps read on dark tiles;
    /// light mode keeps them black.
    #[test]
    fn scale_reads_on_dark_tiles() {
        use crate::ui::palette::on_tiles::{dark_grounds, painted};
        let paint = |tiles_dark: bool| {
            move |ui: &egui::Ui, map: Rect| {
                // The 100Km and 10Km bars.
                paint_scale(ui, map.min, &scale_bars(9.0, 0.0, map.width()), tiles_dark);
            }
        };
        for ground in dark_grounds() {
            let ink = painted(egui::Theme::Dark, ground, &paint(true));
            assert!(
                ink.iter().filter(|i| i.text.is_some()).count() >= 2,
                "{ink:?}"
            );
            for i in &ink {
                assert!(i.ratio >= 4.5, "{i:?} on {ground:?}");
            }
        }
        let light = painted(egui::Theme::Light, Color32::WHITE, &paint(false));
        assert!(!light.is_empty());
        assert!(light.iter().all(|i| i.raw == Color32::BLACK), "{light:?}");
        // Final re-review: light tiles in the dark theme keep the black scale.
        let light_tiles = painted(egui::Theme::Dark, Color32::WHITE, &paint(false));
        assert!(!light_tiles.is_empty());
        assert!(
            light_tiles.iter().all(|i| i.raw == Color32::BLACK),
            "{light_tiles:?}"
        );
    }

    #[test]
    fn starts_at_zoom_one_over_null_island() {
        let m = StationMap::new();
        assert_eq!(m.zoom(), 1.0);
        assert_eq!(m.camera().0, None);
        let c = m.center();
        assert_eq!((c.lat, c.lon), (0.0, 0.0));
        assert_eq!(m.needle(), (0.0, 0.0));
        assert_eq!(m.square(), None);
        assert!(!m.dragging());
        assert!(!m.has_tile_layer());
    }

    #[test]
    fn recentre_moves_the_camera_and_zooms() {
        let mut m = StationMap::new();
        m.recentre(GPoint::new(50.0, 10.0), 12.0);
        let c = m.center();
        assert!((c.lat - 50.0).abs() < 1e-9 && (c.lon - 10.0).abs() < 1e-9);
        assert_eq!(m.zoom(), 12.0);
        // The current zoom keeps the zoom.
        m.recentre(GPoint::new(51.0, 11.0), m.zoom());
        assert_eq!(m.zoom(), 12.0);
        assert!((m.center().lat - 51.0).abs() < 1e-9);
    }

    #[test]
    fn zoom_steps_stay_within_0_to_20() {
        let mut m = StationMap::new();
        m.zoom_out();
        assert_eq!(m.zoom(), 0.0);
        m.zoom_out();
        assert_eq!(m.zoom(), 0.0);
        m.recentre(GPoint::new(0.0, 0.0), 19.0);
        m.zoom_in();
        assert_eq!(m.zoom(), 20.0);
        m.zoom_in();
        assert_eq!(m.zoom(), 20.0);
    }

    #[test]
    fn a_fixed_needle_ends_a_drag() {
        let mut m = StationMap::new();
        m.dragging = true;
        m.fix_needle("TE1ST");
        assert!(!m.dragging());
        assert_eq!(m.fixed.as_deref(), Some("TE1ST"));
    }

    #[test]
    fn set_position_moves_needle_and_square() {
        let mut m = StationMap::new();
        let sq = Some([50.0, 10.0, 50.04, 10.08]);
        m.set_position(GPoint::new(50.02, 10.04), sq);
        assert_eq!(m.needle(), (50.02, 10.04));
        assert_eq!(m.square(), sq);
    }

    #[test]
    fn scale_bars_follow_the_zoom() {
        let labels = |zoom: f64| -> Vec<&str> {
            scale_bars(zoom, 50.0, 320.0)
                .into_iter()
                .map(|b| b.0)
                .collect()
        };
        assert!(!labels(1.0).contains(&"1km"));
        assert!(labels(12.0).contains(&"1km"));
        assert!(!labels(12.0).contains(&"100m"));
    }
}
