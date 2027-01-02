//! Path profile tab (`InitializeCharts`, MapDlg.cs:2748): the path chart with the plane heights
//! and, below it, the zoomed terrain chart with the line of sight.

use crate::app::AppState;
use crate::charts::{profile, ProfileSeries};
use crate::pipeline::ChartPlane;
use crate::ui::palette;
use eframe::egui::{self, Align2, Color32};
use egui_plot::{
    Axis, AxisHints, Line, LineStyle, MarkerShape, Plot, PlotPoint, PlotPoints, Points, Text,
};

/// Top of the path chart's height axis [m]. The C# uses a fixed 20000 (MapDlg.cs:2768).
const PATH_TOP_M: f64 = 15_000.0;
/// Lowest top of the terrain chart's height axis [m], so a path over water keeps a valid range.
const MIN_TERRAIN_TOP_M: f64 = 10.0;
/// Width reserved for the height labels, so the distance axes of both charts line up.
const HEIGHT_AXIS_WIDTH: f32 = 64.0;

/// Top of the path chart. The minimum plane heights grow far beyond any plane towards the far
/// station, so they must not stretch the axis.
fn path_top(max_alt: f64) -> f64 {
    PATH_TOP_M.max(max_alt)
}

/// Top of the terrain chart: peak elevation + 10 %, and never below the antennas.
fn terrain_top(s: &ProfileSeries) -> f64 {
    let antennas = [s.los.first(), s.los.last()];
    antennas
        .into_iter()
        .flatten()
        .map(|p| p[1] * 1.1)
        .fold(s.elevation_y_max.max(MIN_TERRAIN_TOP_M), f64::max)
}

/// The ground as a filled line. A `Polygon` is filled as a convex shape, which would cover the
/// valleys between mountains.
fn ground(s: &ProfileSeries, color: Color32) -> Line<'static> {
    Line::new("Elevation", PlotPoints::from(s.elevation.clone()))
        .color(color)
        .fill(0.0)
        .fill_alpha(0.6)
}

/// A chart over the whole path with the heights 0 to `top`.
fn chart(id: &str, height: f32, end_x: f64, top: f64, dark: bool) -> Plot<'_> {
    Plot::new(id)
        .height(height)
        .allow_scroll(false)
        .allow_zoom(false)
        .allow_boxed_zoom(false)
        .allow_drag(false)
        .custom_x_axes(vec![palette::chart_axis(
            AxisHints::new_x().label("km"),
            Axis::X,
            dark,
        )])
        .custom_y_axes(vec![palette::chart_axis(
            AxisHints::new_y()
                .label("m")
                .min_thickness(HEIGHT_AXIS_WIDTH),
            Axis::Y,
            dark,
        )])
        .default_x_bounds(0.0, end_x.max(1.0))
        .default_y_bounds(0.0, top)
}

fn plane_points(planes: &[ChartPlane], color: Color32) -> Vec<Points<'static>> {
    planes
        .iter()
        .map(|p| {
            Points::new(p.call.clone(), vec![[p.dist_km, p.alt_m]])
                .shape(MarkerShape::Square)
                .radius(4.0)
                .color(color)
        })
        .collect()
}

pub fn show(ui: &mut egui::Ui, state: &AppState) {
    let Some(entry) = state.single_path() else {
        ui.label("No path");
        return;
    };
    let s: ProfileSeries = profile(
        &entry.path,
        &entry.terrain,
        f64::from(state.settings.planes_max_alt_m),
    );
    show_series(
        ui,
        &s,
        [&state.settings.my_call, &state.settings.dx_call],
        f64::from(state.settings.planes_max_alt_m),
        &state.tick.chart_lo,
        &state.tick.chart_hi,
    );
}

pub(crate) fn show_series(
    ui: &mut egui::Ui,
    s: &ProfileSeries,
    [my, dx]: [&str; 2],
    max_alt: f64,
    low: &[ChartPlane],
    high: &[ChartPlane],
) {
    if s.elevation.is_empty() {
        ui.label("Path profile not available yet");
        return;
    }
    let end_x = s.elevation.last().map_or(0.0, |p| p[0]);
    let dark = ui.visuals().dark_mode;
    let terrain = palette::CHART_TERRAIN.get(dark);
    // `pv_Path` above `pv_Elevation`, each with half of the tab (MapDlg.cs:6502-6507).
    let height = ((ui.available_height() - ui.spacing().item_spacing.y) / 2.0).max(0.0);
    path_chart(ui, s, [my, dx], max_alt, [low, high], height, end_x);
    let top = terrain_top(s);
    chart("path_elevation", height, end_x, top, dark).show(ui, |pu| {
        pu.set_plot_bounds_x(0.0..=end_x.max(1.0));
        pu.set_plot_bounds_y(0.0..=top);
        pu.line(ground(s, terrain));
        pu.line(
            Line::new("LOS", PlotPoints::from(s.los.clone())).color(palette::CHART_LOS.get(dark)),
        );
    });
}

/// `pm_Path`: terrain, minimum and maximum plane heights and the planes near the path.
fn path_chart(
    ui: &mut egui::Ui,
    s: &ProfileSeries,
    [my, dx]: [&str; 2],
    max_alt: f64,
    [low, high]: [&[ChartPlane]; 2],
    height: f32,
    end_x: f64,
) {
    let dark = ui.visuals().dark_mode;
    let top = path_top(max_alt);
    let min_h: Vec<[f64; 2]> = s.min_h_area.iter().map(|(u, l)| [u[0], *l]).collect();
    chart("path_profile", height, end_x, top, dark).show(ui, |pu| {
        pu.set_plot_bounds_x(0.0..=end_x.max(1.0));
        pu.set_plot_bounds_y(0.0..=top);
        pu.line(ground(s, palette::CHART_TERRAIN.get(dark)));
        pu.line(
            Line::new("Min H", PlotPoints::from(min_h))
                .color(palette::CHART_MIN_H.get(dark))
                .width(0.0)
                .fill(max_alt as f32)
                .fill_alpha(0.25),
        );
        pu.line(
            Line::new("Min H1", PlotPoints::from(s.min_h1.clone()))
                .color(palette::CHART_MIN_H1.get(dark)),
        );
        pu.line(
            Line::new("Min H2", PlotPoints::from(s.min_h2.clone()))
                .color(palette::CHART_MIN_H2.get(dark)),
        );
        pu.line(
            Line::new("Max H", PlotPoints::from(s.max_h.clone()))
                .color(palette::CHART_MAX_H.get(dark))
                .style(LineStyle::dotted_dense()),
        );
        let lo = palette::CHART_PLANE_LO.get(dark);
        let hi = palette::CHART_PLANE_HI.get(dark);
        for p in plane_points(low, lo)
            .into_iter()
            .chain(plane_points(high, hi))
        {
            pu.points(p);
        }
        pu.text(Text::new("My", PlotPoint::new(0.0, top), my).anchor(Align2::LEFT_TOP));
        pu.text(Text::new("DX", PlotPoint::new(end_x, top), dx).anchor(Align2::RIGHT_TOP));
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;

    /// 100 km with two mountains and a valley at sea level between them. The minimum heights
    /// reach 40 km, as on a long path.
    fn series() -> ProfileSeries {
        let elevation: Vec<[f64; 2]> = (0..=100)
            .map(|i| {
                let x = f64::from(i);
                let peak = |at: f64| (1_000.0 - (x - at).abs() * 100.0).max(0.0);
                [x, peak(25.0) + peak(75.0)]
            })
            .collect();
        let line = |f: &dyn Fn(f64) -> f64| elevation.iter().map(|p| [p[0], f(p[0])]).collect();
        ProfileSeries {
            min_h1: line(&|x| x * 400.0),
            min_h2: line(&|x| (100.0 - x) * 400.0),
            max_h: line(&|_| 12_200.0),
            min_h_area: elevation
                .iter()
                .map(|p| ([p[0], 12_200.0], 12_200.0))
                .collect(),
            los: line(&|_| 20.0),
            elevation_y_max: 1_100.0,
            elevation,
        }
    }

    #[test]
    fn height_axes_do_not_follow_the_minimum_plane_heights() {
        let s = series();
        assert_eq!(path_top(12_200.0), 15_000.0);
        assert_eq!(path_top(18_000.0), 18_000.0);
        assert_eq!(terrain_top(&s), 1_100.0);
        let sea = ProfileSeries {
            los: vec![[0.0, 30.0], [10.0, 20.0]],
            ..ProfileSeries::default()
        };
        assert!((terrain_top(&sea) - 33.0).abs() < 1e-9);
        assert_eq!(terrain_top(&ProfileSeries::default()), MIN_TERRAIN_TOP_M);
    }

    /// The filled ground of both charts follows the terrain: nothing is filled above the valley.
    #[test]
    fn valleys_between_mountains_stay_open() {
        let s = series();
        let mut h = Harness::builder()
            .with_size(egui::vec2(1000.0, 400.0))
            .build_ui(move |ui| show_series(ui, &s, ["TE1ST", "TE2ST"], 12_200.0, &[], &[]));
        h.run();
        let ctx = h.ctx.clone();
        let terrain = palette::CHART_TERRAIN.get(ctx.global_style().visuals.dark_mode);
        let fill: Color32 = egui::Rgba::from(terrain).to_opaque().multiply(0.6).into();
        let meshes: Vec<_> = h
            .output()
            .shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::Mesh(m) if m.vertices.first().is_some_and(|v| v.color == fill) => {
                    Some(m.clone())
                }
                _ => None,
            })
            .collect();
        assert_eq!(meshes.len(), 2, "one filled ground per chart");
        for m in &meshes {
            let b = m.calc_bounds();
            let valley = egui::pos2(b.center().x, b.top() + b.height() * 0.5);
            let peak = egui::pos2(b.left() + b.width() * 0.25, valley.y);
            let covers = |p: egui::Pos2| {
                m.indices.as_chunks::<3>().0.iter().any(|t| {
                    let [a, b, c] = t.map(|i| m.vertices[i as usize].pos);
                    let side = |a: egui::Pos2, b: egui::Pos2| {
                        (b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x)
                    };
                    let d = [side(a, b), side(b, c), side(c, a)];
                    d.iter().all(|v| *v >= 0.0) || d.iter().all(|v| *v <= 0.0)
                })
            };
            assert!(covers(peak), "the mountain is filled");
            assert!(!covers(valley), "the valley is open");
        }
    }
}
