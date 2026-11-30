//! Spectrum tab (`tab_Options_SpecLab`): the `Spectrum Lab Settings` group with all its
//! controls at their Designer rects.

use super::fields::{
    fitted_checkbox, fitted_label, fitted_wrapped_label, text_field, whole_number,
};
use crate::ui::forms::geometry::designer_rect;
use crate::ui::forms::widgets;
use as_settings::Settings;
use eframe::egui::Ui;

/// `label65.Text` (`OptionsDlg.resx`).
const LABEL65: &str = "AirScout can get FFT data from Spectrum Lab software via Network. You must \
have Spectrum Lab software installed with default settings. Do not forget to activate http - \
server functionaltiy in Spectrum Lab.";

pub fn show(ui: &mut Ui, s: &mut Settings) {
    let body = ui.max_rect();
    let l = &mut s.speclab;
    let group = designer_rect(body, [3, 13], [506, 279]);
    widgets::group_box(ui, "groupBox3", "Spectrum Lab Settings", group, |ui| {
        let at = |location, size| designer_rect(group, location, size);
        fitted_wrapped_label(ui, "label65", LABEL65, at([15, 30], [441, 57]));
        fitted_checkbox(
            ui,
            "cb_SpecLab_Enabled",
            "Activate Connection",
            &mut l.enabled,
            at([18, 90], [122, 17]),
            group,
        );

        let url = at([109, 126], [347, 20]);
        let caption = fitted_label(
            ui,
            "label64",
            "Server URL",
            at([15, 129], [63, 13]),
            url.left(),
        );
        text_field(ui, "tb_SpecLab_URL", &mut l.url, url).labelled_by(caption.id);

        let file = at([109, 153], [347, 20]);
        let caption = fitted_label(
            ui,
            "label63",
            "Server Filename:",
            at([15, 156], [86, 13]),
            file.left(),
        );
        text_field(ui, "tb_SpecLab_FileName", &mut l.file_name, file).labelled_by(caption.id);

        // `Int32TextBox` 0 ... 10000 Hz (`Designer.cs:7584-7605`).
        let f1 = at([109, 179], [60, 22]);
        let caption = fitted_label(ui, "label66", "F1:", at([17, 182], [22, 13]), f1.left());
        whole_number(ui, "tb_Options_SpecLab_F1", &mut l.f1, 0..=10_000, f1)
            .labelled_by(caption.id);
        widgets::label(ui, "label67", "Hz", at([175, 182], [20, 13]));

        let f2 = at([109, 205], [60, 22]);
        let caption = fitted_label(ui, "label69", "F2:", at([17, 208], [22, 13]), f2.left());
        whole_number(ui, "tb_Options_SpecLab_F2", &mut l.f2, 0..=10_000, f2)
            .labelled_by(caption.id);
        widgets::label(ui, "label68", "Hz", at([175, 208], [20, 13]));

        // `DoubleTextBox` 0 ... 100 s (`Designer.cs:7570-7578`); the setting holds whole
        // seconds. The poller waits at least 1 s (`speclab::poll_interval`).
        let update = at([106, 230], [63, 22]);
        let caption = fitted_label(
            ui,
            "label71",
            "Update Interval:",
            at([17, 234], [83, 13]),
            update.left(),
        );
        whole_number(
            ui,
            "tb_Options_SpecLab_UpdateInterval",
            &mut l.update_s,
            0..=100,
            update,
        )
        .labelled_by(caption.id);
        widgets::label(ui, "label70", "sec", at([175, 234], [24, 13]));
    });
    ui.advance_cursor_after_rect(group);
}

/// The Spectrum page's departing check (`tab_Options_SpecLab_Validating`,
/// `OptionsDlg.cs:2608-2615`); it also blocks OK.
pub fn validate(s: &Settings) -> Vec<String> {
    let mut e = Vec::new();
    if s.speclab.f1 > s.speclab.f2 {
        e.push("F1 must be lesser than F2.".to_string());
    }
    e
}
