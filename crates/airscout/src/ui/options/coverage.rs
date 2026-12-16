//! Coverage map of one elevation model (`gm_Options_GLOBE` … `gm_Options_ASTER1`,
//! `OptionsDlg.cs:1356-1461`), drawn inline in the page's Info group: the tiles of the server's
//! catalogue, green where the database has them and red where it has not, inside the magenta
//! area rectangle.
//!
//! Entering the page fits the map to the one-degree padded area and draws the rectangle; the
//! dialog then loads the catalogue as the C# does on tab Enter while "Download missing
//! elevation data" is on, else from the Rust-only "Show coverage" button after the map (D-028;
//! the C# also zooms the General tab map by mistake).
//! Leaving the page cancels the job.

use super::general::padded_extent;
use crate::coverage::{CoverState, CoverageData};
use crate::tiles::{self, MapLayer, MapTiles};
use crate::ui::forms::{trace, widgets};
use crate::ui::map_geom::{clamp_mercator_lat, fit_view};
use as_elevation::ElevationModel;
use as_geo::latlon::{GPoint, GRect};
use as_settings::Settings;
use eframe::egui::{self, vec2, Color32, Pos2, Rect, Shape, Stroke, StrokeKind};
use walkers::{lon_lat, Map, MapMemory, Projector};

/// The area rectangle: magenta, width 3 (`:1371-1374`).
const AREA: Color32 = Color32::from_rgb(255, 0, 255);

/// Size of the Rust-only "Show coverage" button over the map's top-right corner.
const BUTTON_SIZE: egui::Vec2 = vec2(110.0, 23.0);

/// Gap between the button and the map's edges.
const BUTTON_MARGIN: f32 = 6.0;

/// Fill and stroke of a tile: green or red at alpha 50 (`:1427-1456`); mixed coarse cells amber.
fn tile_colour(s: CoverState) -> Color32 {
    match s {
        CoverState::Found => Color32::from_rgba_unmultiplied(0, 128, 0, 50),
        CoverState::Missing => Color32::from_rgba_unmultiplied(255, 0, 0, 50),
        CoverState::Mixed => Color32::from_rgba_unmultiplied(255, 165, 0, 50),
    }
}

/// What the user did on the map.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CoverageAction {
    /// "Show coverage": load the model's catalogue.
    Load,
}

/// The map of the current model page. One view serves all five pages: entering a page resets
/// it for that page's model. The Options dialog and the first-run wizard each own one.
#[derive(Default)]
pub(crate) struct CoverageView {
    /// The model whose page the view was entered for.
    model: Option<ElevationModel>,
    data: Option<CoverageData>,
    /// Number of catalogue tiles in `data`.
    tiles_in_data: usize,
    memory: MapMemory,
    layer: MapLayer,
    /// Fit the camera to the padded area on the next draw (set on entry).
    refit: bool,
    /// Draw, fit and request areas with equal minimum and maximum bounds too
    /// ([`covered_area_inclusive`](super::fields::covered_area_inclusive)); the first-run
    /// wizard stores such areas.
    inclusive: bool,
}

impl CoverageView {
    /// A view that also draws and fits areas with equal bounds (the first-run wizard's
    /// `gm_<M>`, whose area boxes accept `min == max`).
    pub(crate) fn inclusive() -> Self {
        Self {
            inclusive: true,
            ..Self::default()
        }
    }

    /// The C# `Enter` of the page of `model`: drop the old tiles and refit the map on the next
    /// draw (`OptionsDlg.cs:1429-1450`). Starts no job.
    pub(crate) fn enter(&mut self, model: ElevationModel) {
        self.model = Some(model);
        self.data = None;
        self.tiles_in_data = 0;
        self.refit = true;
    }

    /// The C# `Leave`: the tiles go (`OptionsDlg.cs:1452-1461`); the next draw enters again.
    pub(crate) fn leave(&mut self) {
        self.model = None;
        self.data = None;
        self.tiles_in_data = 0;
    }

    /// Enter the page of `model` unless the view already shows it (a page selected without
    /// the switch, such as the dialog's first page).
    pub(crate) fn ensure(&mut self, model: ElevationModel) {
        if self.model != Some(model) {
            self.enter(model);
        }
    }

    /// A new catalogue load starts: the old tiles go.
    pub(crate) fn clear(&mut self) {
        self.data = None;
        self.tiles_in_data = 0;
    }

    /// The job's answer; the summary the C# `Say`s after the model name (`:1415`).
    pub(crate) fn set_result(&mut self, found: &[String], missing: &[String]) -> String {
        let d = CoverageData::new(found, missing);
        let text = d.status();
        self.data = Some(d);
        self.tiles_in_data = found.len() + missing.len();
        text
    }

    /// Number of catalogue tiles the map draws.
    pub(crate) fn tile_count(&self) -> usize {
        self.tiles_in_data
    }

    /// Whether a basemap layer exists (with a local tile store or the HTTP source).
    pub(crate) fn has_tile_layer(&self) -> bool {
        self.layer.is_some()
    }

    /// The camera's detached centre as `(lon, lat)` and its zoom.
    pub(super) fn camera(&self) -> (Option<(f64, f64)>, f64) {
        (
            self.memory.detached().map(|p| (p.x(), p.y())),
            self.memory.zoom(),
        )
    }

    /// Draw the map of the entered model at `rect`, traced as `map_name` (`gm_Options_<M>`,
    /// docked Fill in the Info group; the wizard's `gm_<M>`) and, after it, the "Show coverage"
    /// button `button_name` over its top-right corner. `source` gives the basemap: the local tile
    /// store first, then over HTTP like the main map unless it is cache-only (the first-run
    /// wizard, or while the main map may not download); a cache-only map without a store stays
    /// blank. The provider is the app's committed one for [`MapTiles::like_main_map`] (never the
    /// Options draft's), else the one of `s`. A map with a layer shows the provider credit as
    /// the main map does.
    pub(crate) fn show_inline(
        &mut self,
        ui: &mut egui::Ui,
        rect: Rect,
        s: &Settings,
        source: &MapTiles,
        map_name: &str,
        button_name: &str,
    ) -> Option<CoverageAction> {
        let own = tiles::provider_by_name(&s.gui.map_provider, &s.gui.thunderforest_api_key);
        self.layer.update(ui, map_name, source, own);
        let credit = self.layer.credit();
        let area = if self.inclusive {
            super::fields::covered_area_inclusive(&s.area)
        } else {
            super::fields::covered_area(&s.area)
        };
        if std::mem::take(&mut self.refit) {
            if let Some(r) = area {
                let (centre, zoom) = fit_view(padded_extent(r), rect.width(), rect.height());
                let _ = self.memory.set_zoom(zoom);
                self.memory.center_at(lon_lat(centre.lon, centre.lat));
            }
        }

        trace::scope(ui, map_name, rect, |ui| {
            let Self {
                data,
                memory,
                layer,
                inclusive,
                ..
            } = self;
            let inclusive = *inclusive;
            let centre = match area {
                Some(r) => lon_lat((r.min_lon + r.max_lon) / 2.0, (r.min_lat + r.max_lat) / 2.0),
                None => lon_lat(0.0, 0.0),
            };
            let mut map = Map::new(None, memory, centre);
            if let Some(t) = layer.tiles_mut() {
                map = map.with_layer(t, s.gui.map_opacity);
            }
            widgets::scoped(ui, rect, |ui| {
                map.show(ui, |ui, _response, projector, _memory| {
                    paint(ui, projector, area, data.as_ref(), inclusive);
                    crate::ui::map::draw_credit(
                        ui.painter(),
                        projector.map_rect(),
                        credit.as_deref(),
                    );
                });
            });
        });

        // Rust-only, after the map in the Info group: the map keeps its Designer size.
        let button = Rect::from_min_size(
            rect.right_top() + vec2(-BUTTON_MARGIN - BUTTON_SIZE.x, BUTTON_MARGIN),
            BUTTON_SIZE,
        );
        widgets::button(ui, button_name, "Show coverage", button)
            .clicked()
            .then_some(CoverageAction::Load)
    }
}

fn paint(
    ui: &egui::Ui,
    projector: &Projector,
    area: Option<GRect>,
    data: Option<&CoverageData>,
    inclusive: bool,
) {
    let pos = |lat: f64, lon: f64| -> Pos2 { projector.project(lon_lat(lon, lat)).to_pos2() };
    let painter = ui.painter();
    let clip = projector.map_rect();
    if let Some(d) = data {
        let tl = projector.unproject(clip.left_top().to_vec2());
        let br = projector.unproject(clip.right_bottom().to_vec2());
        let view = GRect::new(br.y(), tl.x(), tl.y(), br.x());
        for (r, state) in d.visible(view) {
            let rect = Rect::from_two_pos(pos(r.max_lat, r.min_lon), pos(r.min_lat, r.max_lon));
            let c = tile_colour(state);
            painter.rect_filled(rect, 0.0, c);
            painter.rect_stroke(rect, 0.0, Stroke::new(1.0, c), StrokeKind::Middle);
        }
    }
    if let Some(a) = area {
        area_rect(painter, projector, a, inclusive);
    }
}

/// The magenta, 3 pt, unfilled area rectangle (`OptionsDlg.cs:271-274`), shared
/// with the General tab's covered-area preview and the first-run wizard's `gm_Coverage` and `gm_<M>`.
/// `inclusive` is set by the wizard maps, whose bounds may be equal (see
/// [`area_shape`]); everywhere else the bounds are strictly valid and the closed
/// rectangle is drawn as is.
///
/// The latitudes are clamped to the Web Mercator limit the camera fit uses
/// ([`clamp_mercator_lat`]): a polar area (up to ±90°) is drawn at the world's edge,
/// inside the fitted map, instead of thousands of points above or below it. An area
/// wholly beyond the limit (86..89°N) clamps to equal latitudes, so it is drawn as a
/// collapsed one even where the bounds are strict.
pub(super) fn area_rect(
    painter: &egui::Painter,
    projector: &Projector,
    area: GRect,
    inclusive: bool,
) {
    let pos = |lat: f64, lon: f64| -> Pos2 { projector.project(lon_lat(lon, lat)).to_pos2() };
    let (min_lat, max_lat) = (
        clamp_mercator_lat(area.min_lat),
        clamp_mercator_lat(area.max_lat),
    );
    let inclusive = inclusive || min_lat == max_lat;
    let corners = [
        GPoint::new(min_lat, area.min_lon),
        GPoint::new(min_lat, area.max_lon),
        GPoint::new(max_lat, area.max_lon),
        GPoint::new(max_lat, area.min_lon),
    ];
    painter.add(area_shape(
        corners.map(|p| pos(p.lat, p.lon)),
        Stroke::new(3.0, AREA),
        inclusive,
    ));
}

/// The outline through the four projected `corners` (in order around the area).
///
/// Without `inclusive` this is always the closed rectangle. With it (the first-run
/// wizard, which stores equal bounds) a collapsed area is an open two-point line and a
/// fully collapsed one a dot of the stroke width: a closed line with coincident corners
/// has zero-length edges, which epaint tessellates to non-finite vertices, so the overlay
/// would vanish. The open path is not a `Shape::LineSegment` on purpose: epaint snaps a
/// segment's ends to pixel centres, which turns a short span (one degree at zoom 1 is
/// about 1.4 points) into zero-area triangles.
fn area_shape(corners: [Pos2; 4], stroke: Stroke, inclusive: bool) -> Shape {
    const EPS: f32 = 1e-3;
    let [a, b, c, _] = corners;
    let flat_x = inclusive && (a - b).length() < EPS;
    let flat_y = inclusive && (b - c).length() < EPS;
    match (flat_x, flat_y) {
        (true, true) => Shape::circle_filled(a, stroke.width / 2.0, stroke.color),
        (true, false) => Shape::line(vec![b, c], stroke),
        (false, true) => Shape::line(vec![a, b], stroke),
        (false, false) => Shape::closed_line(corners.to_vec(), stroke),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::epaint::{Mesh, TessellationOptions, Tessellator, TextureAtlas};
    use eframe::egui::pos2;

    /// Every tessellated vertex of `shape` is finite and some vertex has the stroke colour.
    fn assert_finite(shape: Shape, what: &str) {
        let atlas = TextureAtlas::new([1024, 1024], Default::default());
        let mut t = Tessellator::new(
            1.0,
            TessellationOptions::default(),
            atlas.resolution(),
            atlas.prepared_discs(),
        );
        let mut mesh = Mesh::default();
        t.tessellate_shape(shape, &mut mesh);
        let mut coloured = 0;
        for v in mesh.vertices {
            assert!(v.pos.x.is_finite() && v.pos.y.is_finite(), "{what}: {v:?}");
            coloured += (v.color == AREA) as usize;
        }
        assert!(coloured > 0, "{what}: nothing painted");
    }

    fn corners(x0: f32, y0: f32, x1: f32, y1: f32) -> [Pos2; 4] {
        // min_lat/min_lon, min_lat/max_lon, max_lat/max_lon, max_lat/min_lon.
        [pos2(x0, y1), pos2(x1, y1), pos2(x1, y0), pos2(x0, y0)]
    }

    /// Some tessellated triangle of `shape` that touches a stroke-coloured vertex has a
    /// visible area (degenerate triangles paint nothing).
    fn assert_visible(shape: Shape, what: &str) {
        let atlas = TextureAtlas::new([1024, 1024], Default::default());
        let mut t = Tessellator::new(
            1.0,
            TessellationOptions::default(),
            atlas.resolution(),
            atlas.prepared_discs(),
        );
        let mut mesh = Mesh::default();
        t.tessellate_shape(shape, &mut mesh);
        let area = mesh
            .indices
            .as_chunks::<3>()
            .0
            .iter()
            .filter_map(|tri| {
                let [a, b, c] = [0, 1, 2].map(|i| mesh.vertices[tri[i] as usize]);
                [a, b, c].iter().any(|v| v.color == AREA).then(|| {
                    ((b.pos - a.pos).x * (c.pos - a.pos).y - (b.pos - a.pos).y * (c.pos - a.pos).x)
                        .abs()
                        / 2.0
                })
            })
            .fold(0.0_f32, f32::max);
        assert!(area > 0.1, "{what}: largest overlay triangle {area}");
    }

    #[test]
    fn area_shape_is_a_closed_line_a_segment_or_a_dot() {
        let stroke = Stroke::new(3.0, AREA);
        let rect = area_shape(corners(10.0, 20.0, 110.0, 80.0), stroke, true);
        assert!(matches!(&rect, Shape::Path(p) if p.closed), "{rect:?}");
        assert_finite(rect, "rectangle");

        let lon = area_shape(corners(50.0, 20.0, 50.0, 80.0), stroke, true);
        assert!(
            matches!(&lon, Shape::Path(p)
                if !p.closed && p.points == [pos2(50.0, 80.0), pos2(50.0, 20.0)]),
            "{lon:?}"
        );
        assert_finite(lon, "equal longitudes");

        let lat = area_shape(corners(10.0, 40.0, 110.0, 40.0), stroke, true);
        assert!(
            matches!(&lat, Shape::Path(p)
                if !p.closed && p.points == [pos2(10.0, 40.0), pos2(110.0, 40.0)]),
            "{lat:?}"
        );
        assert_finite(lat, "equal latitudes");

        let dot = area_shape(corners(50.0, 40.0, 50.0, 40.0), stroke, true);
        assert!(
            matches!(&dot, Shape::Circle(c) if c.center == pos2(50.0, 40.0) && c.radius == 1.5),
            "{dot:?}"
        );
        assert_finite(dot, "point");
    }

    /// A one-degree collapsed span at zoom 1 is about 1.42 points long. Centred on a pixel
    /// centre, epaint's line-segment snapping would round both ends to that centre and
    /// leave zero-area triangles; the open path keeps the overlay visible.
    #[test]
    fn short_collapsed_spans_stay_visible() {
        let stroke = Stroke::new(3.0, AREA);
        let lat = area_shape(corners(49.789, 40.0, 51.211, 40.0), stroke, true);
        assert_visible(lat, "short horizontal span");
        let lon = area_shape(corners(40.0, 49.789, 40.0, 51.211), stroke, true);
        assert_visible(lon, "short vertical span");
        let rect = area_shape(corners(10.0, 20.0, 110.0, 80.0), stroke, false);
        assert_visible(rect, "rectangle");
    }

    /// Outside the wizard the bounds are strictly valid, so the outline stays the closed
    /// rectangle however thin it projects (a 10° × 0.00001° area is ~0.0003 points wide).
    #[test]
    fn strict_areas_keep_the_rectangle() {
        let stroke = Stroke::new(3.0, AREA);
        for (what, c) in [
            ("thin", corners(50.0, 20.0, 50.000_29, 80.0)),
            ("flat", corners(10.0, 40.0, 110.0, 40.000_29)),
            ("tiny", corners(50.0, 40.0, 50.000_29, 40.000_29)),
        ] {
            let shape = area_shape(c, stroke, false);
            assert!(
                matches!(&shape, Shape::Path(p) if p.closed && p.points == c),
                "{what}: {shape:?}"
            );
        }
    }
}
