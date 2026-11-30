//! `LicenseDlg` and `ElevationCopyrightDlg`: read-only texts opened from Options, on the shared
//! Designer frame (D-051). The Courier New font of both boxes is not used (D-004).

use crate::ui::forms::dialog::DesignerDialog;
use crate::ui::forms::geometry::designer_rect;
use crate::ui::forms::{trace, widgets};
use crate::ui::options::info;
use as_elevation::ElevationModel;
use eframe::egui::{self, vec2, Align, Layout, Rect, ScrollArea, Stroke, StrokeKind, UiBuilder};

/// The modal id of `LicenseDlg`.
pub const LICENSE_ID: &str = "license_dlg";
/// The modal id of `ElevationCopyrightDlg`.
pub const COPYRIGHT_ID: &str = "elevation_copyright_dlg";

/// `LicenseDlg`: the license in `rtb_License` (the C# reads the `license` file,
/// `LicenseDlg.cs:19-33`) and `btn_Options_License_OK`. The form has no `AcceptButton` and no
/// `CancelButton`. True once Close or the × was clicked.
pub fn license(ctx: &egui::Context) -> bool {
    let (ok, input) = DesignerDialog::new(LICENSE_ID, "LicenseDlg", vec2(623.0, 722.0)).show(
        ctx,
        |ui, client| {
            let r = client.rect;
            read_only_box(
                ui,
                "rtb_License",
                designer_rect(r, [12, 12], [599, 659]),
                true,
                |ui| {
                    ui.add(egui::Label::new(info::LICENSE).wrap());
                },
            );
            widgets::button(
                ui,
                "btn_Options_License_OK",
                "Close",
                designer_rect(r, [266, 687], [75, 23]),
            )
            .clicked()
        },
    );
    ok || input.close
}

/// `ElevationCopyrightDlg` for `model`: the caption and the text that the Options copyright
/// buttons set (`OptionsDlg.cs:1466` and its four copies), each line centred
/// (`ElevationCopyrightDlg.cs:24-29`) in the borderless `rtb_Copyright` docked Fill. No
/// buttons; a click outside closes it, as the C# form closes on `Leave`. True once it was
/// closed.
pub fn elevation_copyright(ctx: &egui::Context, model: ElevationModel) -> bool {
    let caption = format!("{} Copyright Information", model.dir_name());
    let ((), input) = DesignerDialog::new(COPYRIGHT_ID, &caption, vec2(1077.0, 253.0))
        .close_on_click_outside(true)
        .show(ctx, |ui, client| {
            read_only_box(ui, "rtb_Copyright", client.rect, false, |ui| {
                ui.with_layout(Layout::top_down(Align::Center), |ui| {
                    for line in model.copyright().lines() {
                        ui.add(egui::Label::new(line.trim_end()).wrap());
                    }
                });
            });
        });
    input.close
}

/// A read-only rich-text box `name` at `rect` on the white of the C# boxes
/// (`visuals.extreme_bg_color`), with a border unless `border` is false; `body` draws its text
/// in a vertical scroll area. Recorded as a container: a rich-text box is not a checked kind.
pub(crate) fn read_only_box(
    ui: &mut egui::Ui,
    name: &str,
    rect: Rect,
    border: bool,
    body: impl FnOnce(&mut egui::Ui),
) {
    trace::scope(ui, name, rect, |ui| {
        let visuals = ui.visuals();
        let stroke = if border {
            visuals.widgets.noninteractive.bg_stroke
        } else {
            Stroke::NONE
        };
        ui.painter().rect(
            rect,
            0.0,
            visuals.extreme_bg_color,
            stroke,
            StrokeKind::Inside,
        );
        let inner = rect.shrink(if border { 3.0 } else { 1.0 });
        let mut child = ui.new_child(
            UiBuilder::new()
                .max_rect(inner)
                .layout(Layout::top_down(Align::Min)),
        );
        child.shrink_clip_rect(inner);
        ScrollArea::vertical()
            .id_salt((name, "scroll"))
            .auto_shrink([false, false])
            .max_height(inner.height())
            .show(&mut child, body);
    });
}
