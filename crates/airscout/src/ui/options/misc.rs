//! Misc. tab (`tab_Options_Misc`): the page caption, the Open Directories group, the Donate
//! button and the News Feed group, all at their Designer rects. The Log and Plugin directory
//! buttons are omitted (Decision 4, D-038); `pictureBox4` is an image and stays empty space
//! (D-007, D-039).

use super::fields::{fitted_button, fitted_checkbox};
use crate::ui::forms::geometry::designer_rect;
use crate::ui::forms::widgets;
use as_settings::Settings;
use eframe::egui::Ui;

/// What the user clicked on the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MiscAction {
    /// `btn_Options_Open_AirScoutDirectory`: the program directory.
    OpenProgramDir,
    /// `btn_Options_Open_TmpDirectory`: the data directory's `Tmp` folder.
    OpenTmpDir,
    /// `pb_Donate`: open `Donate_URL` in the browser.
    Donate,
}

/// Draw the page. `tmp_available` is false without a data directory: the Tmp button is then
/// disabled (there is no folder to open).
pub fn show(ui: &mut Ui, s: &mut Settings, tmp_available: bool) -> Option<MiscAction> {
    let body = ui.max_rect();
    let mut action = None;
    widgets::label(
        ui,
        "label143",
        "You can change various settings here or do miscellaneous actions here.\n\
         Most of them were not directly related to one of the Options categories.",
        designer_rect(body, [14, 14], [635, 78]),
    );

    let dirs = designer_rect(body, [18, 108], [306, 158]);
    widgets::group_box(ui, "groupBox15", "Open Directories", dirs, |ui| {
        if fitted_button(
            ui,
            "btn_Options_Open_AirScoutDirectory",
            "Open AirScout Program Directory in Explorer Window",
            designer_rect(dirs, [18, 20], [265, 27]),
            dirs.right(),
        )
        .on_hover_text("Click to open AirScout's program directory in Explorer window.")
        .clicked()
        {
            action = Some(MiscAction::OpenProgramDir);
        }
        ui.add_enabled_ui(tmp_available, |ui| {
            if fitted_button(
                ui,
                "btn_Options_Open_TmpDirectory",
                "Open AirScout Tmp Directory in Explorer Window",
                designer_rect(dirs, [18, 86], [265, 27]),
                dirs.right(),
            )
            .on_hover_text("Click to see your temp files in Explorer window. ")
            .on_disabled_hover_text("No data directory.")
            .clicked()
            {
                action = Some(MiscAction::OpenTmpDir);
            }
        });
    });

    // `pb_Donate`: a text button instead of the image (Decision 13, D-039).
    let donate = designer_rect(body, [18, 272], [306, 113]);
    if fitted_button(ui, "pb_Donate", "Donate", donate, body.right())
        .on_hover_text("Click here to open a browser window with link.")
        .clicked()
    {
        action = Some(MiscAction::Donate);
    }

    let group = designer_rect(body, [18, 397], [306, 45]);
    widgets::group_box(ui, "groupBox35", "News Feed", group, |ui| {
        fitted_checkbox(
            ui,
            "cb_Options_NewsFeed",
            "Notify me on news published by www.airscout.eu",
            &mut s.gui.news_feed_enabled,
            designer_rect(group, [6, 19], [257, 17]),
            group,
        );
    });
    ui.advance_cursor_after_rect(dirs.union(group));
    action
}
