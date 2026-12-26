//! General tab: the area of interest, laid out as the Designer does it — the four
//! `tb_Coverage_*` bounds inside `groupBox25` ("Covered Area") and the
//! `gm_Options_Coverage` map that draws them as a magenta rectangle over the
//! tiles of the active provider: the local store first, then over HTTP like the main map while
//! it may download (owner 2026-11-30), else the cached tiles only.

use super::coverage::area_rect;
use super::fields::{covered_area, covered_area_inclusive};
use crate::tiles::{self, MapLayer, MapTiles};
use crate::ui::forms::geometry::designer_rect;
use crate::ui::forms::trace::{self, Kind};
use crate::ui::forms::widgets;
use crate::ui::map_geom::fit_view;
use as_geo::latlon::GRect;
use as_settings::{Settings, Theme};
use eframe::egui::{self, Rect, Ui};
use std::ops::RangeInclusive;
use walkers::{lon_lat, Map, MapMemory};

/// The coverage map: a navigable basemap of the active provider (see [`MapTiles`]), with the
/// magenta area rectangle on top.
#[derive(Default)]
pub(crate) struct AreaPreview {
    memory: MapMemory,
    layer: MapLayer,
    /// The last valid area the rectangle was drawn for and the camera was fitted to.
    area: Option<GRect>,
    /// Force the next [`show`] to refit the camera even when `area` is unchanged
    /// (set by [`on_enter`] when the General tab is re-entered).
    refit: bool,
    /// Draw and fit areas with equal minimum and maximum bounds too
    /// ([`covered_area_inclusive`]); the first-run wizard stores such areas.
    inclusive: bool,
}

impl AreaPreview {
    /// A preview that also draws and fits areas with equal bounds (`gm_Coverage` of the
    /// first-run wizard, whose boxes accept `min == max`).
    pub(crate) fn inclusive() -> Self {
        Self {
            inclusive: true,
            ..Self::default()
        }
    }

    /// Draw the map at its Designer rect (`gm_Options_Coverage`, `[9, 28]` ×
    /// `[476, 420]` within `groupBox25`); see [`Self::show_at`].
    pub(super) fn show(&mut self, ui: &mut Ui, s: &Settings, source: &MapTiles) {
        let map_rect = designer_rect(ui.max_rect(), [9, 28], [476, 420]);
        self.show_at(ui, "gm_Options_Coverage", map_rect, s, source);
    }

    /// Draw the map as the control `name` at `map_rect` and refit the camera to the
    /// one-degree padded extent on entry and on valid bound changes. Invalid drafts draw no
    /// rectangle; unchanged frames leave the camera alone. `source` gives the layer: the local
    /// tile store first, then over HTTP like the main map unless it is cache-only (the
    /// first-run wizard, or while the main map may not download); a cache-only map without a
    /// store stays blank. The provider is the app's committed one for
    /// [`MapTiles::like_main_map`] (never the Options draft's), else the one of `s`. A map with a
    /// layer shows the provider credit as the main map does.
    pub(crate) fn show_at(
        &mut self,
        ui: &mut Ui,
        name: &str,
        map_rect: Rect,
        s: &Settings,
        source: &MapTiles,
    ) {
        let own = tiles::provider_by_name(&s.gui.map_provider, &s.gui.thunderforest_api_key);
        self.layer.update(ui, name, source, own);
        let credit = self.layer.credit();

        // Refit on entry (forced by `on_enter`) or when the (valid) bounds
        // actually changed; unchanged frames leave the camera alone.
        let current = if self.inclusive {
            covered_area_inclusive(&s.area)
        } else {
            covered_area(&s.area)
        };
        if self.refit || current != self.area {
            self.refit = false;
            self.area = current;
            if let Some(r) = current {
                let padded = padded_extent(r);
                let (centre, zoom) = fit_view(padded, map_rect.width(), map_rect.height());
                let _ = self.memory.set_zoom(zoom);
                self.memory.center_at(lon_lat(centre.lon, centre.lat));
            }
        }

        trace::scope(ui, name, map_rect, |ui| {
            let Self {
                area,
                memory,
                layer,
                inclusive,
                ..
            } = self;
            let inclusive = *inclusive;
            let my_position = match *area {
                Some(r) => lon_lat((r.min_lon + r.max_lon) / 2.0, (r.min_lat + r.max_lat) / 2.0),
                None => lon_lat(0.0, 0.0),
            };
            let mut map = Map::new(None, memory, my_position);
            if let Some(t) = layer.tiles_mut() {
                map = map.with_layer(t, s.gui.map_opacity);
            }
            widgets::scoped(ui, map_rect, |ui| {
                map.show(ui, |ui, _response, projector, _memory| {
                    if let Some(r) = *area {
                        area_rect(ui.painter(), projector, r, inclusive);
                    }
                    crate::ui::map::draw_credit(
                        ui.painter(),
                        projector.map_rect(),
                        credit.as_deref(),
                    );
                });
            });
        });
    }

    /// Force the next [`show`] to refit the camera even when the area is
    /// unchanged: the user may have panned or zoomed the preview before leaving the tab.
    pub(crate) fn on_enter(&mut self) {
        self.refit = true;
    }

    /// Whether a basemap layer exists (with a local tile store or the HTTP source).
    pub(crate) fn has_tile_layer(&self) -> bool {
        self.layer.is_some()
    }

    /// The area the magenta rectangle is drawn for, `None` when none is drawn. Test hook.
    #[doc(hidden)]
    pub(crate) fn overlay(&self) -> Option<GRect> {
        self.area
    }

    /// The camera's detached centre as `(lon, lat)` and its zoom. Test hook for
    /// the re-entry regression; production reads the same state through the map.
    #[doc(hidden)]
    pub(crate) fn camera(&self) -> (Option<(f64, f64)>, f64) {
        (
            self.memory.detached().map(|p| (p.x(), p.y())),
            self.memory.zoom(),
        )
    }

    /// Point the camera at `(lon, lat)` and `zoom`, away from the fitted view.
    /// Test hook for the re-entry regression.
    #[doc(hidden)]
    pub(crate) fn move_camera(&mut self, lon: f64, lat: f64, zoom: f64) {
        self.memory.center_at(lon_lat(lon, lat));
        let _ = self.memory.set_zoom(zoom);
    }
}

/// The extent the C# fits the map to: the area padded by one degree, clamped to
/// geographic bounds (±90° latitude, ±180° longitude). The latitude is then
/// clamped to the Web Mercator range by [`fit_view`] (`map_geom::merc_y`), so
/// the fit stays safe near the poles (`OptionsDlg.cs:272`).
pub(super) fn padded_extent(r: GRect) -> GRect {
    GRect::new(
        (r.min_lat - 1.0).clamp(-90.0, 90.0),
        (r.min_lon - 1.0).clamp(-180.0, 180.0),
        (r.max_lat + 1.0).clamp(-90.0, 90.0),
        (r.max_lon + 1.0).clamp(-180.0, 180.0),
    )
}

/// A `tb_Coverage_*` number box placed at `rect`, recorded in the trace and
/// labelled by `label` for egui_kittest.
fn coverage_box(
    ui: &mut Ui,
    name: &str,
    value: &mut f64,
    range: RangeInclusive<f64>,
    rect: Rect,
    label: egui::Response,
) {
    trace::record(ui, name, Kind::Text, "", rect);
    // Clamp only what the user types: a stored value outside the range is shown, not rewritten,
    // also when the field only gets and loses focus.
    let drag = egui::DragValue::new(value)
        .range(range)
        .speed(1.0)
        .clamp_existing_to_range(false);
    let response = widgets::number_field(
        ui,
        drag,
        widgets::number_text,
        widgets::egui_number,
        |ui, w| ui.put(rect, w),
    );
    response.labelled_by(label.id);
}

pub fn show(
    ui: &mut Ui,
    s: &mut Settings,
    preview: &mut AreaPreview,
    source: &MapTiles,
    glass: Option<&mut as_glass::backdrop::Background>,
) {
    let body = ui.max_rect();
    let group = designer_rect(body, [6, 6], [659, 466]);
    widgets::group_box(ui, "groupBox25", "Covered Area", group, |ui| {
        if let Some(bg) = glass {
            let panel = designer_rect(group, [490, 22], [163, 304]);
            widgets::scoped(ui, panel, |ui| {
                bg.controls_compact(ui);
            });
            let sep_y = designer_rect(group, [490, 330], [161, 1]).top();
            ui.painter().hline(
                panel.left()..=panel.right() - 4.,
                sep_y,
                ui.visuals().widgets.noninteractive.bg_stroke,
            );
        }
        let a = &mut s.area;
        let lat_range = -90.0..=90.0;
        let lon_range = -180.0..=180.0;

        let l_max_lat = widgets::label(
            ui,
            "label35",
            "Max. Latitude:",
            designer_rect(group, [503, 421], [74, 13]),
        );
        let l_min_lat = widgets::label(
            ui,
            "label54",
            "Min. Latitude:",
            designer_rect(group, [503, 395], [71, 13]),
        );
        let l_max_lon = widgets::label(
            ui,
            "label59",
            "Max. Longitude:",
            designer_rect(group, [503, 368], [83, 13]),
        );
        let l_min_lon = widgets::label(
            ui,
            "label60",
            "Min. Longitude:",
            designer_rect(group, [503, 342], [80, 13]),
        );

        coverage_box(
            ui,
            "tb_Coverage_MaxLat",
            &mut a.max_lat,
            lat_range.clone(),
            designer_rect(group, [589, 416], [50, 22]),
            l_max_lat,
        );
        coverage_box(
            ui,
            "tb_Coverage_MinLat",
            &mut a.min_lat,
            lat_range.clone(),
            designer_rect(group, [589, 391], [50, 22]),
            l_min_lat,
        );
        coverage_box(
            ui,
            "tb_Coverage_MaxLon",
            &mut a.max_lon,
            lon_range.clone(),
            designer_rect(group, [589, 364], [50, 22]),
            l_max_lon,
        );
        coverage_box(
            ui,
            "tb_Coverage_MinLon",
            &mut a.min_lon,
            lon_range.clone(),
            designer_rect(group, [589, 337], [50, 22]),
            l_min_lon,
        );

        preview.show(ui, s, source);
        appearance(ui, s, group);
    });
}

/// The Rust-only "Appearance" combo (D-066) in `groupBox25` right of the map, below the bound
/// boxes, so it follows the original controls of the group. It edits the draft, so it applies
/// on OK like every Options edit.
fn appearance(ui: &mut Ui, s: &mut Settings, group: Rect) {
    let label_rect = designer_rect(group, [489, 445], [74, 13]);
    let combo = designer_rect(group, [566, 441], [85, 21]);
    let label = widgets::label(
        ui,
        "lbl_Options_General_Appearance",
        "Appearance:",
        label_rect,
    );
    trace::record(ui, "cb_Options_General_Appearance", Kind::Text, "", combo);
    let gui = &mut s.gui;
    widgets::scoped(ui, combo, |ui| {
        egui::ComboBox::from_id_salt("cb_Options_General_Appearance")
            .width(combo.width())
            .selected_text(gui.theme.name())
            .show_ui(ui, |ui| {
                for t in Theme::ALL {
                    // A pick, also of the theme shown, replaces an unknown stored value.
                    if ui.selectable_label(gui.theme == t, t.name()).clicked() {
                        gui.pick_theme(t);
                    }
                }
            })
            .response
    })
    .labelled_by(label.id);
}

#[cfg(test)]
mod tests {
    use super::super::fields::covered_area;
    use as_settings::Area;

    #[test]
    fn covered_area_yields_exact_bounds() {
        let a = Area {
            min_lat: 50.0,
            max_lat: 51.0,
            min_lon: 10.0,
            max_lon: 11.0,
        };
        let r = covered_area(&a).expect("valid area");
        assert_eq!(r.min_lat, 50.0);
        assert_eq!(r.max_lat, 51.0);
        assert_eq!(r.min_lon, 10.0);
        assert_eq!(r.max_lon, 11.0);
    }

    #[test]
    fn covered_area_rejects_reversed_latitudes() {
        let a = Area {
            min_lat: 51.0,
            max_lat: 50.0,
            min_lon: 10.0,
            max_lon: 11.0,
        };
        assert!(covered_area(&a).is_none());
    }
}
