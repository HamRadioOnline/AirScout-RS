//! `wp_PlaneFeeds`: the three plane feed slots (`FirstRunWizard.cs:1395-1630`). Each combo
//! lists `[none]` and then every registry feed, a feed's info as its hover text (plan
//! Decision 4, D-049). A feed whose disclaimer is not yet accepted opens the disclaimer; the
//! slot that opened it takes the feed on Accept and keeps its feed on Decline.

use super::WizardState;
use crate::ui::dialogs::disclaimer;
use crate::ui::forms::geometry::designer_rect;
use crate::ui::options::planes::{feed_combo_at, FeedAction};
use crate::ui::options::{fitted_label, fitted_wrapped_label};
use eframe::egui::{Rect, Ui};

/// `label20` (`FirstRunWizard.resx:175-181`, `\r\n` normalised).
const INTRO: &str = "Plane feeds are necessary to get aircraft positions in real time.\nYou can choose between web feeds, local feeds or dummy feed only for demonstration.\nYou can combine up to three different feeds.\n\nPlease enter at least one plane feed to continue.";

/// One row per slot: `(slot, caption name, caption, combo name, y)`
/// (`FirstRunWizard.Designer.cs:1060-1121`).
const ROWS: [(usize, &str, &str, &str, i32); 3] = [
    (1, "label14", "Plane Feed 1:", "cb_PlaneFeed1", 184),
    (2, "label15", "Plane Feed 2:", "cb_PlaneFeed2", 213),
    (3, "label16", "Plane Feed 3:", "cb_PlaneFeed3", 242),
];

/// Draw `wp_PlaneFeeds` in `page`. `label13`, an empty 0×15 stub (`Designer.cs:1123-1129`), is
/// not drawn. The combos come in their TabIndex order (3, 4, 5) after the captions.
pub(super) fn show(ui: &mut Ui, page: Rect, st: &mut WizardState) {
    fitted_wrapped_label(
        ui,
        "label20",
        INTRO,
        designer_rect(page, [29, 34], [521, 85]),
    );
    let combo_x = designer_rect(page, [119, 0], [0, 0]).left();
    let captions = ROWS.map(|(_, name, text, _, y)| {
        fitted_label(
            ui,
            name,
            text,
            designer_rect(page, [12, y], [101, 21]),
            combo_x,
        )
        .id
    });
    for ((slot, _, _, name, y), label) in ROWS.into_iter().zip(captions) {
        let rect = designer_rect(page, [119, y], [431, 26]);
        if let FeedAction::Select(slot, feed) =
            feed_combo_at(ui, &st.draft, slot, name, rect, label)
        {
            st.disclaimer_dlg =
                disclaimer::select_feed(&mut st.draft, slot, &feed).map(|d| (slot, d));
        }
    }
}
