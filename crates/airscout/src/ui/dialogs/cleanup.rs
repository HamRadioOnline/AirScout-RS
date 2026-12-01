//! `CleanupDlg`: choose what `--clean` erases, on the shared Designer frame (D-051) at its
//! Designer layout (`CleanupDlg.Designer.cs`). `cb_LogFiles`, `cb_ElevationFiles` and
//! `cb_PluginFiles` are not drawn; the Rust-only tile-cache box, status label and "Continue
//! anyway" button trail the originals, and the client is 624×370 (D-057). The C# failure
//! message boxes are shown in the status label (D-058).

use crate::cleanup::CleanupDlg;
use crate::ui::forms::dialog::DesignerDialog;
use crate::ui::forms::geometry::designer_rect;
use crate::ui::forms::trace::{self, Kind};
use crate::ui::forms::widgets;
use crate::ui::options::fields::fitted_wrapped_centred_label;
use crate::ui::palette;
use eframe::egui::{self, vec2, Rect};

/// The modal id of the dialog.
pub const DIALOG_ID: &str = "cleanup_dlg";

/// The Designer caption (`CleanupDlg.Designer.cs:188`).
pub const CAPTION: &str = "AirScout Cleanup";

/// `label1.Text` (`CleanupDlg.Designer.cs:52`), its line break normalised.
const LABEL1: &str = "This will cleanup your AirScout database and user settings.\n\
Please choose which parts should be erased:";

/// The Designer client (624×317) and the 53 pt of the Rust-only rows below it (D-057).
const CLIENT: egui::Vec2 = vec2(624.0, 370.0);

/// A check box: its name, text, value, Designer location and Designer size.
type CheckRow<'a> = (&'a str, &'a str, &'a mut bool, [i32; 2], [i32; 2]);

/// A grown control keeps this much room to the right edge of the client.
const RIGHT_MARGIN: f32 = 12.0;

/// Draw the dialog on the Designer frame. It has no `AcceptButton` and no `CancelButton`, so
/// Enter and Escape do nothing; the × is [`CleanupDlg::close`] (Abort).
pub fn show(ctx: &egui::Context, dlg: &mut CleanupDlg) {
    dlg.poll();
    let ((), input) = DesignerDialog::new(DIALOG_ID, CAPTION, CLIENT).show(ctx, |ui, client| {
        body(ui, dlg, client.rect);
    });
    if input.close {
        dlg.close();
    }
    if dlg.busy() {
        ctx.request_repaint_after(std::time::Duration::from_millis(50));
    }
}

/// The seven Designer controls and the three Rust-only ones.
fn body(ui: &mut egui::Ui, dlg: &mut CleanupDlg, r: Rect) {
    let busy = dlg.busy();
    let failed = !dlg.errors.is_empty();
    fitted_wrapped_centred_label(ui, "label1", LABEL1, designer_rect(r, [38, 22], [501, 48]));
    // `CleanupDlg.cs:31` appends the directory to the Tmp box.
    let tmp = format!("Tmp Directory  [{}]", dlg.data_dir().join("Tmp").display());
    // After a failure a Retry runs the first plan (Task 9), so the boxes are locked.
    ui.add_enabled_ui(!failed && !busy, |ui| {
        let c = &mut dlg.choice;
        let boxes: [CheckRow; 5] = [
            (
                "cb_UserSettings",
                "User Settings",
                &mut c.settings,
                [42, 87],
                [107, 20],
            ),
            (
                "cb_AirScout_Database",
                "AirScout Database (Aircraft data and positions)",
                &mut c.aircraft_db,
                [42, 110],
                [305, 20],
            ),
            (
                "cb_ScoutBase_Database",
                "ScoutBase Database (Elevation, propagation and station data)",
                &mut c.scoutbase_db,
                [42, 133],
                [400, 20],
            ),
            ("cb_TmpFiles", &tmp, &mut c.tmp, [42, 205], [112, 20]),
            // Rust-only (D-057).
            (
                "cb_Cleanup_Tiles",
                "Map tile cache",
                &mut c.tiles,
                [42, 317],
                [229, 20],
            ),
        ];
        for (name, text, value, at, size) in boxes {
            widgets::grown_checkbox(
                ui,
                name,
                text,
                value,
                designer_rect(r, at, size),
                r.right() - RIGHT_MARGIN,
            );
        }
    });
    ui.add_enabled_ui(!busy, |ui| {
        let ok = if failed { "Retry" } else { "Continue" };
        if widgets::grown_button(ui, "btn_OK", ok, designer_rect(r, [152, 276], [114, 29]))
            .clicked()
        {
            dlg.apply();
        }
        let cancel = designer_rect(r, [323, 276], [114, 29]);
        if widgets::grown_button(ui, "btn_Cancel", "Cancel", cancel).clicked() {
            dlg.cancel();
        }
        let anyway = designer_rect(r, [466, 276], [114, 29]);
        if failed
            && widgets::grown_button(ui, "btn_Cleanup_ContinueAnyway", "Continue anyway", anyway)
                .clicked()
        {
            dlg.proceed_anyway();
        }
    });
    let status = if dlg.busy() {
        "Deleting...".to_string()
    } else {
        status_text(&dlg.errors)
    };
    let rect = designer_rect(r, [42, 340], [540, 18]);
    let label = if failed && !dlg.busy() {
        egui::RichText::new(status.as_str()).color(palette::ERROR_TEXT.of(ui))
    } else {
        egui::RichText::new(status.as_str())
    };
    trace::record(ui, "lbl_Cleanup_Status", Kind::Text, &status, rect);
    trace::painted(ui, "lbl_Cleanup_Status", Some(&status), |ui| {
        widgets::put_left(ui, rect, egui::Label::new(label).truncate())
    });
}

/// The C# message boxes (`MessageBox.Show(ex.Message, dir)`, `CleanupDlg.cs:98`) on one line:
/// each error is "<dir>: <error>", its line breaks (with the spaces around them) become one
/// space, and the errors are joined by "; " (D-058).
fn status_text(errors: &[String]) -> String {
    errors
        .iter()
        .map(|e| e.split('\n').map(str::trim).collect::<Vec<_>>().join(" "))
        .collect::<Vec<_>>()
        .join("; ")
}
