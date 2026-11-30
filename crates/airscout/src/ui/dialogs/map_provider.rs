//! `MapProviderDlg`: the Great Maps terms of use that the Options map provider list shows on
//! every drop-down until they are accepted (`OptionsDlg.cs:1244-1277`), on the shared Designer
//! frame (D-051). Accept stores only a flag, no machine or user identifier (D-053).

use super::text_dlgs::read_only_box;
use crate::ui::forms::dialog::DesignerDialog;
use crate::ui::forms::geometry::designer_rect;
use crate::ui::forms::widgets;
use crate::ui::options::fields::small_wrapped_label;
use eframe::egui::{self, vec2};

/// The modal id of the dialog.
pub const DIALOG_ID: &str = "map_provider_dlg";

/// The Designer caption (`MapProviderDlg.Designer.cs:80`).
pub const CAPTION: &str = "Map Provider - Term of Use";

/// `richTextBox1.Text`, verbatim from `MapProviderDlg.resx` (the upstream typo "auhor" kept).
/// The URL is plain text, not a link.
pub const TERMS: &str = "The map selection is part of the Great Maps Open Source library\n\
(see http://greatmaps.codeplex.com/).\n\
\n\
WARNING: This software can access different map providers and may violate their Terms of Service.\n\
\n\
By clicking on Accept you understand that you are\n\
\n\
\x20                                   DOING THAT AT YOUR OWN RISK.\n\
\n\
The auhor of this software will not be responsible in any case.";

/// The Rust-only note below the buttons (D-053).
pub const PORT_NOTE: &str =
    "AirScout-RS draws its maps with the walkers library, not with Great Maps.";

/// What the user did with the dialog this pass.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MapProviderResult {
    Open,
    Accept,
    Decline,
}

/// Draw the dialog: `richTextBox1`, `btn_MapProviderDlg_Accept`, `btn_MapProviderDlg_Decline`
/// and the Rust-only `lbl_MapProviderDlg_Port` below them, in a client 24 pt taller than the
/// Designer 478×293 (D-053). Accept and Enter (the `AcceptButton`) accept; Decline, Escape
/// (the `CancelButton`) and the × decline.
pub fn show(ctx: &egui::Context) -> MapProviderResult {
    let ((accept, decline), input) = DesignerDialog::new(DIALOG_ID, CAPTION, vec2(478.0, 317.0))
        .accept_button(true)
        .cancel_button(true)
        .show(ctx, |ui, client| {
            let r = client.rect;
            read_only_box(
                ui,
                "richTextBox1",
                designer_rect(r, [12, 12], [454, 210]),
                true,
                |ui| {
                    ui.add(egui::Label::new(TERMS).wrap());
                },
            );
            let accept = widgets::button(
                ui,
                "btn_MapProviderDlg_Accept",
                "&Accept",
                designer_rect(r, [148, 258], [75, 23]),
            )
            .clicked();
            let decline = widgets::button(
                ui,
                "btn_MapProviderDlg_Decline",
                "&Decline",
                designer_rect(r, [246, 258], [75, 23]),
            )
            .clicked();
            small_wrapped_label(
                ui,
                "lbl_MapProviderDlg_Port",
                PORT_NOTE,
                designer_rect(r, [12, 287], [454, 24]),
            );
            (accept, decline)
        });
    if accept || input.enter {
        MapProviderResult::Accept
    } else if decline || input.escape || input.close {
        MapProviderResult::Decline
    } else {
        MapProviderResult::Open
    }
}
