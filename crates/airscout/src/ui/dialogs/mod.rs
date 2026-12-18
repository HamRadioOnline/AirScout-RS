//! Modal dialogs, drawn as egui windows over the main window.

pub mod cleanup;
pub mod crossing_history;
pub mod db_maintenance;
pub mod delete_station;
pub mod disclaimer;
pub mod download_area;
pub(crate) mod feed_file;
pub mod feed_settings;
pub mod folder_dlg;
pub mod history_url;
pub mod horizon;
pub mod map_provider;
pub mod map_station;
pub mod obstructions;
pub mod plane_history;
pub mod set_time;
pub mod text_dlgs;
pub mod traffic;
pub mod watchlist;
pub mod wizard;

use crate::app::AppState;
use crate::ui::options::OptionsOutcome;
use eframe::egui;

/// Show the open dialogs.
pub fn show(ctx: &egui::Context, state: &mut AppState) {
    let _ = show_with_glass(ctx, state, None);
}

/// Show the open dialogs, optionally embedding Liquid Glass controls in Options → General.
/// Returns `Some(true)` if Options closed with OK, `Some(false)` if it closed with Cancel.
pub fn show_with_glass(
    ctx: &egui::Context,
    state: &mut AppState,
    glass: Option<&mut as_glass::backdrop::Background>,
) -> Option<bool> {
    let mut options_result = None;
    if let Some(mut dlg) = state.watchlist_dlg.take() {
        match watchlist::show(ctx, &mut dlg) {
            watchlist::DlgResult::Open => state.watchlist_dlg = Some(dlg),
            watchlist::DlgResult::Ok => state.apply_watchlist(dlg.selected()),
            watchlist::DlgResult::Cancel => {}
        }
    }
    if let Some(mut dlg) = state.options_dlg.take() {
        state.feed_options_dlg(&mut dlg);
        state.resolve_options_station_calls(&mut dlg);
        state.request_options_station_details(&mut dlg);
        let outcome = dlg.show_with_glass(ctx, glass);
        // The Manage child of the Watchlist page edits the draft only (Decision 14).
        if let Some(area) = dlg.take_stations_request() {
            state.load_options_stations(area);
            ctx.request_repaint();
        }
        if let Some(entries) = dlg.take_watchlist_result() {
            dlg.draft.watchlist.0 = state.watchlist_items(&dlg.draft, &entries);
            dlg.draft.watchlist.sort();
            ctx.request_repaint();
        }
        if let Some(request) = dlg.take_feed_file_request() {
            state.apply_options_feed_file(&mut dlg, request);
            ctx.request_repaint();
        }
        // The callsign import writes at once, off the UI thread (Decision 7).
        if let Some(path) = dlg.take_import_request() {
            state.import_callsigns(&mut dlg, path);
            ctx.request_repaint();
        }
        // The Path tab's export reads the committed settings (Decision 8).
        if dlg.take_export_click() {
            state.open_path_export(&mut dlg);
            ctx.request_repaint();
        }
        if let Some(out) = dlg.take_export_request() {
            state.export_elevation_path(&mut dlg, out);
            ctx.request_repaint();
        }
        if state.resolve_options_station_calls(&mut dlg) {
            ctx.request_repaint();
        }
        match outcome {
            None => {
                state.request_options_station_details(&mut dlg);
                let request = dlg.take_request().map(|r| (r, dlg.draft.clone()));
                let maint = dlg.take_maint_request();
                // A file name of the Database tab or a Misc. button: open the directory
                // (Decision 3).
                if let Some(dir) = dlg.take_open_dir_request() {
                    dlg.open_dir_finished(crate::open_dir::open_directory(&dir));
                    ctx.request_repaint();
                }
                let views = dlg.take_view_requests();
                state.options_dlg = Some(dlg);
                for r in views {
                    state.on_view_request(r);
                }
                if let Some((action, draft)) = request {
                    state.open_station_dialog(action, &draft);
                }
                if let Some(a) = maint {
                    state.on_maint_action(a);
                }
            }
            Some(OptionsOutcome::Ok(_)) => match state.write_options_station_edits(&dlg) {
                Ok(()) => {
                    state.cancel_view_jobs();
                    state.apply_options(dlg.draft);
                    state.options_closed();
                    options_result = Some(true);
                }
                Err(error) => {
                    dlg.retain_write_error(error);
                    state.options_dlg = Some(dlg);
                    ctx.request_repaint();
                }
            },
            Some(OptionsOutcome::Cancel) => {
                state.cancel_view_jobs();
                state.options_closed();
                options_result = Some(false);
            }
        }
    }
    db_maintenance::show(ctx, state);
    download_area::show(ctx, state);
    if let Some(mut dlg) = state.obstructions_dlg.take() {
        match dlg.show(ctx) {
            watchlist::DlgResult::Open => state.obstructions_dlg = Some(dlg),
            watchlist::DlgResult::Ok => state.store_obstruction(dlg.model, &dlg.result()),
            watchlist::DlgResult::Cancel => {}
        }
    }
    if let Some(mut dlg) = state.set_time_dlg.take() {
        match dlg.show(ctx) {
            set_time::SetTimeResult::Open => state.set_time_dlg = Some(dlg),
            set_time::SetTimeResult::Ok(edits) => state.apply_time(edits),
            set_time::SetTimeResult::Cancel => {}
        }
    }
    if let Some(mut dlg) = state.horizon_dlg.take() {
        let action = dlg.show(ctx);
        // Both lookups the dialog asked for this frame, each on its own request state.
        for q in [dlg.station_elevation.take(), dlg.pointer_elevation.take()]
            .into_iter()
            .flatten()
        {
            state.request_point_elevation(q);
        }
        // The plot view is a setting, written back only once the user chose one: into the
        // Options draft when Options opened the dialog, else into the settings. Map leaves
        // `horizon_plot_polar` as it is.
        if dlg.mode_edited {
            let gui = match &mut state.options_dlg {
                Some(o) => &mut o.draft.gui,
                None => &mut state.settings.gui,
            };
            gui.horizon_plot_map = dlg.mode == horizon::PlotMode::Map;
            if dlg.mode != horizon::PlotMode::Map {
                gui.horizon_plot_polar = dlg.mode == horizon::PlotMode::Polar;
            }
        }
        state.horizon_dlg = Some(dlg);
        match action {
            horizon::HorizonAction::None => {}
            horizon::HorizonAction::Calculate => state.horizon_start(),
            horizon::HorizonAction::Export => state.horizon_export(),
            horizon::HorizonAction::Close => state.horizon_close(),
        }
    }
    options_result
}
