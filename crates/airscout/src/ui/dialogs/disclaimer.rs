//! `PlaneFeedDisclaimerDlg`: the text a feed asks the user to accept before it may be used, on
//! the shared Designer frame (D-051).

use super::text_dlgs::read_only_box;
use crate::ui::forms::dialog::DesignerDialog;
use crate::ui::forms::geometry::designer_rect;
use crate::ui::forms::widgets;
use as_settings::Settings;
use eframe::egui::{self, vec2};

/// Pending acceptance of one feed's disclaimer.
pub struct DisclaimerDlg {
    pub feed: String,
    pub text: String,
    /// The form caption: the Designer "Plane Feed Disclaimer" unless the opener sets another.
    pub caption: String,
}

/// The Designer caption (`PlaneFeedDisclaimerDlg.Designer.cs:81`).
pub const CAPTION: &str = "Plane Feed Disclaimer";

/// The modal id of the dialog.
pub const DIALOG_ID: &str = "feed_disclaimer_dlg";

/// What the user did with the dialog this frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DisclaimerResult {
    Open,
    Accept,
    Decline,
}

impl DisclaimerDlg {
    pub fn new(feed: &str, text: &str) -> Self {
        Self {
            feed: feed.to_string(),
            text: text.to_string(),
            caption: CAPTION.to_string(),
        }
    }

    /// Draw the dialog on the Designer frame: `tb_DisclaimerText` and the two buttons. Accept
    /// and Enter (the `AcceptButton`) accept; Decline, Escape (the `CancelButton`) and the ×
    /// decline. The feed name is not shown, as in the C#.
    pub fn show(&self, ctx: &egui::Context) -> DisclaimerResult {
        let ((accept, decline), input) =
            DesignerDialog::new(DIALOG_ID, &self.caption, vec2(482.0, 288.0))
                .accept_button(true)
                .cancel_button(true)
                .show(ctx, |ui, client| {
                    let r = client.rect;
                    read_only_box(
                        ui,
                        "tb_DisclaimerText",
                        designer_rect(r, [12, 12], [454, 210]),
                        true,
                        |ui| {
                            ui.add(egui::Label::new(self.text.as_str()).wrap());
                        },
                    );
                    let accept = widgets::button(
                        ui,
                        "btn_DeepLinkDlg_Accept",
                        "&Accept",
                        designer_rect(r, [135, 253], [75, 23]),
                    )
                    .clicked();
                    let decline = widgets::button(
                        ui,
                        "btn_DeepLinkDlg_Decline",
                        "&Decline",
                        designer_rect(r, [231, 253], [75, 23]),
                    )
                    .clicked();
                    (accept, decline)
                });
        if accept || input.enter {
            DisclaimerResult::Accept
        } else if decline || input.escape || input.close {
            DisclaimerResult::Decline
        } else {
            DisclaimerResult::Open
        }
    }
}

/// The user picked feed `name` for `slot` in `draft`: a feed whose disclaimer is not yet
/// accepted returns the dialog to show and leaves the slot alone; any other feed is selected at
/// once.
pub fn select_feed(draft: &mut Settings, slot: usize, name: &str) -> Option<DisclaimerDlg> {
    let text = as_feeds::registry::feed_by_name(name).and_then(|f| f.disclaimer());
    match text {
        Some(t) if !draft.feeds_disclaimer_accepted.contains(&name.to_string()) => {
            Some(DisclaimerDlg::new(name, t))
        }
        _ => {
            draft.set_feed_slot(slot, name.to_string());
            None
        }
    }
}

/// Apply the answer to `dlg`: Accept remembers the feed and selects it, Decline keeps the old
/// one. Returns the dialog while it is still open.
pub fn resolve(
    draft: &mut Settings,
    slot: usize,
    dlg: DisclaimerDlg,
    result: DisclaimerResult,
) -> Option<DisclaimerDlg> {
    match result {
        DisclaimerResult::Open => Some(dlg),
        DisclaimerResult::Accept => {
            if !draft.feeds_disclaimer_accepted.contains(&dlg.feed) {
                draft.feeds_disclaimer_accepted.push(dlg.feed.clone());
            }
            draft.set_feed_slot(slot, dlg.feed);
            None
        }
        DisclaimerResult::Decline => None,
    }
}
