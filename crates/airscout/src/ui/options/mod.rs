//! Options dialog (`OptionsDlg` of the original): edits a draft of the settings in tabs; OK
//! hands the validated draft back, Cancel drops it.

mod alarm;
mod cat;
mod coverage;
mod database;
mod elevation;
pub(crate) mod fields;
mod general;
pub(crate) mod info;
mod map;
mod misc;
pub mod network;
mod path;
pub(crate) mod planes;
mod speclab;
pub mod stations;
mod tmp_file;
mod track;
mod watchlist;

use crate::coverage::GridRequest;
use crate::maintenance::DbId;
use crate::ui::dialogs::disclaimer::{self, DisclaimerDlg};
use crate::ui::dialogs::feed_file::{FeedFileDlg, FeedFileKind, FeedFileRequest, FeedFileResult};
use crate::ui::dialogs::feed_settings::{
    desktop_default_feed, FeedSettingsDlg, FeedSettingsResult,
};
use crate::ui::dialogs::map_provider::{self, MapProviderResult};
use crate::ui::dialogs::map_station::{MapStationDlg, MapStationResult};
use crate::ui::dialogs::text_dlgs;
use crate::ui::dialogs::watchlist::{self as watchlist_dlg, DlgResult, WatchlistDlg};
use crate::ui::forms::geometry::designer_rect;
use crate::ui::forms::trace;
use crate::ui::forms::widgets::{self, tab_control_deferred};
use crate::web_service::WebState;
use as_elevation::ElevationModel;
use as_geo::latlon::GRect;
use as_settings::Settings;
use as_stations::{Location, Qrv};
pub use cat::omnirig_rig_text;
use chrono::{DateTime, Utc};
pub(crate) use coverage::{CoverageAction, CoverageView};
use database::DatabaseAction;
pub use database::MaintAction;
use eframe::egui::{self, pos2, vec2, Rect, ScrollArea, Sense};
use elevation::ElevationAction;
pub(crate) use fields::{covered_area_inclusive, validate_area_bounds_inclusive};
pub(crate) use fields::{
    fitted_checkbox, fitted_label, fitted_wrapped_centred_label, fitted_wrapped_coloured_label,
    fitted_wrapped_label, whole_number_on_commit,
};
pub use fields::{validate, validate_area};
pub(crate) use general::AreaPreview;
use stations::{StationAction, StationsState, Who};
use std::path::PathBuf;

/// What the user did with the dialog. Short-lived, so the size gap of the variants is harmless.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq)]
pub enum OptionsOutcome {
    Ok(Settings),
    Cancel,
}

/// What the coverage view and the station map ask the app to run or stop
/// ([`OptionsDlg::take_view_requests`]).
#[derive(Debug, Clone, PartialEq)]
pub enum ViewRequest {
    /// Show the coverage of `model`: download its catalogue from `base_url`, restricted to `area`.
    Coverage {
        model: ElevationModel,
        base_url: String,
        area: GRect,
    },
    CancelCoverage,
    Grid(GridRequest),
    /// Look up the ground elevation of the station map's position (`tb_Elevation`).
    Elevation(crate::app::ElevationQuery),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OptionsTab {
    #[default]
    General,
    Database,
    Stations,
    Map,
    Globe,
    Srtm3,
    Srtm1,
    Aster3,
    Aster1,
    Path,
    Planes,
    Alarm,
    Network,
    SpecLab,
    Track,
    Cat,
    Watchlist,
    Misc,
    Info,
}

impl OptionsTab {
    /// The tab pages in Designer order: `(tab, designer control name, caption)`.
    /// `Spectrum` is the displayed name of `SpecLab`; the ASTER1 page keeps the Designer's
    /// `tba_Option_ASTER1` name.
    const ALL: [(OptionsTab, &'static str, &'static str); 19] = [
        (OptionsTab::General, "tab_Options_General", "General"),
        (OptionsTab::Database, "tab_Options_Database", "Database"),
        (OptionsTab::Stations, "tab_Options_Stations", "Stations"),
        (OptionsTab::Map, "tab_Options_Map", "Map"),
        (OptionsTab::Globe, "tab_Options_GLOBE", "GLOBE"),
        (OptionsTab::Srtm3, "tab_Options_SRTM3", "SRTM3"),
        (OptionsTab::Srtm1, "tab_Options_SRTM1", "SRTM1"),
        (OptionsTab::Aster3, "tab_Options_ASTER3", "ASTER3"),
        (OptionsTab::Aster1, "tba_Option_ASTER1", "ASTER1"),
        (OptionsTab::Path, "tab_Options_Path", "Path"),
        (OptionsTab::Planes, "tab_Options_Planes", "Planes"),
        (OptionsTab::Alarm, "tab_Options_Alarm", "Alarm"),
        (OptionsTab::Network, "tab_Options_Network", "Network"),
        (OptionsTab::SpecLab, "tab_Options_SpecLab", "Spectrum"),
        (OptionsTab::Track, "tab_Options_Track", "Track"),
        (OptionsTab::Cat, "tab_Options_CAT", "CAT"),
        (OptionsTab::Watchlist, "tab_Options_Watchlist", "Watchlist"),
        (OptionsTab::Misc, "tab_Options_Misc", "Misc."),
        (OptionsTab::Info, "tab_Options_Info", "Info"),
    ];

    /// Every tab in Designer order.
    pub fn all() -> impl Iterator<Item = OptionsTab> {
        Self::ALL.into_iter().map(|(tab, _, _)| tab)
    }

    /// The elevation model a per-model page edits; `None` for every other page.
    pub fn model(self) -> Option<ElevationModel> {
        match self {
            OptionsTab::Globe => Some(ElevationModel::Globe),
            OptionsTab::Srtm3 => Some(ElevationModel::Srtm3),
            OptionsTab::Srtm1 => Some(ElevationModel::Srtm1),
            OptionsTab::Aster3 => Some(ElevationModel::Aster3),
            OptionsTab::Aster1 => Some(ElevationModel::Aster1),
            _ => None,
        }
    }

    /// The page of model `m`; `ElevationModel::None` has no page and maps to GLOBE.
    pub fn for_model(m: ElevationModel) -> OptionsTab {
        match m {
            ElevationModel::Srtm3 => OptionsTab::Srtm3,
            ElevationModel::Srtm1 => OptionsTab::Srtm1,
            ElevationModel::Aster3 => OptionsTab::Aster3,
            ElevationModel::Aster1 => OptionsTab::Aster1,
            ElevationModel::Globe | ElevationModel::None => OptionsTab::Globe,
        }
    }
}

/// Height of the Options dialog's status strip (`ss_Options`, 22 in the Designer).
const OPTIONS_STATUS_HEIGHT: f32 = 22.0;

/// The status-strip summary and full hover text: errors and warnings, single-line
/// summary joined with `"; "` (`"Status"` while idle), hover joined with `"\n"`. A message
/// listed twice (a refused OK and a refused switch on the same page) is shown once.
fn status_text(
    tab_errors: &[String],
    errors: &[String],
    messages: [Option<&str>; 5],
    draft: &Settings,
) -> (String, String) {
    let warnings = network::port_warnings(draft);
    let mut unique: Vec<&str> = Vec::new();
    for m in tab_errors
        .iter()
        .chain(errors)
        .map(String::as_str)
        .chain(messages.into_iter().flatten())
        .chain(warnings.iter().map(String::as_str))
        .chain(elevation::warning(draft))
    {
        if !unique.contains(&m) {
            unique.push(m);
        }
    }
    let messages = unique;
    let hover = messages.join("\n");
    let visible = if messages.is_empty() {
        "Status".to_string()
    } else {
        messages.join("; ").replace('\n', " ")
    };
    (visible, hover)
}

/// The note while background workers are still stopping, on the Database tab, where it tells
/// why the destructive buttons are disabled (#155).
fn waiting_text(tab: OptionsTab, waiting: Option<usize>) -> Option<String> {
    match (tab, waiting) {
        (OptionsTab::Database, Some(1)) => Some("waiting for 1 background worker to stop".into()),
        (OptionsTab::Database, Some(n)) => {
            Some(format!("waiting for {n} background workers to stop"))
        }
        _ => None,
    }
}

/// Commit a tab switch, or refuse it. A refusal replaces the departing page's errors in the
/// status strip (never appends them); a committed switch clears them.
fn commit_switch(
    tab: &mut OptionsTab,
    tab_errors: &mut Vec<String>,
    departing: &[String],
    next: OptionsTab,
) -> bool {
    tab_errors.clear();
    if departing.is_empty() {
        *tab = next;
        true
    } else {
        tab_errors.extend_from_slice(departing);
        false
    }
}

pub struct OptionsDlg {
    /// The copy of the settings the tabs edit.
    pub draft: Settings,
    pub tab: OptionsTab,
    /// Why the last OK was refused.
    pub errors: Vec<String>,
    /// Why the last tab switch was refused: the departing page's errors, kept apart from the
    /// OK errors and cleared once the page is valid or left.
    tab_errors: Vec<String>,
    /// Test-only refusal hook: when `true`, the current page refuses departure, so the
    /// guarded tab switch is exercised. Production code never sets this.
    #[doc(hidden)]
    pub test_invalid_departure: bool,
    key: map::KeyEdit,
    /// The id of `cb_Options_Map_Provider`, set when the Map tab draws it.
    map_provider_combo: Option<egui::Id>,
    /// `MapProviderDlg` is open: an opening click on the provider list while the terms are not
    /// accepted (`cb_Options_Map_Provider_DropDown`).
    map_provider_dlg: bool,
    /// State of the Stations tab, including the QRV edits (written only on OK).
    pub stations: StationsState,
    /// The station map, while it is open.
    map_dlg: Option<(Who, MapStationDlg)>,
    /// The tiles of the General, model-page and station maps: the store first, and over HTTP
    /// like the main map while it may download
    /// ([`AppState::map_tiles`](crate::app::AppState::map_tiles)).
    map_tiles: crate::tiles::MapTiles,
    /// The tile provider of the station map, given when Options opens
    /// ([`AppState::dialog_tile_provider`](crate::app::AppState::dialog_tile_provider)).
    tile_provider: Option<crate::tiles::TileProvider>,
    /// The horizon or obstruction dialog the user asked for; the app opens it
    /// ([`Self::take_request`]).
    request: Option<StationAction>,
    /// The disclaimer of the feed the user just picked for a slot; the draft keeps the old feed
    /// until it is accepted.
    pub disclaimer_dlg: Option<(usize, DisclaimerDlg)>,
    /// The settings editor of the selected feed.
    pub feed_dlg: Option<FeedSettingsDlg>,
    feed_file_dlg: Option<FeedFileDlg>,
    feed_file_request: Option<FeedFileRequest>,
    feed_file_status: Option<String>,
    tmp_dir: Option<PathBuf>,
    /// The overlay file picker of the Map tab, while it is open (Decision 7).
    overlay_file_dlg: Option<tmp_file::TmpFileDlg>,
    /// The callsign file picker of the Database tab, while it is open (Decision 7).
    import_file_dlg: Option<tmp_file::TmpFileDlg>,
    /// The callsign file the user picked; the app imports it ([`Self::take_import_request`]).
    import_request: Option<PathBuf>,
    /// The id of the running callsign import: its button is disabled until the answer.
    import_pending: Option<u64>,
    /// `tb_Options_Path_StepWidth`, set on entering the Path tab (`OptionsDlg.cs:1951-1955`).
    path_step_width: String,
    /// "Export" of the Path tab was clicked; the app opens the picker with the committed
    /// stations' file name ([`Self::take_export_click`]).
    export_click: bool,
    /// The CSV file picker of the Path tab, while it is open (Decision 7).
    export_file_dlg: Option<tmp_file::TmpFileDlg>,
    /// The CSV file the user picked; the app exports to it ([`Self::take_export_request`]).
    export_request: Option<PathBuf>,
    /// The id of the running elevation path export: its button is disabled until the answer.
    export_pending: Option<u64>,
    /// Database files and sizes of the Database tab; the app keeps them current.
    pub sizes: Vec<(DbId, String, f64)>,
    /// False while playing or while a job runs: the maintenance buttons are disabled.
    pub maint_enabled: bool,
    /// A destructive maintenance job is running: OK/Cancel stay disabled until it ends, so the
    /// restarted workers cannot race the delete/clear (#155).
    pub maint_running: bool,
    /// Background workers still stopping: the Database tab shows a note and keeps the destructive
    /// buttons disabled until this reaches `None` (#155).
    pub maint_waiting: Option<usize>,
    /// Bind state of the web server; the app keeps it current.
    pub web_state: WebState,
    /// The maintenance button the user pressed; the app acts ([`Self::take_maint_request`]).
    maint_request: Option<MaintAction>,
    /// The directory the user clicked to open; the app opens it
    /// ([`Self::take_open_dir_request`]).
    open_dir_request: Option<PathBuf>,
    /// A page's message in the status strip ([`Self::set_status`]), cleared when the page is
    /// left.
    page_status: Option<String>,
    /// The coverage map of the current elevation model page.
    coverage: CoverageView,
    /// The model whose catalogue the dialog asked for and has no answer yet; cleared when its
    /// page is left and by the applied answer.
    coverage_pending: Option<ElevationModel>,
    /// The coverage text in the status strip (the C# `Say`), cleared when the page is left.
    coverage_status: Option<String>,
    /// The General tab's covered-area map (`gm_Options_Coverage`).
    preview: AreaPreview,
    /// Jobs the views want; the app starts and cancels them ([`Self::take_view_requests`]).
    view_requests: Vec<ViewRequest>,
    /// The serial ports of the CAT page, read on entering it (`tab_Options_CAT_Enter`).
    cat_ports: Option<Vec<String>>,
    /// The model whose copyright text is shown.
    copyright: Option<ElevationModel>,
    license_open: bool,
    /// The `WatchlistDlg` that "Manage Watchlist" opened on the draft's watchlist (Decision 14).
    watchlist_dlg: Option<WatchlistDlg>,
    /// The station list the child needs, restricted to the draft's area when
    /// `location_restrict_to_area`; the app loads it ([`Self::take_stations_request`]).
    stations_request: Option<Option<GRect>>,
    /// The child's right list after its OK; the app rebuilds the draft's watchlist from it
    /// ([`Self::take_watchlist_result`]).
    watchlist_result: Option<Vec<(String, String)>>,
}

impl OptionsDlg {
    pub fn new(settings: &Settings) -> Self {
        Self {
            key: map::KeyEdit::new(&settings.gui.thunderforest_api_key),
            map_provider_combo: None,
            map_provider_dlg: false,
            stations: StationsState::new(settings),
            map_dlg: None,
            map_tiles: crate::tiles::MapTiles::default(),
            tile_provider: None,
            request: None,
            disclaimer_dlg: None,
            feed_dlg: None,
            feed_file_dlg: None,
            feed_file_request: None,
            feed_file_status: None,
            tmp_dir: None,
            overlay_file_dlg: None,
            import_file_dlg: None,
            import_request: None,
            import_pending: None,
            path_step_width: path::step_width_text(settings),
            export_click: false,
            export_file_dlg: None,
            export_request: None,
            export_pending: None,
            sizes: Vec::new(),
            maint_enabled: false,
            maint_running: false,
            maint_waiting: None,
            web_state: WebState::Off,
            maint_request: None,
            open_dir_request: None,
            page_status: None,
            coverage: CoverageView::default(),
            coverage_pending: None,
            coverage_status: None,
            view_requests: Vec::new(),
            preview: AreaPreview::default(),
            cat_ports: None,
            copyright: None,
            license_open: false,
            watchlist_dlg: None,
            stations_request: None,
            watchlist_result: None,
            draft: settings.clone(),
            tab: OptionsTab::default(),
            errors: Vec::new(),
            tab_errors: Vec::new(),
            test_invalid_departure: false,
        }
    }

    /// Select `tab`, validating the departing page first. Returns `false` on refusal. The only
    /// switch path: a committed switch to another page runs [`Self::page_left`] on the departing
    /// page, then [`Self::page_entered`] on `tab`.
    pub fn try_select_tab(&mut self, tab: OptionsTab) -> bool {
        let prev = self.tab;
        let departing = self.departing_errors();
        let ok = commit_switch(&mut self.tab, &mut self.tab_errors, &departing, tab);
        if ok && prev != tab {
            self.page_left(prev);
            self.page_entered(tab);
        }
        ok
    }

    /// The C# `Leave` of `tab`, after a committed switch away from it.
    fn page_left(&mut self, tab: OptionsTab) {
        self.page_status = None;
        match tab {
            OptionsTab::Stations => self.stations.clear_band_error(),
            OptionsTab::Planes => self.feed_file_status = None,
            _ if tab.model().is_some() => {
                // `OptionsDlg.cs:1452-1461`: stop the catalogue, drop the tiles, `Say("")`.
                self.coverage.leave();
                self.coverage_status = None;
                if self.coverage_pending.take().is_some() {
                    self.view_requests.push(ViewRequest::CancelCoverage);
                }
            }
            _ => {}
        }
    }

    /// The C# `Enter` of `tab`, after a committed switch to it.
    fn page_entered(&mut self, tab: OptionsTab) {
        if tab == OptionsTab::General {
            // `OptionsDlg.cs:235-238` refits on every entry: the user may have panned or
            // zoomed the preview before leaving the page.
            self.preview.on_enter();
        }
        if tab == OptionsTab::Path {
            self.path_step_width = path::step_width_text(&self.draft);
        }
        if tab == OptionsTab::Cat {
            // `OptionsDlg.cs:2782-2790`: the port list is read again on every entry.
            self.cat_ports = Some(cat::port_names());
        }
        if let Some(model) = tab.model() {
            // `OptionsDlg.cs:1429-1450`: fit the map, draw the area and load the catalogue.
            // With "Download missing elevation data" off it waits for "Show coverage".
            self.coverage.enter(model);
            if self.draft.gui.elevation_download {
                self.load_coverage(model);
            }
        }
    }

    /// Validation errors on the currently selected page that must be resolved before leaving
    /// (the C# `Validating` handlers).
    fn departing_errors(&self) -> Vec<String> {
        let mut out = Vec::new();
        if self.test_invalid_departure {
            out.push("The current page has invalid values.".to_string());
        }
        match self.tab {
            OptionsTab::Stations => out.extend(self.validate_station_edits().err()),
            OptionsTab::Planes => out.extend(fields::validate_planes(&self.draft)),
            OptionsTab::Network => out.extend(network::validate(&self.draft)),
            OptionsTab::SpecLab => out.extend(speclab::validate(&self.draft)),
            OptionsTab::Track => out.extend(track::validate(&self.draft)),
            _ => {}
        }
        out
    }

    /// The station checks OK runs: both stations and every staged QRV row while the Stations
    /// page is current (`tab_Options_Stations_Validating`, `OptionsDlg.cs:868-873`, fires when
    /// the page loses focus), else only the staged QRV rows. An untouched invalid station, such
    /// as the NaN DX position the main window leaves for an unknown call, never blocks OK from
    /// another page.
    pub(crate) fn validate_station_edits(&self) -> Result<(), String> {
        self.stations
            .validate_station_edits(&self.draft, self.tab == OptionsTab::Stations)
    }

    /// The tiles of the General, model-page and station maps (cache-only by default).
    pub fn with_map_tiles(mut self, tiles: crate::tiles::MapTiles) -> Self {
        self.map_tiles = tiles;
        self
    }

    /// Tile provider of the station map (the app's dialog provider).
    pub fn with_tile_provider(mut self, provider: crate::tiles::TileProvider) -> Self {
        self.tile_provider = Some(provider);
        self
    }

    /// The names `cb_Options_Map_Provider` lists for the draft. Test hook.
    #[doc(hidden)]
    pub fn map_provider_choices(&self) -> Vec<String> {
        let g = &self.draft.gui;
        map::provider_choices(
            g.map_provider_accepted,
            &g.map_provider,
            &crate::tiles::providers(&g.thunderforest_api_key),
        )
    }

    /// Whether `MapProviderDlg` is open. Test hook.
    #[doc(hidden)]
    pub fn map_provider_dlg_open(&self) -> bool {
        self.map_provider_dlg
    }

    /// The id of `cb_Options_Map_Provider`, once the Map tab has drawn it. Test hook.
    #[doc(hidden)]
    pub fn map_provider_combo_id(&self) -> egui::Id {
        self.map_provider_combo
            .expect("the Map tab has drawn cb_Options_Map_Provider")
    }

    /// The tile provider given by [`Self::with_tile_provider`]. Test hook.
    #[doc(hidden)]
    pub fn tile_provider(&self) -> Option<&crate::tiles::TileProvider> {
        self.tile_provider.as_ref()
    }

    /// The coverage preview's camera centre as `(lon, lat)` and its zoom.
    /// Test hook for the General re-entry regression.
    #[doc(hidden)]
    pub fn preview_camera(&self) -> (Option<(f64, f64)>, f64) {
        self.preview.camera()
    }

    /// Move the coverage preview's camera away from the fitted view.
    /// Test hook for the General re-entry regression.
    #[doc(hidden)]
    pub fn move_preview_camera(&mut self, lon: f64, lat: f64, zoom: f64) {
        self.preview.move_camera(lon, lat, zoom);
    }

    /// Load the QRV data of My and DX if their call or position changed since the last call.
    /// `load(call, loc)` reads the stored entries. Returns whether either key changed.
    pub fn refresh_qrvs(&mut self, load: &mut dyn FnMut(&str, &str) -> Vec<Qrv>) -> bool {
        self.stations.refresh_qrvs(&self.draft, load)
    }

    /// Station positions changed in this draft, for writing on outer OK.
    pub fn pending_locations(&self, now: DateTime<Utc>) -> Vec<Location> {
        self.stations.pending_locations(&self.draft, now)
    }

    /// Retain the draft and show a local write error in the status strip.
    pub fn retain_write_error(&mut self, error: String) {
        self.errors = vec![error];
        self.tab_errors.clear();
    }

    /// The horizon or obstruction dialog requested since the last call. The app opens it on a
    /// copy of [`Self::draft`].
    pub fn take_request(&mut self) -> Option<StationAction> {
        self.request.take()
    }

    /// The Database tab button pressed since the last call.
    pub fn take_maint_request(&mut self) -> Option<MaintAction> {
        self.maint_request.take()
    }

    /// The directory the user asked to open since the last call (a file name of the Database
    /// tab).
    pub(crate) fn take_open_dir_request(&mut self) -> Option<PathBuf> {
        self.open_dir_request.take()
    }

    /// Show `text` in the status strip until the page is left (the C# `Say`); an empty `text`
    /// clears it (`Say("")`).
    pub(crate) fn set_status(&mut self, text: String) {
        self.page_status = (!text.is_empty()).then_some(text);
    }

    /// The answer of an open-directory request: an error replaces the page message, a success
    /// clears a previous one.
    pub(crate) fn open_dir_finished(&mut self, result: Result<(), String>) {
        self.set_status(result.err().unwrap_or_default());
    }

    /// The station list "Manage Watchlist" asked for since the last call: `Some(area)`, where
    /// `area` is `None` for all stations.
    pub(crate) fn take_stations_request(&mut self) -> Option<Option<GRect>> {
        self.stations_request.take()
    }

    /// The station list arrived: it fills the open Manage child, if any.
    pub(crate) fn set_watchlist_stations(&mut self, list: Vec<(String, String)>) {
        if let Some(dlg) = &mut self.watchlist_dlg {
            dlg.set_all(list);
        }
    }

    /// Whether the Manage child is open (it waits for the station list).
    pub fn watchlist_dlg_open(&self) -> bool {
        self.watchlist_dlg.is_some()
    }

    /// The `(call, locator)` entries the Manage child confirmed with OK since the last call.
    pub(crate) fn take_watchlist_result(&mut self) -> Option<Vec<(String, String)>> {
        self.watchlist_result.take()
    }

    /// "Manage Watchlist" (`btn_Options_Watchlist_Manage_Click`): the child on the draft's
    /// watchlist, and the station list once per open (like `AppState::open_watchlist_dlg`).
    fn open_watchlist_dlg(&mut self) {
        let d = &self.draft;
        let a = &d.area;
        self.stations_request = Some(
            d.location_restrict_to_area
                .then(|| GRect::new(a.min_lat, a.min_lon, a.max_lat, a.max_lon)),
        );
        self.watchlist_dlg = Some(WatchlistDlg::new(
            d.watchlist
                .0
                .iter()
                .map(|i| (i.call.clone(), i.loc.clone()))
                .collect(),
        ));
    }

    /// The Manage child, as a modal above the Options modal. OK hands its right list to the
    /// app; Cancel drops it.
    fn show_watchlist_dlg(&mut self, ctx: &egui::Context) {
        let Some(mut dlg) = self.watchlist_dlg.take() else {
            return;
        };
        match watchlist_dlg::show(ctx, &mut dlg) {
            DlgResult::Open => self.watchlist_dlg = Some(dlg),
            DlgResult::Ok => self.watchlist_result = Some(dlg.selected().to_vec()),
            DlgResult::Cancel => {}
        }
    }

    /// A click on the Misc. page: the directories go to the app ([`Self::take_open_dir_request`]),
    /// the `Tmp` folder is created first; Donate opens `Donate_URL` in the browser.
    fn handle_misc_action(&mut self, ctx: &egui::Context, action: misc::MiscAction) {
        match action {
            misc::MiscAction::OpenProgramDir => match std::env::current_exe() {
                Ok(exe) => match exe.parent() {
                    Some(dir) => self.open_dir_request = Some(dir.to_path_buf()),
                    None => self.set_status("Directory not found.".into()),
                },
                Err(_) => self.set_status("Directory not found.".into()),
            },
            misc::MiscAction::OpenTmpDir => {
                let Some(tmp) = self.tmp_dir.clone() else {
                    return;
                };
                match std::fs::create_dir_all(&tmp) {
                    Ok(()) => self.open_dir_request = Some(tmp),
                    Err(e) => self.set_status(format!("Cannot create the directory: {}", e.kind())),
                }
            }
            misc::MiscAction::Donate => {
                // Only a web address reaches the system: the C# `Process.Start` would also
                // run a program or open a local file named by a hand-edited setting.
                let url = self.draft.gui.donate_url.clone();
                let lower = url.to_ascii_lowercase();
                if lower.starts_with("http://") || lower.starts_with("https://") {
                    self.set_status(String::new());
                    ctx.open_url(egui::OpenUrl::new_tab(url));
                } else {
                    self.set_status("Donate: the stored link is not a web address.".into());
                }
            }
        }
    }

    /// The callsign file picked since the last call; the app imports it and reports the id
    /// with [`Self::set_import_pending`].
    pub(crate) fn take_import_request(&mut self) -> Option<PathBuf> {
        self.import_request.take()
    }

    /// The callsign import `id` runs: "Select File" stays disabled until its answer.
    pub(crate) fn set_import_pending(&mut self, id: u64) {
        self.import_pending = Some(id);
    }

    /// The id of the running callsign import, if any.
    pub(crate) fn import_pending(&self) -> Option<u64> {
        self.import_pending
    }

    /// The answer of the running callsign import: its text in the status strip (the C#
    /// `MessageBox`, `OptionsDlg.cs:3294`).
    pub(crate) fn set_import_result(&mut self, result: &Result<(usize, usize), String>) {
        self.import_pending = None;
        self.page_status = Some(crate::services::callsign_import_status(result));
    }

    /// True once after "Export" of the Path tab was clicked: the app opens the file picker with
    /// [`Self::open_export_dlg`].
    pub(crate) fn take_export_click(&mut self) -> bool {
        std::mem::take(&mut self.export_click)
    }

    /// Open the CSV file picker of the Path tab at `name` (`Dlg.FileName`, from the committed
    /// stations) in the Tmp folder.
    pub(crate) fn open_export_dlg(&mut self, name: &str) {
        self.export_file_dlg = Some(tmp_file::TmpFileDlg::new(
            &path::EXPORT_FILE,
            self.tmp_dir.clone(),
            Some(std::path::Path::new(name)),
        ));
    }

    /// The CSV file picked since the last call; the app exports to it and reports the id with
    /// [`Self::set_export_pending`].
    pub(crate) fn take_export_request(&mut self) -> Option<PathBuf> {
        self.export_request.take()
    }

    /// The elevation path export `id` runs: "Export" stays disabled until its answer.
    pub(crate) fn set_export_pending(&mut self, id: u64) {
        self.export_pending = Some(id);
    }

    /// The id of the running elevation path export, if any.
    pub(crate) fn export_pending(&self) -> Option<u64> {
        self.export_pending
    }

    /// The answer of the running export: its text in the status strip (the C# `MessageBox` of
    /// a failure, `OptionsDlg.cs:2156-2160`).
    pub(crate) fn set_export_result(&mut self, text: String) {
        self.export_pending = None;
        self.page_status = Some(text);
    }

    /// The coverage and grid jobs requested since the last call.
    pub fn take_view_requests(&mut self) -> Vec<ViewRequest> {
        std::mem::take(&mut self.view_requests)
    }

    /// The station map, while it is open.
    pub fn map_dialog(&mut self) -> Option<&mut MapStationDlg> {
        self.map_dlg.as_mut().map(|(_, d)| d)
    }

    /// Whether an answer for `model` belongs to the request of the page now shown.
    fn coverage_applies(&self, model: ElevationModel) -> bool {
        self.coverage_pending == Some(model) && self.tab.model() == Some(model)
    }

    /// The coverage job's answer for `model`; dropped unless the page of `model` is shown and
    /// asked for it.
    pub fn set_coverage(&mut self, model: ElevationModel, found: &[String], missing: &[String]) {
        if !self.coverage_applies(model) {
            return;
        }
        self.coverage_pending = None;
        self.coverage.ensure(model);
        let summary = self.coverage.set_result(found, missing);
        self.coverage_status = Some(format!("{}: {summary}", model.dir_name()));
    }

    /// The coverage job of `model` failed; dropped like [`Self::set_coverage`].
    pub fn coverage_failed(&mut self, model: ElevationModel, text: &str) {
        if !self.coverage_applies(model) {
            return;
        }
        self.coverage_pending = None;
        self.coverage_status = Some(format!("error: {text}"));
    }

    /// Number of catalogue tiles the coverage map draws. Test hook.
    #[doc(hidden)]
    pub fn coverage_tile_count(&self) -> usize {
        self.coverage.tile_count()
    }

    /// Whether the coverage map has a basemap layer (only with a local tile store). Test hook.
    #[doc(hidden)]
    pub fn coverage_has_tile_layer(&self) -> bool {
        self.coverage.has_tile_layer()
    }

    /// The coverage map's camera centre as `(lon, lat)` and its zoom. Test hook.
    #[doc(hidden)]
    pub fn coverage_camera(&self) -> (Option<(f64, f64)>, f64) {
        self.coverage.camera()
    }

    /// The model whose copyright text is shown. Test hook.
    #[doc(hidden)]
    pub fn copyright_model(&self) -> Option<ElevationModel> {
        self.copyright
    }

    /// A point elevation answer: the open station map takes it if it answers its latest
    /// lookup.
    pub(crate) fn accept_elevation(&mut self, a: &crate::app::ElevationAnswer) {
        if let Some(d) = self.map_dialog() {
            if let Some(m) = d.elevation.accept(a) {
                d.set_elevation(m);
            }
        }
    }

    /// Open the station map of `who` as its Map button does. Test hook.
    #[doc(hidden)]
    pub fn open_station_map(&mut self, who: Who) {
        self.open_map(who);
    }

    /// The elevation grid job's answer.
    pub fn set_grid(&mut self, cells: Vec<(GRect, i16)>) {
        if let Some(d) = self.map_dialog() {
            d.set_grid(cells);
        }
    }

    pub fn grid_failed(&mut self, text: &str) {
        if let Some(d) = self.map_dialog() {
            d.grid_failed(text);
        }
    }

    pub(crate) fn with_tmp_dir(mut self, dir: Option<PathBuf>) -> Self {
        self.tmp_dir = dir;
        self
    }

    pub(crate) fn take_feed_file_request(&mut self) -> Option<FeedFileRequest> {
        self.feed_file_request.take()
    }

    pub(crate) fn set_feed_file_status(&mut self, message: String) {
        self.feed_file_status = Some(message);
    }

    /// The status-strip summary and full hover text (errors and warnings).
    ///
    /// The summary is one line, joined with `"; "`, and `"Status"` while idle; the hover
    /// text lists every error and warning joined with `"\n"` (no trailing newline, and
    /// warnings are not dropped when errors exist).
    #[doc(hidden)]
    pub fn status_texts(&self) -> (String, String) {
        let waiting = waiting_text(self.tab, self.maint_waiting);
        status_text(
            &self.tab_errors,
            &self.errors,
            [
                self.stations.message(),
                self.feed_file_status.as_deref(),
                self.coverage_status.as_deref(),
                self.page_status.as_deref(),
                waiting.as_deref(),
            ],
            &self.draft,
        )
    }

    /// Draw the dialog; `Some` once the user pressed OK (and the draft is valid) or Cancel.
    pub fn show(&mut self, ctx: &egui::Context) -> Option<OptionsOutcome> {
        self.show_with_glass(ctx, None)
    }

    /// Draw the dialog, exposing inline Liquid Glass controls in General when Liquid Glass is active.
    pub fn show_with_glass(
        &mut self,
        ctx: &egui::Context,
        mut glass: Option<&mut as_glass::backdrop::Background>,
    ) -> Option<OptionsOutcome> {
        let mut outcome = None;
        let mut open_map = None;
        let mut request = None;
        let mut database_action = None;
        let mut elevation_action = None;
        let mut path_export = false;
        let mut license = false;
        let mut manage = false;
        let mut misc_action = None;
        let mut donate_port = false;
        let mut feed_action = planes::FeedAction::None;
        let mut map_action = map::MapAction::None;
        // `Area` only reads `default_size` on its first sizing pass, then persists the
        // previous frame's rect (and `Area::constrain` only moves that rect, it never
        // shrinks it). So bound the dialog by the live viewport every frame: it clips
        // and scrolls when the window shrinks below the 784×561 Designer client, and
        // grows back to that client when the window enlarges.
        let mut clicked_tab = None;
        let popup_was_open = egui::Popup::is_any_open(ctx);
        let modal_resp = as_glass::popup::show_modal(
            ctx,
            egui::Modal::new(egui::Id::unique("options_dlg")),
            |ui| {
                // The frame's margin and its stroke on both sides; never a negative size.
                let viewport = ctx.content_rect().size();
                let margin = ui.spacing().menu_margin;
                let stroke = 2.0 * ui.visuals().window_stroke.width;
                ui.set_max_size(vec2(
                    (viewport.x - f32::from(margin.left) - f32::from(margin.right) - stroke)
                        .max(0.0),
                    (viewport.y - f32::from(margin.top) - f32::from(margin.bottom) - stroke)
                        .max(0.0),
                ));

                // The dialog title stays fixed while the client below it scrolls.
                ui.heading("Air Scout Options");

                // An outer scroll area constrains the dialog to the available space, so on a
                // viewport smaller than the 784×561 Designer client the footer and status
                // strip stay reachable instead of clipping. Inside it, a resizable client at
                // the Designer size can grow with its handle (the trace stays in Designer
                // points regardless).
                ScrollArea::both().id_salt("options_scroll").show(ui, |ui| {
                    egui::Resize::default()
                        .id_salt("options_resize")
                        .default_size(vec2(784.0, 561.0))
                        .min_size(vec2(784.0, 561.0))
                        .show(ui, |ui| {
                            let client_size = vec2(784.0, 561.0);
                            let (client, _) = ui.allocate_exact_size(client_size, Sense::hover());
                            trace::record_window(ui, client);

                            // `ss_Options`: the status strip, docked Bottom at 22 pt.
                            let status_rect = Rect::from_min_max(
                                pos2(client.min.x, client.max.y - OPTIONS_STATUS_HEIGHT),
                                client.max,
                            );
                            // `tc_Options`, OK and Cancel at their Designer rects.
                            let tc_rect = designer_rect(client, [12, 12], [679, 524]);
                            let ok_rect = designer_rect(client, [697, 471], [75, 23]);
                            let cancel_rect = designer_rect(client, [697, 501], [75, 23]);

                            // A refused switch's errors stay while the page is still invalid;
                            // fixing the input clears them on the next frame. Idle frames with
                            // no refused switch validate nothing.
                            if !self.tab_errors.is_empty() && self.departing_errors().is_empty() {
                                self.tab_errors.clear();
                            }
                            let OptionsDlg {
                                draft,
                                tab,
                                errors,
                                tab_errors,
                                key,
                                map_provider_combo,
                                stations,
                                sizes,
                                maint_enabled,
                                maint_waiting,
                                maint_running,
                                web_state,
                                preview,
                                map_tiles,
                                feed_file_status,
                                coverage,
                                coverage_status,
                                page_status,
                                import_pending,
                                path_step_width,
                                export_pending,
                                cat_ports,
                                tmp_dir,
                                ..
                            } = self;

                            // Tab control: Designer order, with the tab body scrolling
                            // independently of the header and footer. A click is only reported
                            // here; `try_select_tab` runs after the draw, so a refused switch
                            // keeps the departing tab and the destination draws next frame.
                            let pages: Vec<(&str, &str)> = OptionsTab::ALL
                                .iter()
                                .map(|&(_, name, caption)| (name, caption))
                                .collect();
                            let selected = OptionsTab::ALL
                                .iter()
                                .position(|&(t, _, _)| t == *tab)
                                .expect("current tab is in ALL");
                            clicked_tab = tab_control_deferred(
                                ui,
                                "tc_Options",
                                tc_rect,
                                &pages,
                                selected,
                                |ui, idx| {
                                    ScrollArea::both().auto_shrink(false).show(ui, |ui| {
                                        let d = &mut *draft;
                                        let page = OptionsTab::ALL[idx].0;
                                        match page {
                                            OptionsTab::General => general::show(
                                                ui,
                                                d,
                                                preview,
                                                map_tiles,
                                                glass.take(),
                                            ),
                                            OptionsTab::Database => {
                                                database_action = database::show(
                                                    ui,
                                                    d,
                                                    sizes,
                                                    *maint_enabled,
                                                    import_pending.is_some(),
                                                )
                                            }
                                            OptionsTab::Stations => {
                                                match stations::show(ui, d, &mut *stations) {
                                                    Some(StationAction::Map(who)) => {
                                                        open_map = Some(who)
                                                    }
                                                    other => request = other,
                                                }
                                            }
                                            OptionsTab::Map => {
                                                map_action =
                                                    map::show(ui, d, &mut *key, map_provider_combo)
                                            }
                                            OptionsTab::Globe
                                            | OptionsTab::Srtm3
                                            | OptionsTab::Srtm1
                                            | OptionsTab::Aster3
                                            | OptionsTab::Aster1 => {
                                                let model = page.model().expect("a model page");
                                                elevation_action = elevation::show(
                                                    ui,
                                                    d,
                                                    model,
                                                    &mut *coverage,
                                                    map_tiles,
                                                )
                                            }
                                            OptionsTab::Path => {
                                                path_export = path::show(
                                                    ui,
                                                    d,
                                                    path_step_width,
                                                    export_pending.is_some(),
                                                )
                                            }
                                            OptionsTab::Planes => feed_action = planes::show(ui, d),
                                            OptionsTab::Alarm => alarm::show(ui, d),
                                            OptionsTab::Network => {
                                                network::show(ui, d, &*web_state)
                                            }
                                            OptionsTab::Track => track::show(ui, d),
                                            OptionsTab::Cat => {
                                                // Opened on this page: read the ports once.
                                                let ports =
                                                    cat_ports.get_or_insert_with(cat::port_names);
                                                cat::show(ui, d, ports)
                                            }
                                            OptionsTab::SpecLab => speclab::show(ui, d),
                                            OptionsTab::Watchlist => {
                                                manage = watchlist::show(ui, d)
                                            }
                                            OptionsTab::Misc => {
                                                misc_action = misc::show(ui, d, tmp_dir.is_some())
                                            }
                                            OptionsTab::Info => match info::show(ui) {
                                                Some(info::InfoAction::License) => license = true,
                                                // The same path as `pb_Donate` (D-064).
                                                Some(info::InfoAction::Donate) => {
                                                    misc_action = Some(misc::MiscAction::Donate)
                                                }
                                                Some(info::InfoAction::DonatePort) => {
                                                    donate_port = true
                                                }
                                                None => {}
                                            },
                                        }
                                    });
                                },
                            );

                            // Status strip: one line, truncated to the strip. A refused switch's
                            // errors appear on the next frame (the click requests a repaint).
                            let waiting = waiting_text(*tab, *maint_waiting);
                            let (status_summary, hover) = status_text(
                                tab_errors.as_slice(),
                                errors.as_slice(),
                                [
                                    stations.message(),
                                    feed_file_status.as_deref(),
                                    coverage_status.as_deref(),
                                    page_status.as_deref(),
                                    waiting.as_deref(),
                                ],
                                draft,
                            );
                            trace::scope(ui, "ss_Options", status_rect, |ui| {
                                let label_rect = Rect::from_min_size(
                                    status_rect.min,
                                    vec2(status_rect.width(), 17.0),
                                );
                                let response = widgets::label_truncated(
                                    ui,
                                    "tsl_Options_Status",
                                    &status_summary,
                                    label_rect,
                                );
                                if !hover.is_empty() {
                                    response.on_hover_text(hover);
                                }
                            });

                            // OK / Cancel, disabled while a destructive maintenance job runs (#155).
                            let mut footer = egui::UiBuilder::new().max_rect(client);
                            if *maint_running {
                                footer = footer.disabled();
                            }
                            ui.scope_builder(footer, |ui| {
                                if widgets::button(ui, "btn_Options_OK", "OK", ok_rect).clicked() {
                                    // OK reports its own errors; a refused switch's copy of
                                    // the same page errors would only repeat them.
                                    tab_errors.clear();
                                    *errors = validate(draft);
                                    errors.extend(
                                        stations
                                            .validate_station_edits(
                                                draft,
                                                *tab == OptionsTab::Stations,
                                            )
                                            .err(),
                                    );
                                    if errors.is_empty() {
                                        outcome = Some(OptionsOutcome::Ok((*draft).clone()));
                                    }
                                }
                                if widgets::button(ui, "btn_Options_Cancel", "Cancel", cancel_rect)
                                    .clicked()
                                {
                                    outcome = Some(OptionsOutcome::Cancel);
                                }
                            });
                        });
                });
            },
        );
        if let Some(i) = clicked_tab {
            self.try_select_tab(OptionsTab::ALL[i].0);
            ctx.request_repaint();
        }
        if request.is_some() {
            self.request = request;
        }
        match database_action {
            Some(DatabaseAction::Maint(a)) => self.maint_request = Some(a),
            Some(DatabaseAction::OpenDir(dir)) => self.open_dir_request = Some(dir),
            Some(DatabaseAction::SelectImportFile) => {
                self.import_file_dlg = Some(tmp_file::TmpFileDlg::new(
                    &database::IMPORT_FILE,
                    self.tmp_dir.clone(),
                    None,
                ));
            }
            None => {}
        }
        match elevation_action {
            Some(ElevationAction::Copyright(m)) => self.copyright = Some(m),
            Some(ElevationAction::Coverage(m)) => self.load_coverage(m),
            None => {}
        }
        self.export_click |= path_export;
        self.license_open |= license;
        if manage {
            self.open_watchlist_dlg();
        }
        if let Some(action) = misc_action {
            self.handle_misc_action(ctx, action);
        }
        if donate_port {
            self.set_status(String::new());
            ctx.open_url(egui::OpenUrl::new_tab(info::PORT_DONATE_URL));
        }
        self.show_texts(ctx);
        if let Some(who) = open_map {
            self.open_map(who);
        }
        self.handle_feed_action(feed_action);
        match map_action {
            map::MapAction::SelectOverlay => {
                self.overlay_file_dlg = Some(tmp_file::TmpFileDlg::new(
                    &map::OVERLAY_FILE,
                    self.tmp_dir.clone(),
                    self.draft.gui.overlay_filename.as_deref(),
                ));
            }
            map::MapAction::ProviderTerms => self.map_provider_dlg = true,
            map::MapAction::None => {}
        }
        self.show_map(ctx);
        self.show_map_provider_dlg(ctx);
        self.show_feed_dialogs(ctx);
        self.show_file_dlgs(ctx);
        // Last: the child modal sits above every other window of the dialog.
        self.show_watchlist_dlg(ctx);
        let is_top_modal =
            ctx.memory(|m| m.top_modal_layer()) == Some(modal_resp.response.layer_id);
        if outcome.is_none()
            && !self.maint_running
            && !popup_was_open
            && !egui::Popup::is_any_open(ctx)
            && is_top_modal
            && ctx.input(|i| i.key_pressed(egui::Key::Escape))
        {
            outcome = Some(OptionsOutcome::Cancel);
        }
        outcome
    }

    /// Start the catalogue download: on page entry while "Download missing elevation data"
    /// is on, and from "Show coverage". A start while the catalogue of the model still loads
    /// starts nothing (the C# `if (!IsBusy)`).
    fn load_coverage(&mut self, model: ElevationModel) {
        if self.coverage_pending == Some(model) {
            return;
        }
        let a = &self.draft.area;
        let area = GRect::new(a.min_lat, a.min_lon, a.max_lat, a.max_lon);
        self.coverage.ensure(model);
        self.coverage.clear();
        self.coverage_pending = Some(model);
        // The C# worker's first `ReportProgress` (`OptionsDlg.cs:1358`).
        self.coverage_status = Some(format!(
            "{}: Creating elevation tile catalogue...",
            model.dir_name()
        ));
        self.view_requests.push(ViewRequest::Coverage {
            model,
            base_url: self.draft.gui.elevation_base_url.clone(),
            area,
        });
    }

    /// `MapProviderDlg`. Accept sets the draft's flag, written on OK like every Options edit;
    /// Decline changes nothing. Either answer drops the provider list down, as the C# list
    /// drops down after `cb_Options_Map_Provider_DropDown` (`OptionsDlg.cs:1244-1277`).
    fn show_map_provider_dlg(&mut self, ctx: &egui::Context) {
        if !self.map_provider_dlg {
            return;
        }
        let result = map_provider::show(ctx);
        if result == MapProviderResult::Open {
            return;
        }
        self.map_provider_dlg = false;
        if result == MapProviderResult::Accept {
            self.draft.gui.map_provider_accepted = true;
        }
        if let Some(id) = self.map_provider_combo {
            // The popup id egui's `ComboBox` uses (`containers/combo_box.rs:326-334`).
            egui::Popup::open_id(ctx, id.with("popup"));
        }
        ctx.request_repaint();
    }

    /// The copyright of an elevation model and the license, as windows over the dialog.
    fn show_texts(&mut self, ctx: &egui::Context) {
        if let Some(m) = self.copyright {
            if text_dlgs::elevation_copyright(ctx, m) {
                self.copyright = None;
            }
        }
        if self.license_open && text_dlgs::license(ctx) {
            self.license_open = false;
        }
    }

    fn handle_feed_action(&mut self, action: planes::FeedAction) {
        match action {
            planes::FeedAction::None => {}
            planes::FeedAction::Select(slot, name) => {
                self.feed_file_status = None;
                self.disclaimer_dlg =
                    disclaimer::select_feed(&mut self.draft, slot, &name).map(|d| (slot, d));
            }
            planes::FeedAction::Settings(slot) => {
                self.feed_file_status = None;
                let feed = self.draft.feed_slot(slot).to_string();
                let stored = self
                    .draft
                    .feed_settings
                    .get(&feed)
                    .and_then(|v| v.as_table());
                self.feed_dlg = FeedSettingsDlg::new(&feed, stored);
            }
            planes::FeedAction::Default(slot) => {
                self.feed_file_status = None;
                let name = self.draft.feed_slot(slot).to_owned();
                if let Some(feed) = desktop_default_feed(&name) {
                    self.draft
                        .feed_settings
                        .insert(name, feed.settings().into());
                }
            }
            planes::FeedAction::Import(slot) => self.open_feed_file(FeedFileKind::Import, slot),
            planes::FeedAction::Export(slot) => self.open_feed_file(FeedFileKind::Export, slot),
        }
    }

    fn open_feed_file(&mut self, kind: FeedFileKind, slot: usize) {
        self.feed_file_dlg = Some(FeedFileDlg::new(
            kind,
            slot,
            self.draft.feed_slot(slot),
            self.tmp_dir.clone(),
        ));
    }

    /// Disclaimer (Accept remembers the feed and selects it, Decline keeps the old one) and
    /// feed settings (OK stores the table that a fresh feed accepted).
    fn show_feed_dialogs(&mut self, ctx: &egui::Context) {
        if let Some((slot, dlg)) = self.disclaimer_dlg.take() {
            let result = dlg.show(ctx);
            self.disclaimer_dlg =
                disclaimer::resolve(&mut self.draft, slot, dlg, result).map(|d| (slot, d));
        }
        if let Some(mut dlg) = self.feed_dlg.take() {
            match dlg.show(ctx) {
                FeedSettingsResult::Open => self.feed_dlg = Some(dlg),
                FeedSettingsResult::Ok(t) => {
                    self.draft.feed_settings.insert(dlg.feed, t.into());
                }
                FeedSettingsResult::Unchanged | FeedSettingsResult::Cancel => {}
            }
        }
        if let Some(mut dlg) = self.feed_file_dlg.take() {
            match dlg.show(ctx) {
                FeedFileResult::Open => self.feed_file_dlg = Some(dlg),
                FeedFileResult::Cancel => {}
                FeedFileResult::Submit(request) => self.feed_file_request = Some(request),
            }
        }
    }

    /// The file pickers. The overlay's Use stores the file in the draft; the callsign file's
    /// Use asks the app to import it at once, the CSV file's Save to export to it (Decision 7).
    fn show_file_dlgs(&mut self, ctx: &egui::Context) {
        if let Some(mut dlg) = self.overlay_file_dlg.take() {
            match dlg.show(ctx) {
                tmp_file::TmpFileResult::Open => self.overlay_file_dlg = Some(dlg),
                tmp_file::TmpFileResult::Cancel => {}
                tmp_file::TmpFileResult::Use(path) => self.draft.gui.overlay_filename = Some(path),
            }
        }
        if let Some(mut dlg) = self.import_file_dlg.take() {
            match dlg.show(ctx) {
                tmp_file::TmpFileResult::Open => self.import_file_dlg = Some(dlg),
                tmp_file::TmpFileResult::Cancel => {}
                tmp_file::TmpFileResult::Use(path) => self.import_request = Some(path),
            }
        }
        if let Some(mut dlg) = self.export_file_dlg.take() {
            match dlg.show(ctx) {
                tmp_file::TmpFileResult::Open => self.export_file_dlg = Some(dlg),
                tmp_file::TmpFileResult::Cancel => {}
                tmp_file::TmpFileResult::Use(path) => self.export_request = Some(path),
            }
        }
    }

    /// The station map: OK moves the station (the locator field follows on the next frame) and
    /// writes a toggled overlay box; Cancel, Escape and the × write nothing. Its elevation
    /// lookups go to the app as [`ViewRequest::Elevation`].
    fn show_map(&mut self, ctx: &egui::Context) {
        let Some((who, dlg)) = &mut self.map_dlg else {
            return;
        };
        let who = *who;
        let result = dlg.show(ctx);
        // The station's elevation first, then the grid: the C# reads the elevation in the
        // constructor and starts the grid from the zoom change (`MapStationDlg.cs:31-66`).
        if let Some(q) = dlg.elevation.take() {
            self.view_requests.push(ViewRequest::Elevation(q));
        }
        if let Some(r) = dlg.take_grid_request() {
            self.view_requests.push(ViewRequest::Grid(r));
        }
        match result {
            MapStationResult::Open => {}
            MapStationResult::Cancel => self.close_map(),
            MapStationResult::Ok(e) => {
                if let Some(p) = e.position {
                    self.stations.set_position(&mut self.draft, who, p);
                }
                if let Some(o) = e.overlay {
                    self.draft.gui.stations_map_overlay_elevation = o;
                }
                self.close_map();
            }
        }
    }

    /// `btn_Options_MyMap_Click` / `btn_Options_DXMap_Click`: the station map of `who` on the
    /// draft.
    fn open_map(&mut self, who: Who) {
        let d = &self.draft;
        let (call, lat, lon) = match who {
            Who::My => (&d.my_call, d.my_lat, d.my_lon),
            Who::Dx => (&d.dx_call, d.dx_lat, d.dx_lon),
        };
        let mut dlg = MapStationDlg::new(call, lat, lon, d).with_map_tiles(self.map_tiles.clone());
        if let Some(p) = &self.tile_provider {
            dlg = dlg.with_tile_provider(p.clone());
        }
        self.map_dlg = Some((who, dlg));
    }

    /// Closing the station map stops its grid job.
    fn close_map(&mut self) {
        self.map_dlg = None;
        self.view_requests
            .push(ViewRequest::Grid(GridRequest::Cancel));
    }
}

#[cfg(test)]
mod tests {
    use super::{OptionsDlg, OptionsTab};
    use crate::maintenance::DbId;
    use as_elevation::ElevationModel;
    use as_settings::Settings;
    use eframe::egui;
    use egui_kittest::kittest::Queryable;
    use egui_kittest::Harness;
    use std::cell::RefCell;
    use std::path::PathBuf;
    use std::rc::Rc;

    /// The dialog on the Database page with a size for every row under `/data/TE1ST`, and the
    /// directory requests it makes.
    fn database_harness() -> (Harness<'static, OptionsDlg>, Rc<RefCell<Vec<PathBuf>>>) {
        let mut dlg = OptionsDlg::new(&Settings::default());
        dlg.sizes = DbId::options_rows()
            .into_iter()
            .chain(DbId::rust_only_rows())
            .map(|db| (db, format!("/data/TE1ST/{}", db.file_name()), 1.0))
            .collect();
        dlg.tab = OptionsTab::Database;
        let requests = Rc::new(RefCell::new(Vec::new()));
        let slot = requests.clone();
        let mut h = Harness::builder()
            .with_size(egui::vec2(1366.0, 768.0))
            .build_ui_state(
                move |ui, dlg: &mut OptionsDlg| {
                    let _ = dlg.show(ui.ctx());
                    slot.borrow_mut().extend(dlg.take_open_dir_request());
                },
                dlg,
            );
        h.run();
        (h, requests)
    }

    #[test]
    fn file_name_click_requests_directory() {
        let (mut h, requests) = database_harness();
        h.get_by_label(".../TE1ST/stations.db3").click();
        h.run();
        assert_eq!(*requests.borrow(), vec![PathBuf::from("/data/TE1ST")]);
    }

    #[test]
    fn aster_file_names_are_plain_labels() {
        // The C# has no click handler for the two ASTER elevation file names.
        let (mut h, requests) = database_harness();
        for m in [ElevationModel::Aster3, ElevationModel::Aster1] {
            let text = format!(".../TE1ST/{}", DbId::Elevation(m).file_name());
            h.get_by_label(&text).click();
            h.run();
        }
        assert!(requests.borrow().is_empty(), "{:?}", requests.borrow());
    }

    #[test]
    fn status_is_shown_and_cleared_on_leaving_the_page() {
        let mut dlg = OptionsDlg::new(&Settings::default());
        dlg.tab = OptionsTab::Database;
        dlg.set_status("Directory not found.".into());
        assert!(dlg
            .status_texts()
            .1
            .lines()
            .any(|l| l == "Directory not found."));
        assert!(dlg.try_select_tab(OptionsTab::Stations));
        assert!(!dlg.status_texts().1.contains("Directory not found."));
    }

    #[test]
    fn empty_status_clears_the_message() {
        let mut dlg = OptionsDlg::new(&Settings::default());
        dlg.set_status("Directory not found.".into());
        dlg.set_status(String::new());
        assert_eq!(dlg.page_status, None);
        assert_eq!(dlg.status_texts().0, "Status");
    }

    #[test]
    fn successful_open_clears_a_previous_error() {
        let mut dlg = OptionsDlg::new(&Settings::default());
        dlg.open_dir_finished(Err("Directory not found.".into()));
        assert!(dlg.status_texts().1.contains("Directory not found."));
        dlg.open_dir_finished(Ok(()));
        assert_eq!(dlg.page_status, None);
    }

    /// The dialog on `tab` with the data directory's `Tmp` folder `tmp`, and the directory
    /// requests it makes.
    fn misc_harness(
        tmp: Option<PathBuf>,
    ) -> (Harness<'static, OptionsDlg>, Rc<RefCell<Vec<PathBuf>>>) {
        let mut dlg = OptionsDlg::new(&Settings::default()).with_tmp_dir(tmp);
        dlg.tab = OptionsTab::Misc;
        let requests = Rc::new(RefCell::new(Vec::new()));
        let slot = requests.clone();
        let mut h = Harness::builder()
            .with_size(egui::vec2(1366.0, 768.0))
            .build_ui_state(
                move |ui, dlg: &mut OptionsDlg| {
                    let _ = dlg.show(ui.ctx());
                    slot.borrow_mut().extend(dlg.take_open_dir_request());
                },
                dlg,
            );
        h.run();
        (h, requests)
    }

    #[test]
    fn open_tmp_requests_directory() {
        // `btn_Options_Open_TmpDirectory`: `<data_dir>/Tmp`, created on demand.
        let root = tempfile::tempdir().unwrap();
        let tmp = root.path().join("Tmp");
        let (mut h, requests) = misc_harness(Some(tmp.clone()));
        h.run();
        assert!(requests.borrow().is_empty(), "requested before the click");
        assert!(!tmp.exists(), "created before the click");
        h.get_by_label("Open AirScout Tmp Directory in Explorer Window")
            .click();
        h.run();
        assert_eq!(*requests.borrow(), vec![tmp.clone()]);
        assert!(tmp.is_dir());
    }

    #[test]
    fn open_program_directory() {
        // `btn_Options_Open_AirScoutDirectory`: the executable's directory.
        let (mut h, requests) = misc_harness(None);
        h.get_by_label("Open AirScout Program Directory in Explorer Window")
            .click();
        h.run();
        let exe = std::env::current_exe().unwrap();
        assert_eq!(
            *requests.borrow(),
            vec![exe.parent().unwrap().to_path_buf()]
        );
    }
}
