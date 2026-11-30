//! `FirstRunWizard`: the eleven pages of the Designer's `StepWizardControl` (terms, covered area,
//! elevation models and one page per model, user details, plane feeds, finish). Shown when the
//! settings file did not exist; nothing starts and nothing is written before Finish.

mod coverage;
mod feeds;
mod frame;
mod models;
mod pages;
mod user;

use super::disclaimer::{self, DisclaimerDlg, DisclaimerResult};
use crate::ui::control::{FLORAL_WHITE, PALE_GREEN};
use crate::ui::options::stations::{self, QrzOutcome, StationsState, Who};
use crate::ui::options::{
    covered_area_inclusive, validate_area_bounds_inclusive, AreaPreview, CoverageView, ViewRequest,
};
use crate::ui::station_map::StationMap;
use as_elevation::ElevationModel;
use as_geo::latlon::GPoint;
use as_geo::maidenhead;
use as_maps::TileStore;
use as_settings::Settings;
use as_stations::callsign;
use eframe::egui::{self, Color32, Ui};
use std::sync::Arc;

/// The upstream terms file, byte for byte (it begins with a UTF-8 BOM).
const TERMS: &str = include_str!("../../../../assets/TERMSANDCONDITIONS");

/// The AirScout-RS terms and privacy addendum, shown in addition to [`TERMS`] (D-044) and on
/// the Options Info tab (D-042).
const PORT_TERMS: &str = include_str!("../../../../assets/TERMS-AIRSCOUT-RS");

/// The terms for display: no BOM, no carriage returns.
pub fn terms_text() -> String {
    TERMS.trim_start_matches('\u{feff}').replace('\r', "")
}

/// The AirScout-RS addendum; it starts with its own `+++` heading.
pub fn port_terms_text() -> &'static str {
    PORT_TERMS
}

/// The text of `rb_TermsAndConditions`: DL2ALF's terms unchanged, then the addendum.
pub fn terms_page_text() -> String {
    format!("{}\n\n\n{}", terms_text(), PORT_TERMS.trim_end())
}

/// The window title while the wizard shows: the C# caption (`FirstRunWizard.cs:54`) with the
/// AirScout-RS version (plan Decision 7, D-045).
pub fn wizard_title() -> String {
    format!(
        "Welcome to AirScout - Aircraft Scatter Prediction V{} (c) 2013-2020 DL2ALF",
        env!("CARGO_PKG_VERSION")
    )
}

/// The pages of `sw_FirstRun`, in Designer order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WizardPage {
    Terms,
    Coverage,
    Elevation,
    Globe,
    Srtm3,
    Srtm1,
    Aster3,
    Aster1,
    User,
    Feed,
    Finish,
}

impl WizardPage {
    /// `(page, Designer name, page Text for the header, step text)`
    /// (`FirstRunWizard.Designer.cs:168-1139`).
    pub const ALL: [(WizardPage, &'static str, &'static str, &'static str); 11] = [
        (
            WizardPage::Terms,
            "wp_TermsAndConditions",
            "Agree to the Terms and C.",
            "Agree to the Terms and Conditions",
        ),
        (
            WizardPage::Coverage,
            "wp_GeneralCoverage",
            "Select the Covered Area",
            "Select the Covered Area",
        ),
        (
            WizardPage::Elevation,
            "wp_ElevationModel",
            "Elevation Model",
            "Elevation Model",
        ),
        (WizardPage::Globe, "wp_GLOBE", "GLOBE", "GLOBE"),
        (WizardPage::Srtm3, "wp_SRTM3", "SRTM3", "SRTM3"),
        (WizardPage::Srtm1, "wp_SRTM1", "SRTM1", "SRTM1"),
        (WizardPage::Aster3, "wp_ASTER3", "ASTER3", "ASTER3"),
        (WizardPage::Aster1, "wp_ASTER1", "ASTER1", "ASTER1"),
        (
            WizardPage::User,
            "wp_UserDetails",
            "User Details",
            "User Details",
        ),
        (
            WizardPage::Feed,
            "wp_PlaneFeeds",
            "Select a Plane Feed",
            "Select a Plane Feed",
        ),
        (WizardPage::Finish, "wp_Finish", "Finish", "Finish"),
    ];

    fn index(self) -> usize {
        Self::ALL
            .iter()
            .position(|(p, ..)| *p == self)
            .expect("every page is in ALL")
    }

    /// The Designer name of the page.
    pub fn name(self) -> &'static str {
        Self::ALL[self.index()].1
    }

    /// The page `Text`, shown in the header.
    pub fn text(self) -> &'static str {
        Self::ALL[self.index()].2
    }

    /// The text of the page in the step list.
    pub fn step_text(self) -> &'static str {
        Self::ALL[self.index()].3
    }

    /// The model of a model page.
    pub fn model(self) -> Option<ElevationModel> {
        match self {
            WizardPage::Globe => Some(ElevationModel::Globe),
            WizardPage::Srtm3 => Some(ElevationModel::Srtm3),
            WizardPage::Srtm1 => Some(ElevationModel::Srtm1),
            WizardPage::Aster3 => Some(ElevationModel::Aster3),
            WizardPage::Aster1 => Some(ElevationModel::Aster1),
            _ => None,
        }
    }

    /// The page of `m`; the Elevation Model page for `ElevationModel::None`.
    pub fn for_model(m: ElevationModel) -> WizardPage {
        match m {
            ElevationModel::None => WizardPage::Elevation,
            ElevationModel::Globe => WizardPage::Globe,
            ElevationModel::Srtm3 => WizardPage::Srtm3,
            ElevationModel::Srtm1 => WizardPage::Srtm1,
            ElevationModel::Aster3 => WizardPage::Aster3,
            ElevationModel::Aster1 => WizardPage::Aster1,
        }
    }
}

/// What the user asked for this frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WizardAction {
    None,
    Finish,
    /// Cancel: the app exits without writing settings.
    Cancel,
}

/// The wizard without any drawing: the page and the settings draft it edits.
pub struct WizardState {
    pub page: WizardPage,
    pub draft: Settings,
    pub terms_accepted: bool,
    /// `wp_UserDetails`: the edit state of My station (only [`Who::My`] is used): the locator
    /// box text and the call match.
    pub user: StationsState,
    /// `gm_Callsign`: camera, basemap and needle drag.
    user_map: StationMap,
    /// The next draw of the user page centres `gm_Callsign` on the locator and zooms by its
    /// length (`ValidateMyDetails`).
    user_recentre: bool,
    /// `tb_Locator` has the keyboard focus: the locator text is not rewritten from the position.
    locator_focused: bool,
    /// The call whose stored position the app should look up; read by
    /// [`Self::take_call_lookup`].
    call_lookup: Option<String>,
    /// `btn_QRZ` was clicked: the app should start the QRZ lookup; read by
    /// [`Self::take_qrz_request`]. Nothing else sets it.
    qrz_request: bool,
    /// `tsl_Status`: empty at load (`Say("")`), else why the last Next was refused.
    pub status: String,
    /// The disclaimer of the feed just picked and the slot it was picked in (the draft keeps
    /// the slot's old feed until accepted).
    pub disclaimer_dlg: Option<(usize, DisclaimerDlg)>,
    /// The page whose entry work last ran; `None` after a page was left.
    entered: Option<WizardPage>,
    /// `gm_Coverage`: the covered area over the cached tiles (Decision 2).
    preview: AreaPreview,
    /// `gm_<M>` of the current model page; one view serves all five pages.
    coverage: CoverageView,
    /// The model whose catalogue was asked for and has not answered yet.
    pub coverage_pending: Option<ElevationModel>,
    /// `lbl_<M>_Status`: empty on entry, then the C# progress texts, the tile count or
    /// `"error: …"`; cleared when the page is left.
    pub model_status: String,
    /// The model page whose catalogue failed the disk-space check: Next stays disabled there
    /// until the page is entered again (plan Decision 1).
    pub space_blocked: Option<ElevationModel>,
    /// The disk-space message of `space_blocked`, on one line.
    space_text: String,
    /// What the app should run or stop for the model pages; read by
    /// [`Self::take_view_request`].
    view_request: Option<ViewRequest>,
}

/// `lbl_<M>_Status` while the catalogue loads (`bw_<M>_MapUpdater_DoWork`,
/// `FirstRunWizard.cs:355`).
const CREATING: &str = "Creating elevation tile catalogue (please wait)...";

/// `lbl_<M>_Status` while the tiles are sorted (`FirstRunWizard.cs:358`).
const PROCESSING: &str = "Processing tiles...";

/// `text` on one line: every run of whitespace that holds a line break becomes one space (plan
/// Decision 3), the rest is kept.
pub(super) fn one_line(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut run = String::new();
    for c in text.chars() {
        if c.is_whitespace() {
            run.push(c);
            continue;
        }
        flush_run(&mut out, &mut run);
        out.push(c);
    }
    flush_run(&mut out, &mut run);
    out
}

/// Append a whitespace `run` to `out`: one space if it holds a line break, else as it is.
fn flush_run(out: &mut String, run: &mut String) {
    if run.contains(['\n', '\r']) {
        out.push(' ');
    } else {
        out.push_str(run);
    }
    run.clear();
}

impl WizardState {
    pub fn new(settings: &Settings) -> Self {
        Self {
            page: WizardPage::Terms,
            user: StationsState::new(settings),
            user_map: StationMap::new(),
            user_recentre: true,
            locator_focused: false,
            call_lookup: None,
            qrz_request: false,
            draft: settings.clone(),
            terms_accepted: false,
            status: String::new(),
            disclaimer_dlg: None,
            entered: None,
            preview: AreaPreview::inclusive(),
            coverage: CoverageView::inclusive(),
            coverage_pending: None,
            model_status: String::new(),
            space_blocked: None,
            space_text: String::new(),
            view_request: None,
        }
    }

    /// Whether `p` is a model page whose model is off (`UpdateElevationPages`,
    /// `FirstRunWizard.cs:307-316`): the step list hides it and Next and Back skip it.
    pub fn suppressed(&self, p: WizardPage) -> bool {
        p.model()
            .is_some_and(|m| !self.draft.elevation_enabled.is_enabled(m))
    }

    /// The C# `AllowNext` of the current page: whether Next (Finish on the last page) is enabled.
    /// `wp_Finish` keeps the default `true`.
    pub fn allow_next(&self) -> bool {
        self.next_refusal().is_none()
    }

    /// Why Next is not allowed on the current page.
    fn next_refusal(&self) -> Option<String> {
        match self.page {
            WizardPage::Terms if !self.terms_accepted => {
                Some("Accept the terms and conditions to continue".into())
            }
            WizardPage::Coverage => {
                // A stored invalid area makes the C# `NumericUpDown`s throw: kept as a guard.
                // Equal bounds pass, as in the C# boxes (`FirstRunWizard.cs:258-290`).
                let e = validate_area_bounds_inclusive(&self.draft.area);
                (!e.is_empty()).then(|| e.join("; "))
            }
            WizardPage::Elevation => {
                let e = &self.draft.elevation_enabled;
                (!(e.globe || e.srtm3 || e.srtm1 || e.aster3 || e.aster1))
                    .then(|| "Enable at least one elevation model".into())
            }
            WizardPage::User => {
                // `ValidateMyDetails` (`FirstRunWizard.cs:1199-1217`): a locator of at least six
                // characters, and both coordinates (the C# tests the longitude twice).
                let call = self.draft.my_call.trim().to_uppercase();
                if !callsign::check(&call) {
                    return Some("The call sign is not valid".into());
                }
                if !stations::loc_is_valid(&self.user.my.loc) {
                    return Some("The locator is not valid (e.g. JO50AA)".into());
                }
                let (lat, lon) = (self.draft.my_lat, self.draft.my_lon);
                if !(lat.is_finite() && lon.is_finite() && maidenhead::check_lat_lon(lat, lon)) {
                    return Some("The position is not valid".into());
                }
                None
            }
            WizardPage::Feed => {
                // `ValidatePlaneFeeds` (`FirstRunWizard.cs:1397-1403`): at least one feed. A
                // name that matches no registry feed counts as none, stricter than the C# (D-049).
                let any = self
                    .draft
                    .feed_slots()
                    .iter()
                    .any(|n| as_feeds::registry::feed_by_name(n).is_some());
                (!any).then(|| "Select at least one plane feed".into())
            }
            p if p.model().is_some() && self.space_blocked == p.model() => {
                Some(self.space_text.clone())
            }
            _ => None,
        }
    }

    #[allow(clippy::should_implement_trait)] // the brief names it `next`
    /// The Next button (Finish on the last page), AeroWizard's `NextPage`
    /// (`WizardPageContainer.cs:420-454`). If the page refuses it, `Err` says why and goes to
    /// `status` (plan Decision 3). On the last page `Ok(WizardAction::Finish)`: the wizard ends
    /// (`OnFinished`) and the page stays. Otherwise the wizard moves to the next page that is
    /// not suppressed and returns `Ok(WizardAction::None)`.
    pub fn next(&mut self) -> Result<WizardAction, String> {
        if let Some(reason) = self.next_refusal() {
            self.status = one_line(&reason);
            return Err(reason);
        }
        if self.page == WizardPage::Finish {
            return Ok(WizardAction::Finish);
        }
        if self.page == WizardPage::User {
            self.draft.my_call = self.draft.my_call.trim().to_uppercase();
        }
        let after = WizardPage::ALL[self.page.index() + 1..]
            .iter()
            .map(|(p, ..)| *p)
            .find(|p| !self.suppressed(*p));
        if let Some(p) = after {
            self.go_to(p);
        }
        Ok(WizardAction::None)
    }

    /// Go to the previous page that is not suppressed; nothing on the first page.
    pub fn back(&mut self) {
        let before = WizardPage::ALL[..self.page.index()]
            .iter()
            .rev()
            .map(|(p, ..)| *p)
            .find(|p| !self.suppressed(*p));
        if let Some(p) = before {
            self.go_to(p);
        }
    }

    /// The first page of the step list (Back is disabled there).
    fn is_first(&self) -> bool {
        WizardPage::ALL[..self.page.index()]
            .iter()
            .all(|(p, ..)| self.suppressed(*p))
    }

    fn go_to(&mut self, p: WizardPage) {
        self.page_left(self.page);
        self.page = p;
        self.page_entered(p);
        self.status.clear();
    }

    /// The C# `Leave` of page `p`; the next draw of a page runs its entry work again. A model
    /// page cancels its catalogue, drops the tiles and clears its status
    /// (`FirstRunWizard.cs:495-504`).
    fn page_left(&mut self, p: WizardPage) {
        self.entered = None;
        if p == WizardPage::User {
            self.user_map.stop_dragging();
            self.locator_focused = false;
            // The C# lookup blocks the page until its reply (`FirstRunWizard.cs:1334-1336`), so
            // it never ends on another page: drop the one still waiting.
            self.user.drop_qrz(Who::My);
        }
        if p.model().is_some() {
            if self.coverage_pending.take().is_some() {
                self.view_request = Some(ViewRequest::CancelCoverage);
            }
            self.coverage.leave();
            self.model_status.clear();
        }
    }

    /// The C# `Enter` of page `p`. The Terms text is bundled, so the C# file read at Enter
    /// (`FirstRunWizard.cs:189-210`) has no counterpart. Coverage refits `gm_Coverage` to the
    /// padded area (`UpdateCoverage`, `:227-252`). A model page fits `gm_<M>` to the padded
    /// area and draws the area only; unlike the C# it starts no catalogue download
    /// (`:463-493`, plan Decision 1).
    fn page_entered(&mut self, p: WizardPage) {
        self.entered = Some(p);
        if p == WizardPage::Coverage {
            self.preview.on_enter();
        }
        if p == WizardPage::User {
            // `wp_UserDetails_Enter` (`FirstRunWizard.cs:1129-1136`): the locator of the stored
            // position with the stored auto length, then `ValidateMyDetails`.
            self.locator_focused = false;
            let pos = GPoint::new(self.draft.my_lat, self.draft.my_lon);
            self.user.set_position(&mut self.draft, Who::My, pos);
            self.validate_my_details();
        }
        if let Some(m) = p.model() {
            self.coverage.enter(m);
            self.model_status.clear();
            self.space_blocked = None;
            // The C# loads the catalogue on page Enter; the port does while "Download missing
            // elevation data" is on, else on "Show coverage" (D-047).
            if self.draft.gui.elevation_download {
                self.show_coverage();
            }
        }
    }

    /// Run the entry work of the current page unless it ran since the page was entered, so a
    /// page set directly is drawn as after [`Self::next`].
    fn ensure_entered(&mut self) {
        if self.entered != Some(self.page) {
            self.page_entered(self.page);
        }
    }

    /// "Show coverage" on the current model page, and its entry while "Download missing
    /// elevation data" is on: ask the app for the model's tile catalogue within the covered
    /// area (D-047). Nothing while that catalogue still loads (the
    /// C# `if (!IsBusy)`), off a model page or with an invalid area.
    pub fn show_coverage(&mut self) {
        let Some(model) = self.page.model() else {
            return;
        };
        self.ensure_entered();
        if self.coverage_pending == Some(model) {
            return;
        }
        let Some(area) = covered_area_inclusive(&self.draft.area) else {
            return;
        };
        self.coverage.clear();
        self.coverage_pending = Some(model);
        self.model_status = CREATING.into();
        self.view_request = Some(ViewRequest::Coverage {
            model,
            base_url: self.draft.gui.elevation_base_url.clone(),
            area,
        });
    }

    /// The request for the app since the last call (a catalogue or its cancel).
    pub fn take_view_request(&mut self) -> Option<ViewRequest> {
        self.view_request.take()
    }

    /// Whether an answer for `model` belongs to the request of the page now shown.
    fn coverage_applies(&self, model: ElevationModel) -> bool {
        self.coverage_pending == Some(model) && self.page.model() == Some(model)
    }

    /// The catalogue of `model`: `found` tiles are in the database, `missing` ones are not;
    /// `free_bytes` is the free space of the elevation directory, `None` when unknown. Dropped
    /// unless the page of `model` is shown and asked for it. Draws the tiles, shows the tile
    /// count and runs the C# disk-space check (`FirstRunWizard.cs:388-406`): too little
    /// space blocks Next and says so in `tsl_Status` (plan Decisions 1 and 3). Unknown or zero
    /// free space skips the check, as the C# does.
    pub fn set_coverage(
        &mut self,
        model: ElevationModel,
        found: &[String],
        missing: &[String],
        free_bytes: Option<u64>,
    ) {
        if !self.coverage_applies(model) {
            return;
        }
        self.ensure_entered();
        self.coverage_pending = None;
        self.model_status = self.coverage.set_result(found, missing);
        // A new answer replaces the old check: its refusal goes with the block.
        if self.space_blocked.take().is_some() && self.status == self.space_text {
            self.status.clear();
        }
        let needed = missing.len() as u64 * models::per_tile(model);
        if let Some(available) = free_bytes.filter(|&a| a > 0 && a < needed) {
            self.space_text = one_line(&format!(
                "Not enough disk space for elevation database.\n\nAvailable: {available} bytes.\nNeeded: {needed}bytes.\n\nUncheck this option or try to enlarge free space on disk."
            ));
            self.space_blocked = Some(model);
            self.status = self.space_text.clone();
        }
    }

    /// A progress text of the catalogue job of `model`, dropped like [`Self::set_coverage`].
    /// The job's texts carry a `"{model}: "` prefix; they map to the C# texts of
    /// `bw_<M>_MapUpdater` (`FirstRunWizard.cs:355,358`), any other text is ignored.
    pub fn coverage_progress(&mut self, model: ElevationModel, text: &str) {
        if !self.coverage_applies(model) {
            return;
        }
        if text.ends_with("Creating elevation tile catalogue...") {
            self.model_status = CREATING.into();
        } else if text.ends_with(PROCESSING) {
            self.model_status = PROCESSING.into();
        }
    }

    /// The catalogue job of `model` failed with `text` (URL-free); dropped like
    /// [`Self::set_coverage`]. The label shows the error like Options does (D-047).
    pub fn coverage_failed(&mut self, model: ElevationModel, text: &str) {
        if !self.coverage_applies(model) {
            return;
        }
        self.coverage_pending = None;
        self.model_status = format!("error: {text}");
    }

    /// Whether `gm_<M>` has a basemap layer (only with a local tile store). Test hook.
    #[doc(hidden)]
    pub fn coverage_has_tile_layer(&self) -> bool {
        self.coverage.has_tile_layer()
    }

    /// Number of catalogue tiles `gm_<M>` draws. Test hook.
    #[doc(hidden)]
    pub fn coverage_tile_count(&self) -> usize {
        self.coverage.tile_count()
    }

    /// `ValidateMyDetails` (`FirstRunWizard.cs:1138-1218`), run on page entry and after each
    /// user page edit: with a valid position the locator box follows it (auto length, unless the
    /// box is being edited) and, unless the needle is being dragged, the next draw recentres
    /// `gm_Callsign` on the locator and zooms by its length.
    fn validate_my_details(&mut self) {
        let (lat, lon) = (self.draft.my_lat, self.draft.my_lon);
        if !maidenhead::check_lat_lon(lat, lon) {
            return;
        }
        if !self.locator_focused {
            let gui = &self.draft.gui;
            if let Ok(Some(loc)) = maidenhead::loc_from_lat_lon(
                lat,
                lon,
                gui.locator_small_letters_for_subsquares,
                gui.locator_max_length.clamp(6, 14) / 2,
                true,
            ) {
                self.user.my.loc = loc;
            }
        }
        // The locator square of the locator box and the needle (`FirstRunWizard.cs:1162-1177`);
        // both stay where they were while the position is not valid.
        let square = maidenhead::bounds_from_loc(self.user.my.loc.trim())
            .ok()
            .map(|b| [b.min_lat, b.min_lon, b.max_lat, b.max_lon]);
        self.user_map.set_position(GPoint::new(lat, lon), square);
        if !self.user_map.dragging() {
            self.user_recentre = true;
        }
    }

    /// `tb_Callsign_TextChanged` (`FirstRunWizard.cs:1220-1244`): the (upper-cased) `call` is the
    /// draft call; a valid one asks the app for its stored position.
    fn edit_call(&mut self, call: String) {
        self.draft.my_call = call;
        if callsign::check(&self.draft.my_call) {
            self.call_lookup = Some(self.draft.my_call.clone());
        }
        self.validate_my_details();
    }

    /// `tb_Latitude_TextChanged` / `tb_Longitude_TextChanged`: the typed position.
    fn edit_position(&mut self, pos: GPoint) {
        self.user.set_position(&mut self.draft, Who::My, pos);
        self.validate_my_details();
    }

    /// `tb_Locator_TextChanged` (`FirstRunWizard.cs:1256-1276`): a valid locator of at least six
    /// characters moves the position to its centre, any other text clears it.
    fn edit_locator(&mut self, text: &str) {
        self.user
            .my
            .set_loc(text, &mut self.draft.my_lat, &mut self.draft.my_lon);
        self.validate_my_details();
    }

    /// The needle was dragged to `p` with a valid call (`gm_Callsign_MouseMove`,
    /// `FirstRunWizard.cs:1289-1307`), clamped like `MapStationState::drag_to`.
    fn drag_needle(&mut self, p: GPoint) {
        if !p.lat.is_finite() || !p.lon.is_finite() {
            return;
        }
        let p = GPoint::new(
            p.lat.clamp(-89.999_999, 89.999_999),
            p.lon.clamp(-180.0, 179.999_999),
        );
        self.edit_position(p);
    }

    /// The call whose stored position the app should look up, since the last call.
    pub fn take_call_lookup(&mut self) -> Option<String> {
        self.call_lookup.take()
    }

    /// The app's answer for `call`: its stored `position`, `None` when the station database has
    /// none. Ignored unless `call` is still the field's text. A hit moves the station, a miss
    /// clears its position and locator (`FirstRunWizard.cs:1222-1240`); then
    /// `ValidateMyDetails`, so a hit recentres the map.
    pub fn apply_call_lookup(&mut self, call: &str, position: Option<GPoint>) {
        if self.draft.my_call != call {
            return;
        }
        self.user
            .apply_call_match(&mut self.draft, Who::My, call, position);
        self.validate_my_details();
    }

    /// The call of the QRZ lookup: the draft call, trimmed and upper-cased, if it passes the
    /// call check.
    pub(crate) fn qrz_call(&self) -> Option<String> {
        let call = self.draft.my_call.trim().to_ascii_uppercase();
        callsign::check(&call).then_some(call)
    }

    /// Whether `btn_QRZ` is enabled: a valid call and no lookup waiting for its reply.
    fn qrz_enabled(&self) -> bool {
        self.qrz_call().is_some() && !self.user.qrz_pending(Who::My)
    }

    /// Whether `btn_QRZ` was clicked since the last call; the app then starts the lookup
    /// (`btn_QRZ_Click`, `FirstRunWizard.cs:1326-1373`).
    pub fn take_qrz_request(&mut self) -> bool {
        std::mem::take(&mut self.qrz_request)
    }

    /// Whether a QRZ lookup started from the page waits for its reply. Test hook.
    #[doc(hidden)]
    pub fn qrz_pending(&self) -> bool {
        self.user.qrz_pending(Who::My)
    }

    /// The reply `position` of the QRZ lookup `id`. Dropped unless it is the one awaited and
    /// the call, the position and the locator box are unchanged since the click. The QRZ
    /// position is taken only if its 6-character locator equals the first six characters of the
    /// locator box; then `ValidateMyDetails`. `status` shows the C# `MessageBox` text on one
    /// line (`FirstRunWizard.cs:1364,1372`, plan Decision 3).
    pub(crate) fn finish_qrz(&mut self, id: u64, position: Result<GPoint, String>) {
        match self.user.finish_qrz(&mut self.draft, Who::My, id, position) {
            QrzOutcome::Dropped => return,
            // `tb_Latitude.Value`/`tb_Longitude.Value` run `ValidateMyDetails` only with the
            // taken position (`FirstRunWizard.cs:1358-1364`): a failed reply leaves the map.
            QrzOutcome::Applied => self.validate_my_details(),
            QrzOutcome::Failed => {}
        }
        if let Some(text) = self.user.message() {
            self.status = one_line(text);
        }
    }

    /// The `tb_Locator` background: PaleGreen when the position is more precise than its
    /// 6-character locator, else FloralWhite (`FirstRunWizard.cs:1144-1153`). Test hook too.
    #[doc(hidden)]
    pub fn locator_fill(&self) -> Color32 {
        if matches!(
            maidenhead::is_precise(self.draft.my_lat, self.draft.my_lon, 3),
            Ok(true)
        ) {
            PALE_GREEN
        } else {
            FLORAL_WHITE
        }
    }

    /// Whether `gm_Callsign` has a basemap layer (only with a local tile store). Test hook.
    #[doc(hidden)]
    pub fn user_has_tile_layer(&self) -> bool {
        self.user_map.has_tile_layer()
    }

    /// `gm_Callsign`'s camera: its detached centre as `(lon, lat)` and its zoom. Test hook.
    #[doc(hidden)]
    pub fn user_camera(&self) -> (Option<(f64, f64)>, f64) {
        self.user_map.camera()
    }

    /// Where `gm_Callsign` draws the needle, as `(lat, lon)`. Test hook.
    #[doc(hidden)]
    pub fn user_needle(&self) -> (f64, f64) {
        self.user_map.needle()
    }

    /// The locator square `gm_Callsign` draws as `[min_lat, min_lon, max_lat, max_lon]`. Test
    /// hook.
    #[doc(hidden)]
    pub fn user_square(&self) -> Option<[f64; 4]> {
        self.user_map.square()
    }

    /// The scale bar labels `gm_Callsign` drew in the last frame. Test hook.
    #[doc(hidden)]
    pub fn user_scale_labels(&self) -> Vec<&'static str> {
        self.user_map.scale_labels()
    }

    /// Whether `gm_Coverage` has a basemap layer (only with a local tile store; the layer is
    /// the cache-only one). Test hook.
    #[doc(hidden)]
    pub fn area_has_tile_layer(&self) -> bool {
        self.preview.has_tile_layer()
    }

    /// The area `gm_Coverage` draws its rectangle for as `(min_lat, min_lon, max_lat,
    /// max_lon)`, `None` when it draws none. Test hook.
    #[doc(hidden)]
    pub fn area_overlay(&self) -> Option<(f64, f64, f64, f64)> {
        self.preview
            .overlay()
            .map(|r| (r.min_lat, r.min_lon, r.max_lat, r.max_lon))
    }

    /// `gm_Coverage`'s camera: its detached centre as `(lon, lat)` and its zoom. Test hook.
    #[doc(hidden)]
    pub fn area_camera(&self) -> (Option<(f64, f64)>, f64) {
        self.preview.camera()
    }

    /// Point `gm_Coverage`'s camera at `(lon, lat)` and `zoom`, away from the fitted view.
    /// Test hook.
    #[doc(hidden)]
    pub fn move_area_camera(&mut self, lon: f64, lat: f64, zoom: f64) {
        self.preview.move_camera(lon, lat, zoom);
    }

    /// Point `gm_Callsign`'s camera at `(lon, lat)` and `zoom`, as a pan and a zoom by the user
    /// do. Test hook.
    #[doc(hidden)]
    pub fn move_user_camera(&mut self, lon: f64, lat: f64, zoom: f64) {
        self.user_map.move_camera(lon, lat, zoom);
    }

    /// The settings to run with: the draft, first run done.
    pub fn finished_settings(&self) -> Settings {
        let mut s = self.draft.clone();
        s.first_run = false;
        s
    }

    /// Draw the wizard client centred in the window. Nothing else is drawn meanwhile, so the
    /// main map fetches no tiles.
    pub fn show(&mut self, ui: &mut Ui, store: Option<&Arc<TileStore>>) -> WizardAction {
        self.show_with(ui, store, None)
    }

    /// [`Self::show`], the maps drawn with `provider_override` instead of the draft's provider
    /// when set (the app's provider override, a test seam). The maps stay cache-only either way.
    pub fn show_with(
        &mut self,
        ui: &mut Ui,
        store: Option<&Arc<TileStore>>,
        provider_override: Option<crate::tiles::TileProvider>,
    ) -> WizardAction {
        let ctx = ui.ctx().clone();
        let action = frame::frame(ui, self, |ui, st, rect| {
            st.ensure_entered();
            pages::show(ui, st, rect, store, provider_override.as_ref());
        });
        self.show_disclaimer(&ctx);
        action
    }

    fn show_disclaimer(&mut self, ctx: &egui::Context) {
        if let Some((slot, dlg)) = self.disclaimer_dlg.take() {
            let result: DisclaimerResult = dlg.show(ctx);
            self.disclaimer_dlg =
                disclaimer::resolve(&mut self.draft, slot, dlg, result).map(|d| (slot, d));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::one_line;

    #[test]
    fn one_line_joins_line_breaks() {
        assert_eq!(one_line("locator. \nNo update"), "locator. No update");
        assert_eq!(one_line("database.\n\nAvailable"), "database. Available");
        assert_eq!(one_line("a\r\n  b"), "a b");
        // other whitespace is kept
        assert_eq!(one_line("a  b\tc "), "a  b\tc ");
        assert_eq!(one_line(""), "");
    }
}
