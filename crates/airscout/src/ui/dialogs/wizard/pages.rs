//! The page bodies of `sw_FirstRun`: Terms (`wp_TermsAndConditions`), Elevation Model
//! (`wp_ElevationModel`) and Finish (`wp_Finish`) at their Designer rects, the covered area
//! page through [`super::coverage`], the model pages through [`super::models`], the user
//! details page through [`super::user`] and the plane feeds page through [`super::feeds`].

use super::{coverage, feeds, models, terms_page_text, user, WizardPage, WizardState};
use crate::tiles::MapTiles;
use crate::ui::forms::geometry::designer_rect;
use crate::ui::forms::trace::{self, Kind};
use crate::ui::forms::widgets;
use crate::ui::options::{fitted_wrapped_centred_label, fitted_wrapped_label, CoverageAction};
use as_maps::TileStore;
use eframe::egui::{self, Rect, ScrollArea, Ui};
use std::sync::{Arc, OnceLock};

/// `cb_TermsAndConditions`.
const TERMS_CHECK: &str = "I agree with the terms and conditions above.";

/// The Rust-only note after `cb_TermsAndConditions` (plan Decision 5, D-044).
const TERMS_PORT_NOTE: &str = "AirScout-RS uploads no station data. The upload and the AirScout ID described above are not part of this port.";

/// `richTextBox2` (`FirstRunWizard.resx:155-167`, verbatim with its typos).
const ELEVATION_TEXT: &str = "Elevation models are essential for work with AirScout. They are needed for calculating radio horizons and propagation paths.
The software can handle the most common models available for the public:

GLOBE: 1km x 1km resolution, covers whole earth
SRTM3: 90m x 90m resolution, covers only -60° ... +60° (with some inoffical extensions to Norh)
SRTM1: 30m x 30m resolution, covers only -60° ... +60°
ASTER3: 90m x 90m resolution, covers -83° ... +83° (aggregated from ASTER1, very raw data )
ASTER1: 30m x 30m resolution, covers -83° ... +83° (very raw data)

Elevation data are provided in files. AirScout is trying to download and stores them locally. If you have them already somewhere on your computer, you can select a user specific path.

You must choose at least one elevation model to continue.";

/// The text `wp_Finish_Enter` puts into `lbl_Finish` (`FirstRunWizard.cs:1123`, typo kept).
const FINISH_TEXT: &str = "All inputs are done successfully. You can start AirScout now.\n\nIn case of missing elevation data the download will start immediately.\n\nFull funtionality will not be reached until\nthe database is up to date.";

/// The size of the page body: the Designer size, grown where a control needs room.
pub(super) fn size(page: WizardPage) -> [i32; 2] {
    match page {
        // 586×396 grown for `lbl_TermsAndConditions_Port` (72 + 426 = 498, clear of the
        // command row at 506).
        WizardPage::Terms => [586, 426],
        _ => [586, 398],
    }
}

/// Draw the current page of `st` in `page`; `store` is the local tile store of the maps, which
/// draw `provider_override` instead of the draft's provider when set (test seam). Before Finish
/// the network stays off, so every wizard map is cache-only (D-046), also while the main map
/// would download.
pub(super) fn show(
    ui: &mut Ui,
    st: &mut WizardState,
    page: Rect,
    store: Option<&Arc<TileStore>>,
    provider_override: Option<&crate::tiles::TileProvider>,
) {
    let source =
        MapTiles::cache_only(store.cloned()).with_provider_override(provider_override.cloned());
    let store = &source;
    match st.page {
        WizardPage::Terms => terms_page(ui, st, page),
        WizardPage::Coverage => coverage::show(ui, page, st, store),
        WizardPage::Elevation => elevation(ui, st, page),
        WizardPage::Globe
        | WizardPage::Srtm3
        | WizardPage::Srtm1
        | WizardPage::Aster3
        | WizardPage::Aster1 => {
            let model = st.page.model().expect("a model page");
            if models::show(ui, page, model, st, store) == Some(CoverageAction::Load) {
                st.show_coverage();
            }
        }
        WizardPage::User => {
            let _ = user::show(ui, page, st, store);
        }
        WizardPage::Feed => feeds::show(ui, page, st),
        WizardPage::Finish => {
            let rect = designer_rect(page, [55, 67], [486, 271]);
            fitted_wrapped_centred_label(ui, "lbl_Finish", FINISH_TEXT, rect);
        }
    }
}

/// The bundled terms followed by the AirScout-RS addendum, built once.
fn terms() -> &'static str {
    static TEXT: OnceLock<String> = OnceLock::new();
    TEXT.get_or_init(terms_page_text)
}

/// `wp_TermsAndConditions`: the terms docked Top with the AirScout-RS addendum after them
/// (D-044), the check box (enabled only with a terms text, `FirstRunWizard.cs:205-208`) and
/// the port note below it.
fn terms_page(ui: &mut Ui, st: &mut WizardState, page: Rect) {
    let text = terms();
    // `BorderStyle` default (`Fixed3D`): bordered.
    read_only_box(
        ui,
        "rb_TermsAndConditions",
        text,
        designer_rect(page, [0, 0], [586, 343]),
        true,
    );
    check(
        ui,
        "cb_TermsAndConditions",
        TERMS_CHECK,
        &mut st.terms_accepted,
        !super::TERMS.trim_start_matches('\u{feff}').is_empty(),
        designer_rect(page, [15, 373], [260, 19]),
    );
    fitted_wrapped_label(
        ui,
        "lbl_TermsAndConditions_Port",
        TERMS_PORT_NOTE,
        designer_rect(page, [15, 396], [556, 30]),
    );
}

/// `wp_ElevationModel`: the explanation and one check box per model.
fn elevation(ui: &mut Ui, st: &mut WizardState, page: Rect) {
    // `BorderStyle.None` (`FirstRunWizard.Designer.cs:415`): no border.
    read_only_box(
        ui,
        "richTextBox2",
        ELEVATION_TEXT,
        designer_rect(page, [13, 13], [558, 212]),
        false,
    );
    let e = &mut st.draft.elevation_enabled;
    for (name, text, location, size, value) in [
        (
            "cb_GLOBE",
            "Use GLOBE Elevation Model (strongly recommended)",
            [85, 252],
            [397, 25],
            &mut e.globe,
        ),
        (
            "cb_SRTM3",
            "Use SRTM3 Elevation Model (optional)",
            [85, 277],
            [294, 25],
            &mut e.srtm3,
        ),
        (
            "cb_SRTM1",
            "Use SRTM1 Elevation Model (not recommended)",
            [85, 303],
            [365, 25],
            &mut e.srtm1,
        ),
        (
            "cb_ASTER3",
            "Use ASTER3 Elevation Model (experimental)",
            [85, 329],
            [332, 25],
            &mut e.aster3,
        ),
        (
            "cb_ASTER1",
            "Use ASTER1 Elevation Model (experimental)",
            [85, 355],
            [332, 25],
            &mut e.aster1,
        ),
    ] {
        check(
            ui,
            name,
            text,
            value,
            true,
            designer_rect(page, location, size),
        );
    }
}

/// A check box at its Designer `rect`, left-aligned on one line.
fn check(ui: &mut Ui, name: &str, text: &str, value: &mut bool, enabled: bool, rect: Rect) {
    trace::record(ui, name, Kind::Text, text, rect);
    widgets::put_left(ui, rect, |ui: &mut Ui| {
        ui.add_enabled(enabled, egui::Checkbox::new(value, text))
    });
}

/// A read-only `RichTextBox` at its Designer `rect`: `text` wrapped, scrolling vertically, with
/// a 1 pt frame when `border`. The trace records the displayed `text`.
fn read_only_box(ui: &mut Ui, name: &str, text: &str, rect: Rect, border: bool) {
    trace::record(ui, name, Kind::Text, text, rect);
    if border {
        ui.painter().rect_stroke(
            rect,
            0.0,
            ui.visuals().widgets.noninteractive.bg_stroke,
            egui::StrokeKind::Inside,
        );
    }
    widgets::scoped(ui, rect.shrink(1.0), |ui| {
        ScrollArea::vertical()
            .id_salt(name)
            .auto_shrink(false)
            .show(ui, |ui| {
                egui::Frame::NONE.inner_margin(4.0).show(ui, |ui| {
                    ui.add(egui::Label::new(text).wrap());
                });
            });
    });
}
