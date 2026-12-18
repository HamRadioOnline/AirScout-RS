//! Optional live aircraft list for the Liquid Glass desktop layout.
use crate::app::AppState;
use crate::ui::{map_geom, palette};
use as_glass::style::{child, INK, MUTED, RULE};
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Rect, Sense, Ui};

pub fn aircraft(ui: &mut Ui, state: &mut AppState) {
    let area = ui.max_rect();
    if state.tick.shown.is_empty() {
        let text = if state.is_playing() {
            "Waiting for aircraft"
        } else {
            "Press Play to see live aircraft"
        };
        ui.painter().text(
            area.center_top() + vec2(0., 26.),
            Align2::CENTER_CENTER,
            text,
            FontId::proportional(13.),
            MUTED,
        );
        return;
    }
    let (title, body) = area.split_top_bottom_at_y(area.top() + 35.);
    let p = ui.painter();
    let y = title.center().y;
    // Keep track and altitude fixed. Reclaim the potential column for
    // callsigns when none of the aircraft has a predicted opportunity.
    let potential = state.tick.shown.iter().any(|plane| plane.potential > 0);
    let altitude_x = title.right() - 8.;
    let track_x = altitude_x - 65.;
    let potential_x = track_x - 61.;
    let call_end = if potential {
        potential_x - 35.
    } else {
        potential_x + 6.
    };
    p.text(
        pos2(title.left() + 4., y),
        Align2::LEFT_CENTER,
        "Flight",
        FontId::proportional(13.),
        MUTED,
    );
    for (x, label) in [(track_x, "Track"), (altitude_x, "Alt (m)")]
        .into_iter()
        .chain(potential.then_some((potential_x, "Pot.")))
    {
        p.text(
            pos2(x, y),
            Align2::RIGHT_CENTER,
            label,
            FontId::proportional(13.),
            MUTED,
        );
    }
    p.hline(title.x_range(), title.bottom(), (1., RULE));
    let mut list = child(ui, body);
    list.spacing_mut().item_spacing.y = 0.;
    // Sort only references; format and paint only the rows visible in this frame.
    let mut planes: Vec<_> = state.tick.shown.iter().collect();
    planes.sort_by(|a, b| {
        b.potential
            .cmp(&a.potential)
            .then(a.int_qrb.total_cmp(&b.int_qrb))
    });
    // Fit whole rows at the initial scroll position, even after resizing.
    let rows = (body.height() / 28.).round().max(1.);
    let height = body.height() / rows;
    list.spacing_mut().scroll.floating_allocated_width = 0.;
    list.spacing_mut().scroll.bar_width = 6.;
    egui::ScrollArea::vertical()
        .id_salt("traffic")
        .auto_shrink([false, false])
        .show_rows(&mut list, height, planes.len(), |ui, range| {
            for i in range {
                let plane = planes[i];
                let call = if plane.call.is_empty() || plane.call == "[unknown]" {
                    &plane.hex
                } else {
                    &plane.call
                };
                let selected = state.selected.as_ref() == Some(&plane.hex);
                let (r, response) =
                    ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::click());
                response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, call));
                let p = ui.painter();
                if selected || response.hovered() || response.has_focus() {
                    let bg = if selected {
                        ui.visuals().selection.bg_fill
                    } else {
                        Color32::from_white_alpha(20)
                    };
                    p.rect_filled(r, 3., bg);
                } else if i % 2 == 1 {
                    p.rect_filled(r, 0., Color32::from_white_alpha(6));
                }
                let col = palette::plane_text(crate::style::plane_color(plane.potential)).dark;
                let y = r.center().y;
                let font = FontId::monospace(13.);
                p.with_clip_rect(
                    r.intersect(Rect::from_min_max(r.min, pos2(call_end, r.bottom()))),
                )
                .text(
                    pos2(r.left() + 4., y),
                    Align2::LEFT_CENTER,
                    call,
                    FontId::monospace(14.),
                    if plane.potential > 0 { col } else { INK },
                );
                // True track, clockwise from north, like the map.
                let angle = plane.track.to_radians() as f32;
                let dir = vec2(angle.sin(), -angle.cos());
                let center = pos2(track_x - 41., y);
                let tip = center + dir * 5.;
                let stroke = (1.3, MUTED);
                p.line_segment([center - dir * 5., tip], stroke);
                for side in [-1., 1.] {
                    p.line_segment([tip, tip - dir * 4.5 + dir.rot90() * side * 3.5], stroke);
                }
                p.text(
                    pos2(track_x, y),
                    Align2::RIGHT_CENTER,
                    format!("{:03.0}°", plane.track.round().rem_euclid(360.)),
                    font.clone(),
                    MUTED,
                );
                let estimate = if plane.altitude_estimate() { "~" } else { "" };
                p.text(
                    pos2(altitude_x, y),
                    Align2::RIGHT_CENTER,
                    format!("{estimate}{:.0}", plane.alt_m()),
                    font.clone(),
                    INK,
                );
                if plane.potential > 0 {
                    p.text(
                        pos2(potential_x, y),
                        Align2::RIGHT_CENTER,
                        format!("{}%", plane.potential),
                        font,
                        col,
                    );
                }
                if response
                    .on_hover_ui(|ui| {
                        ui.strong(call);
                        if !plane.type_code.is_empty() && plane.type_code != "[unknown]" {
                            ui.label(&plane.type_code);
                        }
                        ui.label(format!(
                            "Altitude {estimate}{:.0} m · Potential {}%",
                            plane.alt_m(),
                            plane.potential
                        ));
                    })
                    .clicked()
                {
                    map_geom::toggle_selection(&mut state.selected, &plane.hex);
                }
            }
        });
}
