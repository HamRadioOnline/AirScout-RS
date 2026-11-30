//! Alarm tab (`tab_Options_Alarm`): the `Activate Alarm`, `Generate Alarm` and `Alarm Settings`
//! groups, all at their Designer rects.

use super::fields::{decimal_number, fitted_checkbox, fitted_label};
use crate::ui::forms::geometry::designer_rect;
use crate::ui::forms::widgets;
use as_settings::Settings;
use eframe::egui::Ui;

pub fn show(ui: &mut Ui, s: &mut Settings) {
    let body = ui.max_rect();
    let g = &mut s.gui;

    let activate = designer_rect(body, [3, 13], [506, 45]);
    widgets::group_box(ui, "groupBox21", "Activate Alarm", activate, |ui| {
        fitted_checkbox(
            ui,
            "cb_Options_Alarm_Activate",
            "Activate Alarm",
            &mut g.alarm_activate,
            designer_rect(activate, [13, 19], [94, 17]),
            activate,
        );
    });

    let generate = designer_rect(body, [3, 64], [506, 90]);
    widgets::group_box(ui, "groupBox20", "Generate Alarm", generate, |ui| {
        let caption = fitted_label(
            ui,
            "label56",
            "If a plane is heading towards the path with suitable altitude, generate an alarm at distance of:",
            designer_rect(generate, [10, 23], [443, 13]),
            generate.right(),
        );
        // `DoubleTextBox` F0, 0 ... 1000 km (`Designer.cs:7502-7505`).
        decimal_number(
            ui,
            "tb_Options_Alarm_Distance",
            &mut g.alarm_distance_km,
            Some(0.0..=1000.0),
            0,
            designer_rect(generate, [143, 49], [75, 22]),
        )
        .labelled_by(caption.id);
        widgets::label(
            ui,
            "label36",
            "km",
            designer_rect(generate, [249, 52], [21, 13]),
        );
    });

    let settings = designer_rect(body, [3, 160], [506, 96]);
    widgets::group_box(ui, "groupBox19", "Alarm Settings", settings, |ui| {
        fitted_checkbox(
            ui,
            "cb_Options_Alarm_BringWindowToFront",
            "Bring window to front",
            &mut g.alarm_bring_to_front,
            designer_rect(settings, [13, 30], [125, 17]),
            settings,
        );
        fitted_checkbox(
            ui,
            "cb_Options_Alarm_PlaySound",
            "Play sound",
            &mut g.alarm_play_sound,
            designer_rect(settings, [13, 53], [78, 17]),
            settings,
        );
    });

    ui.advance_cursor_after_rect(activate.union(settings));
}
