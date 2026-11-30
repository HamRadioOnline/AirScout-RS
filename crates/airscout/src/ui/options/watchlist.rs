//! Watchlist tab (`tab_Options_Watchlist`): the `Info` and `General` groups and the Manage and
//! Clear buttons, all at their Designer rects. The three picture boxes of `Info` are images
//! without text and stay empty space (D-007, D-039).

use super::fields::{
    fitted_button, fitted_checkbox, fitted_label, fitted_wrapped_label, whole_number,
};
use crate::ui::forms::geometry::designer_rect;
use crate::ui::forms::widgets;
use crate::wintest_watch::options_watchlist_buttons_enabled;
use as_settings::Settings;
use eframe::egui::Ui;

/// `label37.Text` (`OptionsDlg.resx:286-295`), verbatim.
const LABEL37: &str = "Watchlist allows you to pick a number of stations out of your database. \n\
This is very helpful especially when working in Multi-Path Mode. \n\
\n\
All stations on watchlist can be shown on map with small markers and callsign labels for quick showing/hiding path to them.\n\
\n\
If a station is selected from watchlist by checking the assigned checkbox, path is shown on map and entry is coloured according to aircraft scatter potential.\n\
\n\
Watchlist can be synchronized with ON4KST chat user list instead of a local managed list to show all stations currently logged in in chat (Needs wtKST software and network functions enabbled).";

/// Draw the page; `true` when "Manage Watchlist" was clicked (the dialog opens the child).
/// "Clear Watchlist" clears the draft's watchlist at once (Decision 14).
pub fn show(ui: &mut Ui, s: &mut Settings) -> bool {
    let body = ui.max_rect();

    let info = designer_rect(body, [6, 6], [659, 381]);
    widgets::group_box(ui, "groupBox50", "Info", info, |ui| {
        fitted_wrapped_label(
            ui,
            "label37",
            LABEL37,
            designer_rect(info, [3, 171], [488, 202]),
        );
    });

    let general = designer_rect(body, [3, 393], [479, 75]);
    widgets::group_box(ui, "groupBox17", "General", general, |ui| {
        // `Int32TextBox` 1 ... 1000 (`Designer.cs:7773-7775`).
        let field = designer_rect(general, [395, 20], [47, 22]);
        let caption = fitted_label(
            ui,
            "label31",
            "Number of entrys to keep in list:",
            designer_rect(general, [6, 24], [155, 13]),
            field.left(),
        );
        whole_number(
            ui,
            "tb_Options_Watchlist_MaxCount",
            &mut s.watchlist_max_count,
            1..=1000,
            field,
        )
        .labelled_by(caption.id);
        // Enabled only with the network server (`Designer.cs:7756-7757`, #215).
        ui.add_enabled_ui(s.server.activate, |ui| {
            fitted_checkbox(
                ui,
                "cb_Options_Watchlist_SyncWithKST",
                "Keep in sync with KST user list (needs wtKST > V3.1 and network functions activated):",
                &mut s.watchlist_sync_with_kst,
                designer_rect(general, [6, 47], [436, 17]),
                general,
            );
        });
    });

    // Both buttons only while the list is not synced with KST (`OptionsDlg.cs:3168-3173`).
    let mut manage = false;
    ui.add_enabled_ui(
        options_watchlist_buttons_enabled(s.watchlist_sync_with_kst),
        |ui| {
            manage = fitted_button(
                ui,
                "btn_Options_Watchlist_Manage",
                "Manage Watchlist",
                designer_rect(body, [526, 405], [113, 23]),
                body.right(),
            )
            .clicked();
            if fitted_button(
                ui,
                "btn_Options_Watchlist_Clear",
                "Clear Watchlist",
                designer_rect(body, [526, 434], [113, 23]),
                body.right(),
            )
            .clicked()
            {
                s.watchlist.0.clear();
            }
        },
    );

    ui.advance_cursor_after_rect(info.union(general));
    manage
}
