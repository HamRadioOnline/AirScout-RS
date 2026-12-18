//! Path profile tab (`pv_Path_Paint`, MapDlg.cs:4705): terrain, minimum plane heights, line of
//! sight and the planes near the path.

use crate::app::AppState;
use crate::charts::{profile, ProfileSeries};
use crate::pipeline::ChartPlane;
use crate::ui::palette;
use eframe::egui::{self, Color32};
use egui_plot::{
    Axis, AxisHints, Line, LineStyle, MarkerShape, Plot, PlotPoint, PlotPoints, Points, Polygon,
    Text,
};

/// Closed polygon between an upper and a lower edge.
fn band(upper: &[[f64; 2]], lower: &[[f64; 2]]) -> Vec<[f64; 2]> {
    upper.iter().chain(lower.iter().rev()).copied().collect()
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
    let ground: Vec<[f64; 2]> = s.elevation.iter().map(|p| [p[0], 0.0]).collect();
    let min_h_lower: Vec<[f64; 2]> = s.min_h_area.iter().map(|(u, l)| [u[0], *l]).collect();
    let max_h_upper: Vec<[f64; 2]> = s.min_h_area.iter().map(|(u, _)| *u).collect();
    let end_x = s.elevation.last().map_or(0.0, |p| p[0]);
    let top = s.elevation_y_max.max(max_alt);
    let dark = ui.visuals().dark_mode;
    let terrain = palette::CHART_TERRAIN.get(dark);
    let min_h = palette::CHART_MIN_H.get(dark);
    Plot::new("path_profile")
        .allow_scroll(false)
        .custom_x_axes(vec![palette::chart_axis(
            AxisHints::new_x().label("km"),
            Axis::X,
            dark,
        )])
        .custom_y_axes(vec![palette::chart_axis(
            AxisHints::new_y().label("m"),
            Axis::Y,
            dark,
        )])
        .include_y(0.0)
        .include_y(top)
        .show(ui, |pu| {
            pu.polygon(
                Polygon::new("Elevation", band(&s.elevation, &ground))
                    .fill_color(terrain.gamma_multiply(0.6))
                    .stroke((1.0, terrain)),
            );
            pu.polygon(
                Polygon::new("Min H", band(&max_h_upper, &min_h_lower))
                    .fill_color(min_h.gamma_multiply(0.25))
                    .stroke((0.0, min_h)),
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
            pu.line(
                Line::new("LOS", PlotPoints::from(s.los.clone()))
                    .color(palette::CHART_LOS.get(dark)),
            );
            let lo = palette::CHART_PLANE_LO.get(dark);
            let hi = palette::CHART_PLANE_HI.get(dark);
            for p in plane_points(low, lo)
                .into_iter()
                .chain(plane_points(high, hi))
            {
                pu.points(p);
            }
            pu.text(Text::new("My", PlotPoint::new(0.0, top), my));
            pu.text(Text::new("DX", PlotPoint::new(end_x, top), dx));
        });
}
