//! FirstRunWizard fidelity: the AeroWizard frame, the page model and the Designer pages against
//! `FirstRunWizard.json`.

mod gui_ref;

use airscout::ui::dialogs::wizard::{WizardAction, WizardPage, WizardState};
use airscout::ui::forms::trace::{self, Entry, Kind};
use airscout::ui::palette;
use as_elevation::ElevationModel;
use as_settings::{ElevationEnabled, Settings};
use eframe::egui;
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::Harness;
use gui_ref::contrast::{disabled_rects, low_contrast, LowText};
use gui_ref::fidelity::{
    assert_allowlist, assert_designer_rects, assert_subtree, compare, load_allow, load_deviations,
};

/// The three render settings the Designer-rect checks run at.
const RENDER_SETTINGS: [(egui::Vec2, f32); 3] = [
    (egui::vec2(1366.0, 768.0), 1.0),
    (egui::vec2(900.0, 600.0), 1.0),
    (egui::vec2(900.0, 600.0), 2.0),
];

/// The text `wp_Finish_Enter` puts into `lbl_Finish` (`FirstRunWizard.cs:1123`, typo kept).
const FINISH_TEXT: &str = "All inputs are done successfully. You can start AirScout now.\n\nIn case of missing elevation data the download will start immediately.\n\nFull funtionality will not be reached until\nthe database is up to date.";

/// The Rust-only note below `cb_TermsAndConditions` (plan Decision 5, D-044).
const TERMS_PORT_TEXT: &str = "AirScout-RS uploads no station data. The upload and the AirScout ID described above are not part of this port.";

const TERMS_CHECK_TEXT: &str = "I agree with the terms and conditions above.";

/// The bundled terms file, which the C# loads into `rb_TermsAndConditions` at Enter in place of
/// the Designer text (`FirstRunWizard.cs:189-210`, D-044).
const TERMS_FILE: &str = include_str!("../assets/TERMSANDCONDITIONS");

/// The AirScout-RS terms and privacy addendum, shown after `TERMS_FILE` (D-044).
const PORT_TERMS_FILE: &str = include_str!("../assets/TERMS-AIRSCOUT-RS");

/// The five model check boxes of `wp_ElevationModel`, top to bottom.
const MODEL_CHECKS: [(&str, &str); 5] = [
    (
        "cb_GLOBE",
        "Use GLOBE Elevation Model (strongly recommended)",
    ),
    ("cb_SRTM3", "Use SRTM3 Elevation Model (optional)"),
    ("cb_SRTM1", "Use SRTM1 Elevation Model (not recommended)"),
    ("cb_ASTER3", "Use ASTER3 Elevation Model (experimental)"),
    ("cb_ASTER1", "Use ASTER1 Elevation Model (experimental)"),
];

fn all_models() -> ElevationEnabled {
    ElevationEnabled {
        globe: true,
        srtm3: true,
        srtm1: true,
        aster3: true,
        aster1: true,
    }
}

/// A wizard on `page` with all five models enabled (no page suppressed), then `setup`.
fn wizard(page: WizardPage, setup: impl FnOnce(&mut WizardState)) -> WizardState {
    let s = Settings {
        elevation_enabled: all_models(),
        ..Settings::default()
    };
    let mut w = WizardState::new(&s);
    w.page = page;
    setup(&mut w);
    w
}

/// The harness state: the wizard and the last action it returned.
struct Wiz {
    w: WizardState,
    action: WizardAction,
}

/// The real wizard at `size` / `ppp`, tracing on, tooltips without delay, in the dark theme.
fn harness(
    page: WizardPage,
    size: egui::Vec2,
    ppp: f32,
    setup: impl FnOnce(&mut WizardState),
) -> Harness<'static, Wiz> {
    harness_in(egui::Theme::Dark, page, size, ppp, setup)
}

/// As [`harness`], in `theme`.
fn harness_in(
    theme: egui::Theme,
    page: WizardPage,
    size: egui::Vec2,
    ppp: f32,
    setup: impl FnOnce(&mut WizardState),
) -> Harness<'static, Wiz> {
    let w = wizard(page, setup);
    Harness::builder()
        .with_size(size)
        .with_pixels_per_point(ppp)
        .with_theme(theme)
        .build_ui_state(
            |ui, s: &mut Wiz| {
                trace::enable(ui.ctx());
                ui.ctx()
                    .all_styles_mut(|st| st.interaction.tooltip_delay = 0.0);
                let action = s.w.show(ui, None);
                if action != WizardAction::None {
                    s.action = action;
                }
            },
            Wiz {
                w,
                action: WizardAction::None,
            },
        )
}

/// One settled frame of `h` with tracing on.
fn settled_trace(h: &mut Harness<'static, Wiz>) -> Vec<Entry> {
    h.run();
    trace::take(&h.ctx);
    h.step();
    trace::take(&h.ctx)
}

/// Run the real wizard on `page` at `size` / `ppp` for one settled frame with tracing on.
fn trace_wizard_page(
    page: WizardPage,
    size: egui::Vec2,
    ppp: f32,
    setup: impl FnOnce(&mut WizardState),
) -> Vec<Entry> {
    let mut h = harness(page, size, ppp, setup);
    settled_trace(&mut h)
}

/// Merge the traces of several frames into one, keeping a single entry per
/// `(path, name, kind)`. First occurrence wins.
fn merge_traces(frames: impl IntoIterator<Item = Vec<Entry>>) -> Vec<Entry> {
    let mut merged: Vec<Entry> = Vec::new();
    for frame in frames {
        for entry in frame {
            if !merged
                .iter()
                .any(|m| m.path == entry.path && m.name == entry.name && m.kind == entry.kind)
            {
                merged.push(entry);
            }
        }
    }
    merged
}

/// The traces of `pages`, merged.
fn trace_wizard_pages(pages: &[WizardPage], size: egui::Vec2, ppp: f32) -> Vec<Entry> {
    merge_traces(
        pages
            .iter()
            .map(|&p| trace_wizard_page(p, size, ppp, |_| {})),
    )
}

/// The drawn rect of `name` (a `Container` or `Text` entry).
fn rect_of(t: &[Entry], name: &str) -> egui::Rect {
    t.iter()
        .find(|e| e.name == name)
        .unwrap_or_else(|| panic!("{name} not in trace"))
        .rect
}

fn entry<'a>(t: &'a [Entry], name: &str) -> &'a Entry {
    t.iter()
        .find(|e| e.name == name)
        .unwrap_or_else(|| panic!("{name} not in trace"))
}

/// `inner` lies inside `outer` (half a point of rounding allowed).
fn inside(inner: egui::Rect, outer: egui::Rect) -> bool {
    outer.expand(0.5).contains_rect(inner)
}

/// One line of body text, with the checkbox icon's height.
const ONE_LINE: f32 = 22.0;

#[test]
fn pages_in_designer_order() {
    let reference = gui_ref::load("FirstRunWizard");
    let mut pages: Vec<_> = reference
        .controls
        .iter()
        .filter(|c| c.kind == "WizardPage")
        .collect();
    pages.sort_by_key(|c| c.index);
    assert_eq!(pages.len(), WizardPage::ALL.len());
    for (c, (page, name, text, _)) in pages.iter().zip(WizardPage::ALL) {
        assert_eq!(c.name, name, "{page:?}");
        assert_eq!(c.text.as_deref(), Some(text), "{page:?}");
    }
    let steps: Vec<&str> = WizardPage::ALL.iter().map(|p| p.3).collect();
    assert_eq!(
        steps,
        [
            "Agree to the Terms and Conditions",
            "Select the Covered Area",
            "Elevation Model",
            "GLOBE",
            "SRTM3",
            "SRTM1",
            "ASTER3",
            "ASTER1",
            "User Details",
            "Select a Plane Feed",
            "Finish",
        ]
    );
    for m in ElevationModel::ALL {
        assert_eq!(WizardPage::for_model(m).model(), Some(m));
    }
    assert_eq!(WizardPage::Elevation.model(), None);
}

#[test]
fn frame_matches_designer() {
    let t = trace_wizard_page(WizardPage::Terms, egui::vec2(900.0, 600.0), 1.0, |_| {});
    let client = t
        .iter()
        .find(|e| e.name == "$this" && e.kind == Kind::Container)
        .expect("the client is recorded")
        .rect;
    assert_eq!(client.size(), egui::vec2(834.0, 561.0));
    let sw = rect_of(&t, "sw_FirstRun");
    assert_eq!(sw.min, client.min);
    assert_eq!(sw.size(), egui::vec2(834.0, 539.0));
    let ss = rect_of(&t, "ss_Main");
    assert!((ss.max.y - client.max.y).abs() <= 0.5, "{ss:?} {client:?}");
    assert_eq!(ss.size(), egui::vec2(834.0, 22.0));
    assert_eq!(ss.min.y, sw.max.y);
    assert_subtree("FirstRunWizard", "ss_Main", None, &t);
    let page = rect_of(&t, "wp_TermsAndConditions");
    assert_eq!(page.min - sw.min, egui::vec2(224.0, 72.0));

    // Centred in a larger window.
    let t = trace_wizard_page(WizardPage::Terms, egui::vec2(1366.0, 768.0), 1.0, |_| {});
    let client = rect_of(&t, "$this");
    assert!((client.center().x - 683.0).abs() <= 8.0, "{client:?}");
    assert!((client.center().y - 384.0).abs() <= 8.0, "{client:?}");
}

#[test]
fn simple_pages_match_designer() {
    for (size, ppp) in RENDER_SETTINGS {
        let at = format!("{size:?} ppp {ppp}");
        let t = trace_wizard_pages(
            &[WizardPage::Terms, WizardPage::Elevation, WizardPage::Finish],
            size,
            ppp,
        );
        for page in ["wp_TermsAndConditions", "wp_ElevationModel", "wp_Finish"] {
            assert_subtree("FirstRunWizard", page, None, &t);
        }
        let mut names = vec![
            "rb_TermsAndConditions",
            "cb_TermsAndConditions",
            "richTextBox2",
            "lbl_Finish",
        ];
        names.extend(MODEL_CHECKS.iter().map(|(n, _)| *n));
        assert_designer_rects("FirstRunWizard", &t, &names);

        // The pages sit at their origin, at their Designer size; the Terms page grows for
        // the port note and stays clear of the command row.
        let sw = rect_of(&t, "sw_FirstRun");
        for page in ["wp_ElevationModel", "wp_Finish"] {
            let r = rect_of(&t, page);
            assert_eq!(r.min - sw.min, egui::vec2(224.0, 72.0), "{page} {at}");
            assert_eq!(r.size(), egui::vec2(586.0, 398.0), "{page} {at}");
        }
        let terms = rect_of(&t, "wp_TermsAndConditions");
        assert_eq!(terms.size(), egui::vec2(586.0, 426.0), "{at}");
        assert!(terms.max.y - sw.min.y <= 498.0, "{at}");

        let port = entry(&t, "lbl_TermsAndConditions_Port");
        assert_eq!(port.text, TERMS_PORT_TEXT);
        assert_eq!(port.path, ["sw_FirstRun", "wp_TermsAndConditions"], "{at}");
        assert_eq!(
            port.rect,
            egui::Rect::from_min_size(terms.min + egui::vec2(15.0, 396.0), egui::vec2(556.0, 30.0)),
            "{at}"
        );
        assert!(inside(port.rect, terms), "{at}");
        assert!(
            port.rect.min.y >= rect_of(&t, "cb_TermsAndConditions").max.y,
            "{at}"
        );
        assert_eq!(entry(&t, "lbl_Finish").text, FINISH_TEXT, "{at}");
    }
}

#[test]
fn simple_pages_fit() {
    for (size, ppp) in RENDER_SETTINGS {
        let at = format!("{size:?} ppp {ppp}");

        // Terms: the check box and the port note on one and two lines inside the page, below
        // the terms box and clear of each other.
        let mut h = harness(WizardPage::Terms, size, ppp, |_| {});
        let t = settled_trace(&mut h);
        let page = rect_of(&t, "wp_TermsAndConditions");
        let rb = rect_of(&t, "rb_TermsAndConditions");
        let check = h.get_by_label(TERMS_CHECK_TEXT).rect();
        let port = h.get_by_label(TERMS_PORT_TEXT).rect();
        assert!(inside(check, page), "check {check:?} {at}");
        assert!(check.height() <= ONE_LINE, "check wraps {check:?} {at}");
        assert!(check.min.y >= rb.max.y, "check overlaps the terms {at}");
        assert!(inside(port, page), "port {port:?} {at}");
        assert!(
            inside(port, rect_of(&t, "lbl_TermsAndConditions_Port")),
            "{at}"
        );
        assert!(port.min.y >= check.max.y, "port overlaps the check {at}");

        // Elevation Model: each check box on one line, inside the page, below the text and
        // clear of the next.
        let mut h = harness(WizardPage::Elevation, size, ppp, |_| {});
        let t = settled_trace(&mut h);
        let page = rect_of(&t, "wp_ElevationModel");
        let text = rect_of(&t, "richTextBox2");
        let mut above = text;
        for (name, label) in MODEL_CHECKS {
            let r = h.get_by_label(label).rect();
            assert!(inside(r, page), "{name} {r:?} {at}");
            assert!(r.height() <= ONE_LINE, "{name} wraps {r:?} {at}");
            assert!(r.min.y >= above.max.y, "{name} overlaps {above:?} {at}");
            above = r;
        }
    }
}

#[test]
fn step_list_hides_suppressed_pages() {
    let mut h = harness(WizardPage::Terms, egui::vec2(1366.0, 768.0), 1.0, |w| {
        w.draft.elevation_enabled = ElevationEnabled::only(ElevationModel::Globe)
    });
    h.run();
    let mut shown = Vec::new();
    for (page, _, _, step) in WizardPage::ALL {
        let n = h.query_all_by_label(step).count();
        if page.model().is_some_and(|m| m != ElevationModel::Globe) {
            assert_eq!(n, 0, "{step} is suppressed");
        } else {
            assert_eq!(n, 1, "{step} is listed once");
            shown.push(step);
        }
    }
    // eleven pages, four of them suppressed
    assert_eq!(shown.len(), 7);
    assert!(shown.contains(&"GLOBE"));
}

#[test]
fn next_follows_allow_next() {
    use egui::accesskit::Role;
    let mut h = harness(WizardPage::Terms, egui::vec2(1366.0, 768.0), 1.0, |w| {
        *w = WizardState::new(&Settings::default());
    });
    h.run();
    assert!(h
        .get_by_role_and_label(Role::Button, "Back")
        .accesskit_node()
        .is_disabled());
    assert!(h
        .get_by_role_and_label(Role::Button, "Next")
        .accesskit_node()
        .is_disabled());
    h.get_by_label(TERMS_CHECK_TEXT).click();
    h.run();
    assert!(h.state().w.terms_accepted);
    let next = h.get_by_role_and_label(Role::Button, "Next");
    assert!(!next.accesskit_node().is_disabled());
    next.click();
    h.run();
    assert_eq!(h.state().w.page, WizardPage::Coverage);

    // Elevation with no model: Next is disabled and says why.
    let mut h = harness(WizardPage::Elevation, egui::vec2(1366.0, 768.0), 1.0, |w| {
        w.draft.elevation_enabled = ElevationEnabled::only(ElevationModel::Globe);
        w.draft.elevation_enabled.globe = false;
    });
    h.run();
    let next = h.get_by_role_and_label(Role::Button, "Next");
    assert!(next.accesskit_node().is_disabled());
    next.hover();
    for _ in 0..5 {
        h.step();
    }
    assert!(
        h.query_by_label("Enable at least one elevation model")
            .is_some(),
        "the disabled Next tells why"
    );
    // A model enables Next again.
    h.get_by_label(MODEL_CHECKS[1].1).click();
    h.run();
    assert!(!h
        .get_by_role_and_label(Role::Button, "Next")
        .accesskit_node()
        .is_disabled());
}

#[test]
fn next_skips_suppressed_pages() {
    let mut w = wizard(WizardPage::Elevation, |w| {
        w.draft.elevation_enabled = ElevationEnabled::only(ElevationModel::Srtm1);
    });
    assert!(w.suppressed(WizardPage::Globe));
    assert!(!w.suppressed(WizardPage::Srtm1));
    assert!(!w.suppressed(WizardPage::User));
    w.next().unwrap();
    assert_eq!(w.page, WizardPage::Srtm1);
    w.next().unwrap();
    assert_eq!(w.page, WizardPage::User);
    w.back();
    assert_eq!(w.page, WizardPage::Srtm1);
    w.back();
    assert_eq!(w.page, WizardPage::Elevation);
}

#[test]
fn cancel_returns_cancel() {
    let mut h = harness(WizardPage::Terms, egui::vec2(1366.0, 768.0), 1.0, |_| {});
    h.run();
    h.get_by_label("Cancel").click();
    h.run();
    assert_eq!(h.state().action, WizardAction::Cancel);
}

#[test]
fn finish_page_shows_runtime_text() {
    use egui::accesskit::Role;
    let mut h = harness(WizardPage::Finish, egui::vec2(1366.0, 768.0), 1.0, |_| {});
    h.run();
    assert!(h.query_by_label(FINISH_TEXT).is_some());
    // Finish replaces Next.
    assert!(h.query_by_role_and_label(Role::Button, "Next").is_none());
    let finish = h.get_by_role_and_label(Role::Button, "Finish");
    assert!(!finish.accesskit_node().is_disabled());
    finish.click();
    h.run();
    assert_eq!(h.state().action, WizardAction::Finish);
    assert_eq!(h.state().w.page, WizardPage::Finish);
}

/// AeroWizard's `NextPage` on the finish page raises `Finished` (`WizardPageContainer.cs:444-447`):
/// the public `next()` finishes there, like the Finish button, and leaves the page as it is.
#[test]
fn next_on_finish_page_finishes() {
    let mut w = wizard(WizardPage::Finish, |_| {});
    // `wp_Finish` keeps the default `AllowNext = true`
    assert!(w.allow_next());
    assert_eq!(w.next(), Ok(WizardAction::Finish));
    assert_eq!(w.page, WizardPage::Finish);
    assert!(w.status.is_empty());
    // any other page moves on and does not finish
    let mut w = wizard(WizardPage::Elevation, |_| {});
    assert_eq!(w.next(), Ok(WizardAction::None));
    assert_eq!(w.page, WizardPage::Globe);
}

/// The Designer text of reference control `name`.
fn designer_text(name: &str) -> String {
    gui_ref::load("FirstRunWizard")
        .controls
        .into_iter()
        .find(|c| c.name == name)
        .unwrap_or_else(|| panic!("{name} not in FirstRunWizard.json"))
        .text
        .unwrap_or_default()
}

/// `rb_TermsAndConditions` shows the bundled terms file (not the older Designer text) followed by
/// the AirScout-RS addendum, `richTextBox2` its Designer explanation, both traced and drawn.
#[test]
fn rich_text_boxes_show_their_texts() {
    let terms = TERMS_FILE.trim_start_matches('\u{feff}').replace('\r', "");
    assert!(terms.starts_with("+++ TERMS AND CONDITIONS +++"));
    assert_ne!(
        terms,
        designer_text("rb_TermsAndConditions"),
        "the runtime file replaces the Designer text"
    );
    // DL2ALF's terms unchanged, then the AirScout-RS addendum under its own heading (D-044).
    let addendum = PORT_TERMS_FILE.trim_end();
    assert!(addendum.starts_with("+++ AIRSCOUT-RS"), "{addendum:?}");
    let shown = format!("{terms}\n\n\n{addendum}");
    let elevation = designer_text("richTextBox2");
    assert!(elevation.starts_with("Elevation models are essential"));
    for (size, ppp) in RENDER_SETTINGS {
        let at = format!("{size:?} ppp {ppp}");
        let mut h = harness(WizardPage::Terms, size, ppp, |_| {});
        let t = settled_trace(&mut h);
        assert_eq!(entry(&t, "rb_TermsAndConditions").text, shown, "{at}");
        assert!(h.query_by_label(&shown).is_some(), "terms drawn {at}");
        assert!(
            h.query_by_label(TERMS_PORT_TEXT).is_some(),
            "port note kept {at}"
        );

        let mut h = harness(WizardPage::Elevation, size, ppp, |_| {});
        let t = settled_trace(&mut h);
        assert_eq!(entry(&t, "richTextBox2").text, elevation, "{at}");
        assert!(
            h.query_by_label(&elevation).is_some(),
            "explanation drawn {at}"
        );
    }
}

#[test]
fn finish_label_is_centred() {
    for (size, ppp) in RENDER_SETTINGS {
        let at = format!("{size:?} ppp {ppp}");
        let mut h = harness(WizardPage::Finish, size, ppp, |_| {});
        let t = settled_trace(&mut h);
        let designer = rect_of(&t, "lbl_Finish");
        let drawn = h.get_by_label(FINISH_TEXT).rect();
        assert!(inside(drawn, designer), "{drawn:?} {designer:?} {at}");
        assert!(
            (drawn.center().x - designer.center().x).abs() <= 1.0,
            "{drawn:?} {designer:?} {at}"
        );
        assert!(
            (drawn.center().y - designer.center().y).abs() <= 1.0,
            "{drawn:?} {designer:?} {at}"
        );
        assert!(drawn.height() < 271.0, "{drawn:?} {at}");
    }
}

#[test]
fn wizard_allowlist_only_deviations() {
    assert_allowlist("FirstRunWizard");
    let allow = load_allow("FirstRunWizard");
    for (name, what, id) in [
        ("tsl_Status", "text", "D-043"),
        ("lbl_Finish", "text", "D-043"),
        ("lbl_TermsAndConditions_Port", "extra", "D-044"),
        ("rb_TermsAndConditions", "text", "D-044"),
    ] {
        assert!(
            allow
                .iter()
                .any(|a| a.name == name && a.what == what && a.deviation == id),
            "{name} has no {id} {what} entry"
        );
    }
}

/// The eleven child controls of `wp_GeneralCoverage`.
const COVERAGE_CONTROLS: [&str; 11] = [
    "label17",
    "label6",
    "label3",
    "label4",
    "label1",
    "label2",
    "ud_MinLat",
    "ud_MaxLat",
    "ud_MinLon",
    "ud_MaxLon",
    "gm_Coverage",
];

/// `label17`.
const COVERAGE_INTRO: &str =
    "Select a covered area of your interest by entering lat/long values in the numeric boxes below.";

/// `label6`, its `\r\n` normalised.
const COVERAGE_CAUTION: &str = "CAUTION: Select area of interest just as large to cover a range of 1000-2000km around your qth.\nLarger areas together with SRTM3 and SRTM1 elevation data will result in extensive disk space usage!";

/// The captions of the four bound boxes and the box each labels, in Designer order of the
/// captions: `(label, caption, box)`.
const COVERAGE_BOXES: [(&str, &str, &str); 4] = [
    ("label3", "Min. Latitude (-90 ... +90):", "ud_MinLat"),
    ("label4", "Max. Latitude (-90 ... + 90):", "ud_MaxLat"),
    ("label1", "Min. Longitude (-180 ...  +180):", "ud_MinLon"),
    ("label2", "Max. Longitude (-180 ... +180):", "ud_MaxLon"),
];

/// The real wizard on `page` with the tile `store`, tracing on.
fn harness_with_store(
    page: WizardPage,
    store: Option<std::sync::Arc<as_maps::TileStore>>,
    setup: impl FnOnce(&mut WizardState),
) -> Harness<'static, Wiz> {
    let w = wizard(page, setup);
    Harness::builder()
        .with_size(egui::vec2(1366.0, 768.0))
        .with_theme(egui::Theme::Dark)
        .build_ui_state(
            move |ui, s: &mut Wiz| {
                trace::enable(ui.ctx());
                let action = s.w.show(ui, store.as_ref());
                if action != WizardAction::None {
                    s.action = action;
                }
            },
            Wiz {
                w,
                action: WizardAction::None,
            },
        )
}

#[test]
fn coverage_page_matches_designer() {
    for (size, ppp) in RENDER_SETTINGS {
        let at = format!("{size:?} ppp {ppp}");
        let t = trace_wizard_page(WizardPage::Coverage, size, ppp, |_| {});
        assert_subtree("FirstRunWizard", "wp_GeneralCoverage", None, &t);
        assert_designer_rects("FirstRunWizard", &t, &COVERAGE_CONTROLS);
        assert_eq!(entry(&t, "label17").text, COVERAGE_INTRO, "{at}");
        assert_eq!(entry(&t, "label6").text, COVERAGE_CAUTION, "{at}");
        for (label, caption, _) in COVERAGE_BOXES {
            assert_eq!(entry(&t, label).text, caption, "{at}");
        }
        let sw = rect_of(&t, "sw_FirstRun");
        let page = rect_of(&t, "wp_GeneralCoverage");
        assert_eq!(page.min - sw.min, egui::vec2(224.0, 72.0), "{at}");
        assert_eq!(page.size(), egui::vec2(586.0, 398.0), "{at}");
    }
}

#[test]
fn coverage_page_fits() {
    use egui::accesskit::Role;
    for (size, ppp) in RENDER_SETTINGS {
        let at = format!("{size:?} ppp {ppp}");
        let mut h = harness(WizardPage::Coverage, size, ppp, |_| {});
        let t = settled_trace(&mut h);
        let page = rect_of(&t, "wp_GeneralCoverage");

        // The intro on one line above the caution, the caution on two lines in its rect.
        let intro = h.get_by_label(COVERAGE_INTRO).rect();
        let caution = h.get_by_label(COVERAGE_CAUTION).rect();
        assert!(inside(intro, page), "label17 {intro:?} {at}");
        assert!(intro.height() <= ONE_LINE, "label17 wraps {intro:?} {at}");
        assert!(intro.max.y <= caution.min.y + 0.5, "label17 overlaps {at}");
        assert!(
            inside(caution, rect_of(&t, "label6")),
            "label6 {caution:?} {at}"
        );

        // Each caption on one line, below the caution, ending before its box.
        let mut boxes = Vec::new();
        for (label, caption, field) in COVERAGE_BOXES {
            let l = h.get_by_role_and_label(Role::Label, caption).rect();
            let f = h.get_by_role_and_label(Role::SpinButton, caption).rect();
            assert!(inside(l, page), "{label} {l:?} {at}");
            assert!(l.height() <= ONE_LINE, "{label} wraps {l:?} {at}");
            assert!(
                l.min.y >= caution.max.y - 0.5,
                "{label} overlaps label6 {at}"
            );
            assert!(
                l.max.x <= f.min.x + 0.5,
                "{label} {l:?} runs into {field} {f:?} {at}"
            );
            assert!(inside(f, page), "{field} {f:?} {at}");
            assert!(
                f.min.y >= caution.max.y - 0.5,
                "{field} overlaps label6 {at}"
            );
            boxes.push((field, f));
        }
        // The boxes stay clear of each other and of the map below them.
        let map = rect_of(&t, "gm_Coverage");
        assert!(inside(map, page), "gm_Coverage {map:?} {at}");
        for (i, (a, ra)) in boxes.iter().enumerate() {
            assert!(ra.max.y <= map.min.y + 0.5, "{a} overlaps the map {at}");
            for (b, rb) in &boxes[i + 1..] {
                assert!(
                    !ra.shrink(0.5).intersects(rb.shrink(0.5)),
                    "{a} overlaps {b} {at}"
                );
            }
        }
    }
}

/// Type `text` into the number box labelled `caption` and confirm it with Enter.
fn type_into(h: &mut Harness<'static, Wiz>, caption: &str, text: &str) {
    use egui::accesskit::Role;
    h.get_by_role_and_label(Role::SpinButton, caption).click();
    h.run();
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.run();
    h.get_all_by_role(Role::SpinButton)
        .find(|n| n.accesskit_node().is_focused())
        .unwrap_or_else(|| panic!("{caption} has focus"))
        .type_text(text);
    h.run();
    h.key_press(egui::Key::Enter);
    h.run();
}

#[test]
fn min_above_max_edit_is_not_stored() {
    use egui::accesskit::Role;
    let caption = COVERAGE_BOXES[0].1;
    let mut h = harness(WizardPage::Coverage, egui::vec2(1366.0, 768.0), 1.0, |w| {
        w.draft.area.min_lat = 40.0;
        w.draft.area.max_lat = 55.0;
    });
    h.run();
    type_into(&mut h, caption, "60");
    h.run();
    assert_eq!(h.state().w.draft.area.min_lat, 40.0, "min above max");
    // The box shows the draft again.
    assert_eq!(
        h.get_by_role_and_label(Role::SpinButton, caption)
            .accesskit_node()
            .numeric_value(),
        Some(40.0)
    );
    type_into(&mut h, caption, "50");
    assert_eq!(h.state().w.draft.area.min_lat, 50.0, "min below max");
    assert_eq!(h.state().w.draft.area.max_lat, 55.0);
}

#[test]
fn coverage_map_is_cache_only() {
    let mut h = harness_with_store(WizardPage::Coverage, None, |_| {});
    h.run();
    assert!(!h.state().w.area_has_tile_layer(), "no store, no layer");

    let dir = tempfile::tempdir().unwrap();
    let (store, err) = airscout::tiles::open_store(dir.path());
    assert!(err.is_none(), "{err:?}");
    let mut h = harness_with_store(WizardPage::Coverage, store, |_| {});
    h.run();
    assert!(
        h.state().w.area_has_tile_layer(),
        "the cache-only layer over the local store"
    );
}

/// Before Finish the wizard's maps stay cache-only even while the main map may download
/// (`AppState::tile_policy` with an HTTP cache): network stays off until the wizard is finished
/// (D-046). The provider every map draws with, the wizard's included, is a localhost server,
/// so the probe proves the wizard map draws that provider and a request from it would be
/// counted.
#[test]
fn wizard_maps_download_like_the_main_map() {
    // The users see the map of what they enter: the wizard maps load missing tiles over
    // HTTP like the main map (D-046).
    use gui_ref::shell::{shell, tile_server};
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();
    for (page, name) in [
        (WizardPage::Coverage, "gm_Coverage"),
        (WizardPage::Globe, "gm_GLOBE"),
        (WizardPage::User, "gm_Callsign"),
    ] {
        let server = tile_server();
        let s = Settings {
            elevation_enabled: all_models(),
            ..Settings::default()
        };
        let mut sh = shell(s.clone(), egui::vec2(1366.0, 768.0));
        let dir = airscout::tiles::tiles_cache_dir(sh.data_dir.path());
        sh.state().tile_policy.set_http_cache(Some(dir));
        sh.state()
            .tile_policy
            .set_provider_override(Some(server.provider()));
        assert!(sh.state().tile_policy.may_download());
        let mut w = WizardState::new(&s);
        w.page = page;
        // the GLOBE page would also ask for its catalogue; only the basemap counts here
        w.draft.gui.elevation_download = false;
        sh.state().wizard = Some(w);
        sh.settle();
        let probes = airscout::tiles::take_map_probes(&sh.harness.ctx);
        let own: Vec<_> = probes.iter().filter(|p| p.name == name).collect();
        assert!(
            !own.is_empty() && own.iter().all(|p| !p.cached_only && p.url == server.url),
            "{name}: {probes:?}"
        );
        let until = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while server.hits() == 0 && std::time::Instant::now() < until {
            sh.harness.step();
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(server.hits() > 0, "{name} fetched no tile");
    }
}

/// The control the focused node is: one of the four `ud_*` boxes (by its caption) or
/// `gm_Coverage` (by its rect `map`); `None` for anything else.
fn focused_coverage_control(h: &Harness<'static, Wiz>, map: egui::Rect) -> Option<&'static str> {
    use egui::accesskit::Role;
    use egui_kittest::kittest::By;
    let focused = h.query(By::new().predicate(|n| n.is_focused()))?;
    for (_, caption, field) in COVERAGE_BOXES {
        if h.get_by_role_and_label(Role::SpinButton, caption)
            .is_focused()
        {
            return Some(field);
        }
    }
    let r = focused.rect();
    ((r.min - map.min).length() < 1.0 && (r.max - map.max).length() < 1.0).then_some("gm_Coverage")
}

#[test]
fn tabbing_through_the_coverage_page_keeps_stored_values() {
    let mut h = harness(WizardPage::Coverage, egui::vec2(1366.0, 768.0), 1.0, |w| {
        w.draft.area.min_lat = 12.75;
        w.draft.area.max_lat = 95.5;
        w.draft.area.min_lon = -200.25;
        w.draft.area.max_lon = 30.5;
    });
    let map = rect_of(&settled_trace(&mut h), "gm_Coverage");
    // The controls in the order Tab first reaches them.
    let mut order: Vec<&str> = Vec::new();
    for _ in 0..16 {
        h.key_press(egui::Key::Tab);
        h.run();
        if let Some(c) = focused_coverage_control(&h, map) {
            if !order.contains(&c) {
                order.push(c);
            }
        }
    }
    // The Designer TabIndex order: gm_Coverage 0, ud_MinLon 1, ud_MaxLon 4, ud_MinLat 5,
    // ud_MaxLat 6 (FirstRunWizard.Designer.cs).
    assert_eq!(
        order,
        [
            "gm_Coverage",
            "ud_MinLon",
            "ud_MaxLon",
            "ud_MinLat",
            "ud_MaxLat"
        ],
        "Tab order"
    );
    let a = h.state().w.draft.area;
    assert_eq!(
        (a.min_lat, a.max_lat, a.min_lon, a.max_lon),
        (12.75, 95.5, -200.25, 30.5)
    );
}

#[test]
fn equal_bounds_keep_the_overlay_and_fit_the_padded_area() {
    use airscout::ui::map_geom::fit_view;
    use as_geo::latlon::GRect;
    let mut h = harness(WizardPage::Coverage, egui::vec2(1366.0, 768.0), 1.0, |w| {
        w.draft.area.min_lat = 40.0;
        w.draft.area.max_lat = 55.0;
        w.draft.area.min_lon = -10.0;
        w.draft.area.max_lon = 20.0;
    });
    h.run();
    let map = rect_of(&settled_trace(&mut h), "gm_Coverage");
    // Move the camera away so the refit after the edit is visible.
    h.state_mut().w.move_area_camera(0.0, 0.0, 5.0);
    h.run();

    // ud_MinLat to the max: equal is accepted (`ud_MinLat_ValueChanged`, `<=`).
    type_into(&mut h, COVERAGE_BOXES[0].1, "55");
    // ud_MaxLon to the min: equal again.
    type_into(&mut h, COVERAGE_BOXES[3].1, "-10");
    let a = h.state().w.draft.area;
    assert_eq!(
        (a.min_lat, a.max_lat, a.min_lon, a.max_lon),
        (55.0, 55.0, -10.0, -10.0)
    );
    // `UpdateCoverage` rebuilds the polygon and fits the one-degree padded extent
    // (FirstRunWizard.cs:237-252).
    assert_eq!(
        h.state().w.area_overlay(),
        Some((55.0, -10.0, 55.0, -10.0)),
        "the rectangle is drawn for equal bounds"
    );
    let (centre, zoom) = fit_view(
        GRect::new(54.0, -11.0, 56.0, -9.0),
        map.width(),
        map.height(),
    );
    let (cam, cam_zoom) = h.state().w.area_camera();
    let (lon, lat) = cam.expect("the camera is fitted");
    assert!(
        (lon - centre.lon).abs() < 1e-9 && (lat - centre.lat).abs() < 1e-9,
        "camera at ({lon}, {lat}), fit at ({}, {})",
        centre.lon,
        centre.lat
    );
    assert!(
        (cam_zoom - zoom).abs() < 1e-9,
        "zoom {cam_zoom}, fit {zoom}"
    );
    assert_area_painted_finite(&h, "both axes collapsed");
}

/// The magenta (`Color.Magenta`, 3 pt) area overlay is painted with finite geometry: the
/// frame's shapes are tessellated and every vertex must be finite, and at least one vertex
/// carries the overlay colour (the overlay is not lost).
fn assert_area_painted_finite(h: &Harness<'static, Wiz>, what: &str) {
    const AREA: egui::Color32 = egui::Color32::from_rgb(255, 0, 255);
    let shapes = h.output().shapes.clone();
    let prims = h.ctx.tessellate(shapes, h.ctx.pixels_per_point());
    let mut magenta = 0;
    for p in &prims {
        if let egui::epaint::Primitive::Mesh(m) = &p.primitive {
            for v in &m.vertices {
                assert!(
                    v.pos.x.is_finite() && v.pos.y.is_finite(),
                    "{what}: non-finite vertex {:?}",
                    v.pos
                );
                magenta += (v.color == AREA) as usize;
            }
        }
    }
    assert!(magenta > 0, "{what}: the magenta overlay is painted");
}

#[test]
fn collapsed_area_is_drawn_as_a_line_or_point() {
    use airscout::ui::map_geom::fit_view;
    use as_geo::latlon::GRect;
    // (what, min_lat, min_lon, max_lat, max_lon)
    let cases = [
        ("a proper rectangle", 40.0, -10.0, 55.0, 20.0),
        ("equal longitudes", 40.0, 5.0, 55.0, 5.0),
        ("equal latitudes", 50.0, -10.0, 50.0, 20.0),
        ("a point", 50.0, 5.0, 50.0, 5.0),
    ];
    for (what, min_lat, min_lon, max_lat, max_lon) in cases {
        let mut h = harness(WizardPage::Coverage, egui::vec2(1366.0, 768.0), 1.0, |w| {
            w.draft.area.min_lat = min_lat;
            w.draft.area.min_lon = min_lon;
            w.draft.area.max_lat = max_lat;
            w.draft.area.max_lon = max_lon;
        });
        let map = rect_of(&settled_trace(&mut h), "gm_Coverage");
        h.run();
        assert_eq!(
            h.state().w.area_overlay(),
            Some((min_lat, min_lon, max_lat, max_lon)),
            "{what}: the overlay is kept"
        );
        // The camera fits the one-degree padded extent (FirstRunWizard.cs:237-252).
        let (centre, zoom) = fit_view(
            GRect::new(min_lat - 1.0, min_lon - 1.0, max_lat + 1.0, max_lon + 1.0),
            map.width(),
            map.height(),
        );
        let (cam, cam_zoom) = h.state().w.area_camera();
        let (lon, lat) = cam.expect("the camera is fitted");
        assert!(
            (lon - centre.lon).abs() < 1e-9 && (lat - centre.lat).abs() < 1e-9,
            "{what}: camera at ({lon}, {lat}), fit at ({}, {})",
            centre.lon,
            centre.lat
        );
        assert!(
            (cam_zoom - zoom).abs() < 1e-9,
            "{what}: zoom {cam_zoom}, fit {zoom}"
        );
        assert_area_painted_finite(&h, what);
    }
}

/// The largest area of a tessellated triangle that touches a magenta overlay vertex.
fn largest_area_triangle(h: &Harness<'static, Wiz>) -> f32 {
    const AREA: egui::Color32 = egui::Color32::from_rgb(255, 0, 255);
    let shapes = h.output().shapes.clone();
    let prims = h.ctx.tessellate(shapes, h.ctx.pixels_per_point());
    let mut largest = 0.0_f32;
    for p in &prims {
        if let egui::epaint::Primitive::Mesh(m) = &p.primitive {
            for tri in m.indices.as_chunks::<3>().0 {
                let [a, b, c] = [0, 1, 2].map(|i| m.vertices[tri[i] as usize]);
                if [a, b, c].iter().any(|v| v.color == AREA) {
                    let (u, w) = (b.pos - a.pos, c.pos - a.pos);
                    largest = largest.max((u.x * w.y - u.y * w.x).abs() / 2.0);
                }
            }
        }
    }
    largest
}

#[test]
fn short_collapsed_area_stays_visible_zoomed_out() {
    // Equal latitudes, one degree of longitude: about 1.42 points at zoom 1.
    let mut h = harness(WizardPage::Coverage, egui::vec2(1366.0, 768.0), 1.0, |w| {
        w.draft.area.min_lat = 50.0;
        w.draft.area.max_lat = 50.0;
        w.draft.area.min_lon = 5.0;
        w.draft.area.max_lon = 6.0;
    });
    let map = rect_of(&settled_trace(&mut h), "gm_Coverage");
    // Zoom out to 1 and put the span's centre (5.5°) on a pixel centre, where epaint's
    // line-segment snapping would collapse both ends onto one point.
    let cx = map.center().x;
    let dx = (cx.floor() + 0.5 - cx) as f64;
    let px_per_deg = 512.0 / 360.0;
    h.state_mut()
        .w
        .move_area_camera(5.5 - dx / px_per_deg, 50.0, 1.0);
    h.run();
    h.run();
    assert_eq!(
        h.state().w.area_camera().1,
        1.0,
        "the preview stays zoomed out"
    );
    assert_area_painted_finite(&h, "short collapsed span");
    let area = largest_area_triangle(&h);
    assert!(
        area > 0.1,
        "the overlay has visible area, largest triangle {area}"
    );
}

#[test]
fn caution_is_red() {
    use egui::epaint::Shape;
    use egui::Color32;
    for (size, ppp) in RENDER_SETTINGS {
        let mut h = harness_in(egui::Theme::Light, WizardPage::Coverage, size, ppp, |_| {});
        h.run();
        let red = h.output().shapes.iter().any(|s| match &s.shape {
            Shape::Text(t) => {
                t.galley.job.text == COVERAGE_CAUTION
                    && t.galley.job.sections.iter().all(|sec| {
                        let c = sec.format.color;
                        if c == Color32::PLACEHOLDER {
                            t.fallback_color == Color32::RED
                        } else {
                            c == Color32::RED
                        }
                    })
            }
            _ => false,
        });
        assert!(
            red,
            "label6 is red (Designer ForeColor) at {size:?} ppp {ppp}"
        );
    }
}

/// The five model pages: `(page, model, page name, label name, label text, Designer token)`.
const MODEL_PAGES: [(WizardPage, ElevationModel, &str, &str, &str, &str); 5] = [
    (
        WizardPage::Globe,
        ElevationModel::Globe,
        "wp_GLOBE",
        "label5",
        "(G)lobal (L)and (O)ne-km (B)ase (E)levation Project",
        "GLOBE",
    ),
    (
        WizardPage::Srtm3,
        ElevationModel::Srtm3,
        "wp_SRTM3",
        "label21",
        "(S)huttle (R)adar (T)opography (M)ission 3 arcsec",
        "SRTM3",
    ),
    (
        WizardPage::Srtm1,
        ElevationModel::Srtm1,
        "wp_SRTM1",
        "label7",
        "(S)huttle (R)adar (T)opography (M)ission 1 arcsec",
        "SRTM1",
    ),
    (
        WizardPage::Aster3,
        ElevationModel::Aster3,
        "wp_ASTER3",
        "label23",
        "(A)dvanced (S)paceborne (T)hermal (E)mission and (R)eflection 3 arcsec",
        "ASTER3",
    ),
    (
        WizardPage::Aster1,
        ElevationModel::Aster1,
        "wp_ASTER1",
        "label25",
        "(A)dvanced (S)paceborne (T)hermal (E)mission and (R)eflection 1 arcsec",
        "ASTER1",
    ),
];

/// `cb_<M>_EnableCache`.
const KEEP_TILES_TEXT: &str = "Keep downloaded elevation tiles in cache";

/// The C# disk-space message (`FirstRunWizard.cs:404`) on one line (Decision 3), for
/// `available` and `needed` bytes.
fn disk_text(available: u64, needed: u64) -> String {
    format!(
        "Not enough disk space for elevation database. Available: {available} bytes. Needed: {needed}bytes. Uncheck this option or try to enlarge free space on disk."
    )
}

/// `n` synthetic GLOBE-style tile names.
fn tiles(n: usize) -> Vec<String> {
    (0..n)
        .map(|i| {
            format!(
                "JO50{}{}",
                (b'A' + (i / 24) as u8) as char,
                (b'A' + (i % 24) as u8) as char
            )
        })
        .collect()
}

#[test]
fn model_pages_match_designer() {
    for (size, ppp) in RENDER_SETTINGS {
        let at = format!("{size:?} ppp {ppp}");
        for (page, _, page_name, label, text, m) in MODEL_PAGES {
            // Download off: the status stays empty until "Show coverage".
            let t = trace_wizard_page(page, size, ppp, |w| w.draft.gui.elevation_download = false);
            assert_subtree("FirstRunWizard", page_name, None, &t);
            let cb = format!("cb_{m}_EnableCache");
            let status = format!("lbl_{m}_Status");
            let map = format!("gm_{m}");
            assert_designer_rects("FirstRunWizard", &t, &[label, &cb, &status, &map]);
            assert_eq!(entry(&t, label).text, text, "{at}");
            assert_eq!(entry(&t, &cb).text, KEEP_TILES_TEXT, "{at}");
            assert_eq!(entry(&t, &status).text, "", "empty until the click {at}");
            let r = rect_of(&t, page_name);
            let sw = rect_of(&t, "sw_FirstRun");
            assert_eq!(r.min - sw.min, egui::vec2(224.0, 72.0), "{page_name} {at}");
            assert_eq!(r.size(), egui::vec2(586.0, 398.0), "{page_name} {at}");
            // The map keeps its Designer size; the Rust-only button sits over its corner.
            let button = entry(&t, &format!("btn_{m}_ShowCoverage"));
            assert_eq!(button.path, ["sw_FirstRun", page_name], "{at}");
            let gm = rect_of(&t, &map);
            assert!(
                inside(button.rect, gm),
                "{m} button {:?} {gm:?} {at}",
                button.rect
            );
        }
    }
}

#[test]
fn model_pages_fit() {
    use egui::accesskit::Role;
    for (size, ppp) in RENDER_SETTINGS {
        let at = format!("{size:?} ppp {ppp}");
        for (page, model, page_name, label, text, m) in MODEL_PAGES {
            let long = "Creating elevation tile catalogue (please wait)...";
            let mut h = harness(page, size, ppp, |_| {});
            h.run();
            // The longest progress text, as after "Show coverage" (the entry clears it).
            h.state_mut().w.show_coverage();
            assert_eq!(h.state().w.coverage_pending, Some(model));
            assert_eq!(h.state().w.model_status, long);
            let t = settled_trace(&mut h);
            let p = rect_of(&t, page_name);
            let l = h.get_by_role_and_label(Role::Label, text).rect();
            let cb = h.get_by_label(KEEP_TILES_TEXT).rect();
            let status = h.get_by_label(long).rect();
            let map = rect_of(&t, &format!("gm_{m}"));
            let button = h.get_by_label("Show coverage").rect();
            for (what, r) in [("label", l), ("check", cb), ("status", status)] {
                assert!(inside(r, p), "{m} {what} {r:?} {at}");
                assert!(r.height() <= ONE_LINE, "{m} {what} wraps {r:?} {at}");
            }
            assert!(
                inside(l, rect_of(&t, label).with_max_x(p.max.x)),
                "{m} {at}"
            );
            assert!(
                l.max.y <= cb.min.y + 0.5,
                "{m} label overlaps the check {at}"
            );
            assert!(
                cb.max.y <= status.min.y + 0.5,
                "{m} check overlaps the status {at}"
            );
            assert!(
                status.max.y <= map.min.y + 0.5,
                "{m} status overlaps the map {at}"
            );
            assert!(inside(map, p), "{m} map {map:?} {at}");
            assert!(inside(button, map), "{m} button {button:?} {at}");
        }
    }
}

/// The model pages lay out their controls in Designer TabIndex order: the map (with the
/// Rust-only button after it) first, then the check box.
#[test]
fn model_page_tab_order() {
    use egui::accesskit::Role;
    use egui_kittest::kittest::By;
    let mut h = harness(WizardPage::Srtm1, egui::vec2(1366.0, 768.0), 1.0, |_| {});
    let t = settled_trace(&mut h);
    let map = rect_of(&t, "gm_SRTM1");
    let mut order: Vec<&str> = Vec::new();
    for _ in 0..12 {
        h.key_press(egui::Key::Tab);
        h.run();
        let Some(f) = h.query(By::new().predicate(|n| n.is_focused())) else {
            continue;
        };
        let r = f.rect();
        let name = if (r.min - map.min).length() < 1.0 && (r.max - map.max).length() < 1.0 {
            "gm_SRTM1"
        } else if h
            .get_by_role_and_label(Role::Button, "Show coverage")
            .is_focused()
        {
            "btn_SRTM1_ShowCoverage"
        } else if h.get_by_label(KEEP_TILES_TEXT).is_focused() {
            "cb_SRTM1_EnableCache"
        } else {
            continue;
        };
        if !order.contains(&name) {
            order.push(name);
        }
    }
    assert_eq!(
        order,
        ["gm_SRTM1", "btn_SRTM1_ShowCoverage", "cb_SRTM1_EnableCache"],
        "Tab order"
    );
}

#[test]
fn model_page_entry_loads_the_catalogue_while_download_is_on() {
    // On by default: entering a model page asks for its catalogue at once, as the C# does on
    // page Enter (D-047).
    let mut w = wizard(WizardPage::Elevation, |_| {});
    w.next().unwrap();
    let mut h = Harness::builder()
        .with_size(egui::vec2(1366.0, 768.0))
        .build_ui_state(
            |ui, w: &mut WizardState| {
                let _ = w.show(ui, None);
            },
            w,
        );
    for (page, model, ..) in MODEL_PAGES {
        h.run();
        assert_eq!(h.state().page, page);
        match h.state_mut().take_view_request() {
            Some(airscout::ui::options::ViewRequest::Coverage { model: m, .. }) => {
                assert_eq!(m, model, "{page:?}")
            }
            other => panic!("{page:?}: {other:?}"),
        }
        assert_eq!(h.state().coverage_pending, Some(model));
        h.state_mut().next().unwrap();
    }
    assert_eq!(h.state().page, WizardPage::User);
}

#[test]
fn model_page_entry_is_local() {
    // Download off, no tile store: entering and leaving every model page asks for nothing.
    let mut w = wizard(WizardPage::Elevation, |w| {
        w.draft.gui.elevation_download = false
    });
    let mut h = Harness::builder()
        .with_size(egui::vec2(1366.0, 768.0))
        .build_ui_state(
            |ui, w: &mut WizardState| {
                let _ = w.show(ui, None);
            },
            {
                w.next().unwrap();
                w
            },
        );
    for (page, ..) in MODEL_PAGES {
        h.run();
        assert_eq!(h.state().page, page);
        assert!(h.state_mut().take_view_request().is_none(), "{page:?}");
        assert!(!h.state().coverage_has_tile_layer(), "{page:?}");
        assert_eq!(h.state().coverage_tile_count(), 0);
        assert!(h.state().model_status.is_empty());
        h.state_mut().next().unwrap();
        assert!(h.state_mut().take_view_request().is_none(), "{page:?} left");
    }
    assert_eq!(h.state().page, WizardPage::User);
}

#[test]
fn show_coverage_requests_once_and_leave_cancels() {
    use airscout::ui::options::ViewRequest;
    let mut h = harness(WizardPage::Srtm3, egui::vec2(1366.0, 768.0), 1.0, |w| {
        w.draft.gui.elevation_download = false
    });
    h.run();
    h.get_by_label("Show coverage").click();
    h.run();
    let s = Settings::default();
    match h.state_mut().w.take_view_request() {
        Some(ViewRequest::Coverage {
            model,
            base_url,
            area,
        }) => {
            assert_eq!(model, ElevationModel::Srtm3);
            assert_eq!(base_url, s.gui.elevation_base_url);
            let a = s.area;
            assert_eq!(
                (area.min_lat, area.min_lon, area.max_lat, area.max_lon),
                (a.min_lat, a.min_lon, a.max_lat, a.max_lon)
            );
        }
        other => panic!("{other:?}"),
    }
    assert!(h.state_mut().w.take_view_request().is_none(), "once");
    assert_eq!(h.state().w.coverage_pending, Some(ElevationModel::Srtm3));
    assert_eq!(
        h.state().w.model_status,
        "Creating elevation tile catalogue (please wait)..."
    );
    // A second press while it loads starts nothing (the C# `IsBusy`).
    h.get_by_label("Show coverage").click();
    h.run();
    assert!(h.state_mut().w.take_view_request().is_none());

    // Next leaves the page: the catalogue is cancelled and the status cleared.
    h.state_mut().w.next().unwrap();
    assert_eq!(
        h.state_mut().w.take_view_request(),
        Some(ViewRequest::CancelCoverage)
    );
    assert_eq!(h.state().w.coverage_pending, None);
    assert!(h.state().w.model_status.is_empty());
    // Leaving without a pending catalogue cancels nothing.
    h.state_mut().w.back();
    h.run();
    h.state_mut().w.back();
    assert!(h.state_mut().w.take_view_request().is_none());
}

#[test]
fn coverage_answer_draws_tiles_and_status() {
    let mut w = wizard(WizardPage::Srtm3, |_| {});
    w.show_coverage();
    let _ = w.take_view_request();
    w.set_coverage(ElevationModel::Srtm3, &tiles(2), &tiles(3), None);
    assert_eq!(w.coverage_tile_count(), 5);
    assert_eq!(
        w.model_status,
        "2 tile(s) found, 3 more tile(s) available and missing."
    );
    assert_eq!(w.coverage_pending, None);
    assert!(w.allow_next());
    // A failed job shows its error in the label (D-043, D-047).
    w.show_coverage();
    w.coverage_failed(ElevationModel::Srtm3, "request failed");
    assert_eq!(w.model_status, "error: request failed");
    assert_eq!(w.coverage_pending, None);
}

#[test]
fn late_reply_for_other_model_is_dropped() {
    // Download off: entering a page asks for nothing on its own.
    let mut w = wizard(WizardPage::Srtm3, |w| {
        w.draft.gui.elevation_download = false
    });
    w.show_coverage();
    w.back();
    assert_eq!(w.page, WizardPage::Globe);
    w.set_coverage(ElevationModel::Srtm3, &tiles(2), &tiles(3), Some(1));
    assert_eq!(w.coverage_tile_count(), 0);
    assert!(w.model_status.is_empty());
    assert_eq!(w.space_blocked, None);
    w.coverage_progress(ElevationModel::Srtm3, "SRTM3: Processing tiles...");
    w.coverage_failed(ElevationModel::Srtm3, "request failed");
    assert!(w.model_status.is_empty());
    // A reply for another model than the one asked for is dropped too.
    w.show_coverage();
    w.set_coverage(ElevationModel::Srtm1, &tiles(2), &[], None);
    assert_eq!(w.coverage_tile_count(), 0);
    assert_eq!(w.coverage_pending, Some(ElevationModel::Globe));
}

#[test]
fn low_disk_space_blocks_next() {
    use egui::accesskit::Role;
    let mut h = harness(WizardPage::Srtm3, egui::vec2(1366.0, 768.0), 1.0, |_| {});
    h.run();
    h.get_by_label("Show coverage").click();
    h.run();
    h.state_mut()
        .w
        .set_coverage(ElevationModel::Srtm3, &[], &tiles(10), Some(1000));
    h.run();
    let text = disk_text(1000, 150_000);
    assert_eq!(h.state().w.space_blocked, Some(ElevationModel::Srtm3));
    assert_eq!(h.state().w.status, text);
    assert!(!h.state().w.allow_next());
    assert!(h
        .get_by_role_and_label(Role::Button, "Next")
        .accesskit_node()
        .is_disabled());
    assert_eq!(h.state_mut().w.next(), Err(text.clone()));
    assert_eq!(h.state().w.page, WizardPage::Srtm3);
    // Back and in again: the check waits for the next catalogue.
    h.state_mut().w.back();
    h.state_mut().w.next().unwrap();
    assert_eq!(h.state().w.space_blocked, None);
    assert!(h.state().w.allow_next());
}

#[test]
fn sufficient_retry_clears_the_disk_warning() {
    let mut w = wizard(WizardPage::Srtm3, |_| {});
    w.show_coverage();
    w.set_coverage(ElevationModel::Srtm3, &[], &tiles(10), Some(1000));
    assert_eq!(w.status, disk_text(1000, 150_000));
    assert!(!w.allow_next());
    // A second catalogue with enough free space lifts the block and drops the old refusal.
    w.show_coverage();
    w.set_coverage(ElevationModel::Srtm3, &[], &tiles(10), Some(150_000));
    assert_eq!(w.space_blocked, None);
    assert!(w.allow_next());
    assert!(w.status.is_empty(), "stale: {:?}", w.status);
}

#[test]
fn equal_bounds_reach_a_model_page_and_show_its_coverage() {
    use airscout::ui::options::ViewRequest;
    use egui::accesskit::Role;
    // (what, min_lat, min_lon, max_lat, max_lon); the C# boxes accept `min == max`
    // (FirstRunWizard.cs:258-290) and the model pages draw and fit any stored area (:471-492).
    let cases = [
        ("equal longitudes", 40.0, 5.0, 55.0, 5.0),
        ("equal latitudes", 50.0, -10.0, 50.0, 20.0),
        ("a point", 50.0, 5.0, 50.0, 5.0),
    ];
    for (what, min_lat, min_lon, max_lat, max_lon) in cases {
        let mut h = harness(WizardPage::Coverage, egui::vec2(1366.0, 768.0), 1.0, |w| {
            w.draft.area.min_lat = min_lat;
            w.draft.area.min_lon = min_lon;
            w.draft.area.max_lat = max_lat;
            w.draft.area.max_lon = max_lon;
        });
        h.run();
        let next = h.get_by_role_and_label(Role::Button, "Next");
        assert!(
            !next.accesskit_node().is_disabled(),
            "{what}: Coverage Next"
        );
        next.click();
        h.run();
        assert_eq!(h.state().w.page, WizardPage::Elevation, "{what}");
        h.get_by_role_and_label(Role::Button, "Next").click();
        h.run();
        assert_eq!(h.state().w.page, WizardPage::Globe, "{what}");
        h.run();
        assert_area_painted_finite(&h, what);

        h.get_by_label("Show coverage").click();
        h.run();
        match h.state_mut().w.take_view_request() {
            Some(ViewRequest::Coverage { model, area, .. }) => {
                assert_eq!(model, ElevationModel::Globe, "{what}");
                assert_eq!(
                    (area.min_lat, area.min_lon, area.max_lat, area.max_lon),
                    (min_lat, min_lon, max_lat, max_lon),
                    "{what}"
                );
            }
            other => panic!("{what}: {other:?}"),
        }
        h.state_mut()
            .w
            .set_coverage(ElevationModel::Globe, &tiles(1), &[], None);
        h.run();
        assert_eq!(h.state().w.coverage_tile_count(), 1, "{what}");
        assert_area_painted_finite(&h, what);
    }
}

/// Magenta overlay vertices of the last frame as `(inside, outside)` of `rect`
/// grown by the 3 pt stroke.
fn magenta_inside(h: &Harness<'static, Wiz>, rect: egui::Rect) -> (usize, usize) {
    const AREA: egui::Color32 = egui::Color32::from_rgb(255, 0, 255);
    let shapes = h.output().shapes.clone();
    let prims = h.ctx.tessellate(shapes, h.ctx.pixels_per_point());
    let grown = rect.expand(3.0);
    let (mut inside, mut outside) = (0, 0);
    for p in &prims {
        if let egui::epaint::Primitive::Mesh(m) = &p.primitive {
            for v in m.vertices.iter().filter(|v| v.color == AREA) {
                if grown.contains(v.pos) {
                    inside += 1;
                } else {
                    outside += 1;
                }
            }
        }
    }
    (inside, outside)
}

/// Polar areas, beyond the Web Mercator limit (85.05°) the camera fit clamps to.
/// (what, min_lat, min_lon, max_lat, max_lon)
const POLAR_AREAS: [(&str, f64, f64, f64, f64); 2] = [
    ("an area spanning 80..89°N", 80.0, 0.0, 89.0, 10.0),
    ("a point at 86°N", 86.0, 5.0, 86.0, 5.0),
];

#[test]
fn polar_area_stays_visible_on_the_coverage_map() {
    for (what, min_lat, min_lon, max_lat, max_lon) in POLAR_AREAS {
        let mut h = harness(WizardPage::Coverage, egui::vec2(1366.0, 768.0), 1.0, |w| {
            w.draft.area.min_lat = min_lat;
            w.draft.area.min_lon = min_lon;
            w.draft.area.max_lat = max_lat;
            w.draft.area.max_lon = max_lon;
        });
        let map = rect_of(&settled_trace(&mut h), "gm_Coverage");
        h.run();
        let (inside, outside) = magenta_inside(&h, map);
        assert!(
            inside > 0 && outside == 0,
            "{what}: the overlay is inside gm_Coverage {map:?}: {inside} in, {outside} out"
        );
        assert_area_painted_finite(&h, what);
    }
}

#[test]
fn polar_area_stays_visible_on_the_model_map() {
    for (what, min_lat, min_lon, max_lat, max_lon) in POLAR_AREAS {
        let mut h = harness(WizardPage::Globe, egui::vec2(1366.0, 768.0), 1.0, |w| {
            w.draft.area.min_lat = min_lat;
            w.draft.area.min_lon = min_lon;
            w.draft.area.max_lat = max_lat;
            w.draft.area.max_lon = max_lon;
        });
        let map = rect_of(&settled_trace(&mut h), "gm_GLOBE");
        h.run();
        let (inside, outside) = magenta_inside(&h, map);
        assert!(
            inside > 0 && outside == 0,
            "{what}: the overlay is inside gm_GLOBE {map:?}: {inside} in, {outside} out"
        );
        assert_area_painted_finite(&h, what);
    }
}

#[test]
fn unknown_space_allows_next() {
    for free in [None, Some(0)] {
        let mut w = wizard(WizardPage::Srtm1, |_| {});
        w.show_coverage();
        w.set_coverage(ElevationModel::Srtm1, &[], &tiles(10), free);
        assert_eq!(w.space_blocked, None, "{free:?}");
        assert!(w.allow_next(), "{free:?}");
        assert!(w.status.is_empty(), "{free:?}");
    }
    // Enough space passes too.
    let mut w = wizard(WizardPage::Globe, |_| {});
    w.show_coverage();
    w.set_coverage(ElevationModel::Globe, &[], &tiles(10), Some(3750));
    assert!(w.allow_next());
    let mut w = wizard(WizardPage::Globe, |_| {});
    w.show_coverage();
    w.set_coverage(ElevationModel::Globe, &[], &tiles(10), Some(3749));
    assert!(!w.allow_next());
}

#[test]
fn keep_tiles_box_flips_only_its_model() {
    let w = wizard(WizardPage::Srtm1, |_| {});
    let k = w.draft.elevation_keep_tiles;
    assert_eq!(
        (k.globe, k.srtm3, k.srtm1, k.aster3, k.aster1),
        (true, false, false, false, false),
        "Rust defaults"
    );
    for (page, model, ..) in MODEL_PAGES {
        let mut h = harness(page, egui::vec2(1366.0, 768.0), 1.0, |_| {});
        h.run();
        h.get_by_label(KEEP_TILES_TEXT).click();
        h.run();
        let after = h.state().w.draft.elevation_keep_tiles;
        for m in ElevationModel::ALL {
            if m == ElevationModel::None {
                continue;
            }
            assert_eq!(
                after.is_enabled(m),
                k.is_enabled(m) != (m == model),
                "{page:?} flips only {model:?}, {m:?}"
            );
        }
    }
}

#[test]
fn progress_maps_to_csharp_texts() {
    let mut w = wizard(WizardPage::Srtm3, |_| {});
    w.show_coverage();
    w.coverage_progress(
        ElevationModel::Srtm3,
        "SRTM3: Creating elevation tile catalogue...",
    );
    assert_eq!(
        w.model_status,
        "Creating elevation tile catalogue (please wait)..."
    );
    w.coverage_progress(ElevationModel::Srtm3, "SRTM3: Processing tiles...");
    assert_eq!(w.model_status, "Processing tiles...");
    w.coverage_progress(ElevationModel::Srtm3, "SRTM3: something else");
    assert_eq!(
        w.model_status, "Processing tiles...",
        "other texts are ignored"
    );
    // For another model: ignored.
    w.coverage_progress(
        ElevationModel::Globe,
        "GLOBE: Creating elevation tile catalogue...",
    );
    assert_eq!(w.model_status, "Processing tiles...");
}

#[test]
fn model_page_allowlist() {
    let allow = load_allow("FirstRunWizard");
    for (.., m) in MODEL_PAGES {
        // The button is the catalogue-on-click deviation; the status text is a runtime text.
        for (name, what, deviation) in [
            (format!("btn_{m}_ShowCoverage"), "extra", "D-047"),
            (format!("lbl_{m}_Status"), "text", "D-043"),
        ] {
            assert!(
                allow
                    .iter()
                    .any(|a| a.name == name && a.what == what && a.deviation == deviation),
                "{name} has no {deviation} {what} entry"
            );
        }
    }
}

// --- wp_UserDetails ---

/// The drawn child controls of `wp_UserDetails` (`label12` is an empty zero-width Designer stub
/// and is not drawn).
const USER_CONTROLS: [&str; 15] = [
    "label19",
    "label8",
    "tb_Callsign",
    "label11",
    "tb_Locator",
    "btn_QRZ",
    "label9",
    "tb_Latitude",
    "label10",
    "tb_Longitude",
    "gm_Callsign",
    "label18",
    "btn_Zoom_In",
    "tb_Zoom",
    "btn_Zoom_Out",
];

/// `label19` (`FirstRunWizard.resx`, `\r\n` normalised).
const USER_INTRO: &str = "Update your user details here. Exact lat/long values are essential for calculation of the radio horizon.\nStart with entering a valid callsign into the callsign box.\nUse the lat/lon textboxes for numeric input or enter a valid Maidenhead Locator.\nDrag the needle on the map for exact location. Use mouse wheel to zoom in and out.";

/// The caption of each user field and the field it labels.
const USER_FIELDS: [(&str, &str, &str); 4] = [
    ("label8", "Callsign:", "tb_Callsign"),
    ("label11", "Locator:", "tb_Locator"),
    ("label9", "Latitude:", "tb_Latitude"),
    ("label10", "Longitude:", "tb_Longitude"),
];

#[test]
fn user_page_runtime_texts_are_recorded() {
    let allow = load_allow("FirstRunWizard");
    // The zoom readout and the needle tooltip are runtime texts, recorded as the plan's
    // runtime-text rule asks; neither differs from the C#.
    for name in ["tb_Zoom", "gm_Callsign"] {
        assert!(
            allow
                .iter()
                .any(|a| a.name == name && a.what == "text" && a.deviation == "D-048"),
            "{name} has no D-048 text entry"
        );
    }
}

/// The centre of `loc` as `(lat, lon)`.
fn loc_centre(loc: &str) -> (f64, f64) {
    as_geo::maidenhead::lat_lon_from_loc(loc, as_geo::maidenhead::PositionInRectangle::MiddleMiddle)
        .unwrap()
}

/// TE1ST in the middle of JO50AA.
fn user_setup(w: &mut WizardState) {
    w.draft.my_call = "TE1ST".into();
    (w.draft.my_lat, w.draft.my_lon) = loc_centre("JO50AA");
}

/// The real wizard on the User page at 1366×768, TE1ST in JO50AA, then `setup`.
fn user_harness(setup: impl FnOnce(&mut WizardState)) -> Harness<'static, Wiz> {
    harness(WizardPage::User, egui::vec2(1366.0, 768.0), 1.0, |w| {
        user_setup(w);
        setup(w);
    })
}

/// The locator box text of My station.
fn loc_text(h: &Harness<'static, Wiz>) -> String {
    h.state()
        .w
        .user
        .edit(airscout::ui::options::stations::Who::My)
        .loc
        .clone()
}

/// Replace the text of the text box labelled `caption` with `text`.
fn type_text_into(h: &mut Harness<'static, Wiz>, caption: &str, text: &str) {
    use egui::accesskit::Role;
    h.get_by_role_and_label(Role::TextInput, caption).click();
    h.run();
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.run();
    h.get_by_role_and_label(Role::TextInput, caption)
        .type_text(text);
    h.run();
}

/// The text `tb_Zoom` shows.
fn zoom_text(h: &Harness<'static, Wiz>) -> String {
    use egui::accesskit::Role;
    h.get_by_role_and_label(Role::TextInput, "Map Zoom:")
        .value()
        .unwrap_or_default()
}

fn click_button(h: &mut Harness<'static, Wiz>, text: &str) {
    use egui::accesskit::Role;
    h.get_by_role_and_label(Role::Button, text).click();
    h.run();
}

#[test]
fn user_page_matches_designer() {
    for (size, ppp) in RENDER_SETTINGS {
        let at = format!("{size:?} ppp {ppp}");
        let t = trace_wizard_page(WizardPage::User, size, ppp, user_setup);
        assert_subtree("FirstRunWizard", "wp_UserDetails", None, &t);
        assert_designer_rects("FirstRunWizard", &t, &USER_CONTROLS);
        assert_eq!(entry(&t, "label19").text, USER_INTRO, "{at}");
        // `gm_Callsign_OnMapZoomChanged`: `tb_Zoom.Text = gm_Callsign.Zoom.ToString()`.
        assert_eq!(entry(&t, "tb_Zoom").text, "12", "{at}");
        for (name, text) in [
            ("label8", "Callsign:"),
            ("label11", "Locator:"),
            ("label9", "Latitude:"),
            ("label10", "Longitude:"),
            ("label18", "Map Zoom:"),
            ("btn_Zoom_In", "+"),
            ("btn_Zoom_Out", "-"),
            ("btn_QRZ", "QRZ lookup"),
        ] {
            assert_eq!(entry(&t, name).text, text, "{name} {at}");
        }
        assert!(
            !t.iter().any(|e| e.name == "label12"),
            "the empty stub is not drawn {at}"
        );
        let sw = rect_of(&t, "sw_FirstRun");
        let page = rect_of(&t, "wp_UserDetails");
        assert_eq!(page.min - sw.min, egui::vec2(224.0, 72.0), "{at}");
        assert_eq!(page.size(), egui::vec2(586.0, 398.0), "{at}");
    }
}

#[test]
fn user_page_fits() {
    use egui::accesskit::Role;
    for (size, ppp) in RENDER_SETTINGS {
        let at = format!("{size:?} ppp {ppp}");
        let mut h = harness(WizardPage::User, size, ppp, user_setup);
        let t = settled_trace(&mut h);
        let page = rect_of(&t, "wp_UserDetails");
        let map = rect_of(&t, "gm_Callsign");
        assert!(inside(map, page), "gm_Callsign {map:?} {at}");

        // The intro inside the page, above the map and the fields.
        let intro = h.get_by_label(USER_INTRO).rect();
        assert!(inside(intro, page), "label19 {intro:?} {at}");
        assert!(
            intro.max.y <= map.min.y + 0.5,
            "label19 overlaps the map {at}"
        );

        // Each caption on one line, right of the map, ending before its field; the fields
        // inside the page, clear of each other.
        let mut above = intro;
        for (label, caption, field) in USER_FIELDS {
            let l = h.get_by_role_and_label(Role::Label, caption).rect();
            let role = if field == "tb_Callsign" || field == "tb_Locator" {
                Role::TextInput
            } else {
                Role::SpinButton
            };
            let f = h.get_by_role_and_label(role, caption).rect();
            assert!(inside(l, page), "{label} {l:?} {at}");
            assert!(l.height() <= ONE_LINE, "{label} wraps {l:?} {at}");
            assert!(l.min.x >= map.max.x, "{label} overlaps the map {at}");
            assert!(l.max.x <= f.min.x + 0.5, "{label} runs into {field} {at}");
            assert!(inside(f, page), "{field} {f:?} {at}");
            assert!(
                f.min.y >= above.max.y - 0.5,
                "{field} overlaps {above:?} {at}"
            );
            above = f;
        }

        // `btn_QRZ` below the fields, right of the map, its text on one line inside it.
        let qrz = h.get_by_role_and_label(Role::Button, "QRZ lookup").rect();
        assert!(inside(qrz, page), "btn_QRZ {qrz:?} {at}");
        assert!(qrz.min.x >= map.max.x, "btn_QRZ overlaps the map {at}");
        assert!(
            qrz.min.y >= above.max.y - 0.5,
            "btn_QRZ overlaps {above:?} {at}"
        );
        let text = qrz_text_size(&h);
        let pad = h.ctx.global_style().spacing.button_padding;
        assert!(
            text.x + 2.0 * pad.x <= qrz.width() + 0.5 && text.y <= qrz.height(),
            "btn_QRZ text {text:?} does not fit {qrz:?} {at}"
        );
        above = qrz;

        // The zoom row: the caption on one line before "+", then "+", the readout and "-",
        // clear of each other, inside the page and right of the map.
        let caption = h.get_by_role_and_label(Role::Label, "Map Zoom:").rect();
        let plus = h.get_by_role_and_label(Role::Button, "+").rect();
        let readout = h.get_by_role_and_label(Role::TextInput, "Map Zoom:").rect();
        let minus = h.get_by_role_and_label(Role::Button, "-").rect();
        assert!(
            caption.height() <= ONE_LINE,
            "label18 wraps {caption:?} {at}"
        );
        assert!(caption.min.x >= map.max.x, "label18 overlaps the map {at}");
        let row = [
            ("label18", caption),
            ("btn_Zoom_In", plus),
            ("tb_Zoom", readout),
            ("btn_Zoom_Out", minus),
        ];
        for (i, (a, ra)) in row.iter().enumerate() {
            assert!(inside(*ra, page), "{a} {ra:?} {at}");
            assert!(
                ra.min.y >= above.max.y - 0.5,
                "{a} overlaps the fields {at}"
            );
            if let Some((b, rb)) = row.get(i + 1) {
                assert!(
                    ra.max.x <= rb.min.x + 0.5,
                    "{a} {ra:?} runs into {b} {rb:?} {at}"
                );
            }
        }
    }
}

/// The user control the focused node is, by its caption or (for `gm_Callsign`) by its rect.
fn focused_user_control(h: &Harness<'static, Wiz>, map: egui::Rect) -> Option<&'static str> {
    use egui::accesskit::Role;
    use egui_kittest::kittest::By;
    let focused = h.query(By::new().predicate(|n| n.is_focused()))?;
    for (role, caption, name) in [
        (Role::TextInput, "Callsign:", "tb_Callsign"),
        (Role::SpinButton, "Latitude:", "tb_Latitude"),
        (Role::SpinButton, "Longitude:", "tb_Longitude"),
        (Role::TextInput, "Locator:", "tb_Locator"),
        (Role::Button, "QRZ lookup", "btn_QRZ"),
        (Role::Button, "+", "btn_Zoom_In"),
        (Role::Button, "-", "btn_Zoom_Out"),
        (Role::TextInput, "Map Zoom:", "tb_Zoom"),
    ] {
        if h.get_by_role_and_label(role, caption).is_focused() {
            return Some(name);
        }
    }
    let r = focused.rect();
    ((r.min - map.min).length() < 1.0 && (r.max - map.max).length() < 1.0).then_some("gm_Callsign")
}

/// The size of the `btn_QRZ` text in the button font, unwrapped.
fn qrz_text_size(h: &Harness<'static, Wiz>) -> egui::Vec2 {
    let font = egui::TextStyle::Button.resolve(&h.ctx.global_style());
    h.ctx
        .fonts_mut(|f| f.layout_no_wrap("QRZ lookup".into(), font, egui::Color32::BLACK))
        .size()
}

#[test]
fn qrz_button_at_designer_rect() {
    use egui::accesskit::Role;
    for (size, ppp) in RENDER_SETTINGS {
        let at = format!("{size:?} ppp {ppp}");
        let mut h = harness(WizardPage::User, size, ppp, user_setup);
        let t = settled_trace(&mut h);
        // `btn_QRZ`: (458, 216), 107×26 (`FirstRunWizard.Designer.cs:895-897`).
        let page = rect_of(&t, "wp_UserDetails");
        let qrz = rect_of(&t, "btn_QRZ");
        assert_eq!(qrz.min - page.min, egui::vec2(458.0, 216.0), "{at}");
        assert_eq!(qrz.size(), egui::vec2(107.0, 26.0), "{at}");
        assert_eq!(entry(&t, "btn_QRZ").text, "QRZ lookup", "{at}");
        let node = h.get_by_role_and_label(Role::Button, "QRZ lookup");
        assert!(!node.accesskit_node().is_disabled(), "TE1ST is valid {at}");
        assert!((node.rect().min - qrz.min).length() < 1.0, "{at}");
    }
    // The page draws no QRZ request by itself and the allowlist has no entry for it.
    let allow = load_allow("FirstRunWizard");
    assert!(
        !allow.iter().any(|a| a.name == "btn_QRZ"),
        "btn_QRZ is drawn"
    );
}

#[test]
fn qrz_click_asks_the_app_once() {
    use egui::accesskit::Role;
    let mut h = user_harness(|_| {});
    h.run();
    assert!(
        !h.state_mut().w.take_qrz_request(),
        "nothing before the click"
    );
    h.get_by_role_and_label(Role::Button, "QRZ lookup").click();
    h.run();
    assert!(h.state_mut().w.take_qrz_request());
    assert!(!h.state_mut().w.take_qrz_request(), "taken once");
}

#[test]
fn tabbing_through_the_user_page_keeps_stored_values() {
    let mut h = user_harness(|w| {
        w.draft.my_lat = 50.123_456_789_012;
        w.draft.my_lon = 181.25;
    });
    let map = rect_of(&settled_trace(&mut h), "gm_Callsign");
    let mut order: Vec<&str> = Vec::new();
    for _ in 0..24 {
        h.key_press(egui::Key::Tab);
        h.run();
        if let Some(c) = focused_user_control(&h, map) {
            if !order.contains(&c) {
                order.push(c);
            }
        }
    }
    // The Designer TabIndex order: gm_Callsign 0, tb_Callsign 1, tb_Latitude 2,
    // tb_Longitude 3, tb_Locator 4, btn_QRZ 17, btn_Zoom_In 24, btn_Zoom_Out 25, tb_Zoom 26.
    assert_eq!(
        order,
        [
            "gm_Callsign",
            "tb_Callsign",
            "tb_Latitude",
            "tb_Longitude",
            "tb_Locator",
            "btn_QRZ",
            "btn_Zoom_In",
            "btn_Zoom_Out",
            "tb_Zoom"
        ],
        "Tab order"
    );
    let d = &h.state().w.draft;
    assert_eq!(
        (d.my_call.as_str(), d.my_lat, d.my_lon),
        ("TE1ST", 50.123_456_789_012, 181.25)
    );
}

#[test]
fn call_lookup_fills_position() {
    let mut h = user_harness(|w| w.draft.my_call = String::new());
    h.run();
    type_text_into(&mut h, "Callsign:", "te1st");
    assert_eq!(
        h.state().w.draft.my_call,
        "TE1ST",
        "typed text is upper-cased"
    );
    let call = h.state_mut().w.take_call_lookup();
    assert_eq!(call.as_deref(), Some("TE1ST"));
    assert_eq!(h.state_mut().w.take_call_lookup(), None, "taken once");
    let (lat, lon) = loc_centre("JO60AA");
    h.state_mut()
        .w
        .apply_call_lookup("TE1ST", Some(as_geo::latlon::GPoint::new(lat, lon)));
    h.run();
    let d = &h.state().w.draft;
    assert_eq!((d.my_lat, d.my_lon), (lat, lon));
    assert_eq!(loc_text(&h), "JO60AA");
    use egui::accesskit::Role;
    let shown = h
        .get_by_role_and_label(Role::SpinButton, "Latitude:")
        .accesskit_node()
        .numeric_value()
        .unwrap();
    assert!((shown - lat).abs() < 1e-8, "{shown}");
    assert!(h.state().w.allow_next());
}

#[test]
fn unknown_call_clears_position() {
    let mut h = user_harness(|w| w.draft.my_call = String::new());
    h.run();
    type_text_into(&mut h, "Callsign:", "te2st");
    let call = h.state_mut().w.take_call_lookup().unwrap();
    assert_eq!(call, "TE2ST");
    h.state_mut().w.apply_call_lookup(&call, None);
    h.run();
    let d = &h.state().w.draft;
    assert!(d.my_lat.is_nan() && d.my_lon.is_nan());
    assert_eq!(loc_text(&h), "");
    assert!(!h.state().w.allow_next());
    assert_eq!(
        h.state_mut().w.next().unwrap_err(),
        "The locator is not valid (e.g. JO50AA)"
    );
}

#[test]
fn locator_edit_moves_position() {
    let mut h = user_harness(|_| {});
    h.run();
    type_text_into(&mut h, "Locator:", "JO60AA");
    let d = &h.state().w.draft;
    assert_eq!((d.my_lat, d.my_lon), loc_centre("JO60AA"));
    assert_eq!(loc_text(&h), "JO60AA");
    type_text_into(&mut h, "Locator:", "JO6");
    let d = &h.state().w.draft;
    assert!(d.my_lat.is_nan() && d.my_lon.is_nan());
    assert_eq!(loc_text(&h), "JO6", "the typed text stays");
}

#[test]
fn position_edit_updates_locator() {
    use egui::accesskit::Role;
    let mut h = user_harness(|_| {});
    h.run();
    type_into(&mut h, "Latitude:", "48");
    type_into(&mut h, "Longitude:", "11");
    let d = &h.state().w.draft;
    assert_eq!((d.my_lat, d.my_lon), (48.0, 11.0));
    assert!(loc_text(&h).starts_with("JN58"), "{}", loc_text(&h));
    let shown = h
        .get_by_role_and_label(Role::TextInput, "Locator:")
        .value()
        .unwrap_or_default();
    assert_eq!(shown, loc_text(&h));
}

/// Drag the needle of `h` (drawn at the map centre) by `by`; returns the position and the
/// camera before and after.
#[allow(clippy::type_complexity)]
fn drag_needle(
    h: &mut Harness<'static, Wiz>,
    by: egui::Vec2,
) -> (
    (f64, f64),
    (f64, f64),
    (Option<(f64, f64)>, f64),
    (Option<(f64, f64)>, f64),
) {
    let map = rect_of(&settled_trace(h), "gm_Callsign");
    let before = (h.state().w.draft.my_lat, h.state().w.draft.my_lon);
    let camera = h.state().w.user_camera();
    // The needle stands on the position, its head above it.
    let grab = map.center() - egui::vec2(0.0, 10.0);
    h.drag_at(grab);
    h.step();
    h.hover_at(grab + by * 0.5);
    h.step();
    h.hover_at(grab + by);
    h.step();
    h.drop_at(grab + by);
    h.run();
    let after = (h.state().w.draft.my_lat, h.state().w.draft.my_lon);
    (before, after, camera, h.state().w.user_camera())
}

#[test]
fn needle_needs_valid_call() {
    let mut h = user_harness(|w| w.draft.my_call = "!!".into());
    let (before, after, camera, camera_after) = drag_needle(&mut h, egui::vec2(40.0, 30.0));
    assert_eq!(before, after, "no move without a valid call");
    assert_eq!(camera, camera_after, "the map does not pan either");

    let mut h = user_harness(|_| {});
    let (before, after, camera, camera_after) = drag_needle(&mut h, egui::vec2(40.0, 30.0));
    assert!(after.0 < before.0, "dragged south {before:?} {after:?}");
    assert!(after.1 > before.1, "dragged east {before:?} {after:?}");
    assert_eq!(camera, camera_after, "the map does not pan or recentre");
    assert!(
        loc_text(&h).starts_with("JO50"),
        "the locator follows {}",
        loc_text(&h)
    );
}

/// How many nodes of `h` are labelled `text`.
fn label_count(h: &Harness<'static, Wiz>, text: &str) -> usize {
    h.query_all_by_label(text).count()
}

#[test]
fn needle_tooltip_is_set_by_a_drag() {
    for (call, text) in [
        ("!!", "Please enter a valid callsign first."),
        ("TE1ST", "TE1ST"),
    ] {
        let mut h = user_harness(|w| w.draft.my_call = call.into());
        let map = rect_of(&settled_trace(&mut h), "gm_Callsign");
        let needle = map.center() - egui::vec2(0.0, 10.0);
        h.hover_at(map.min + egui::vec2(5.0, 5.0));
        h.run();
        let base = label_count(&h, text);
        // `gm_Callsign_MouseMove` sets the tooltip only while a drag on the needle runs.
        h.hover_at(needle);
        h.run();
        assert_eq!(
            label_count(&h, text),
            base,
            "no tooltip before a drag {call:?}"
        );
        drag_needle(&mut h, egui::vec2(0.0, 0.5));
        let map = rect_of(&settled_trace(&mut h), "gm_Callsign");
        let needle = map.center() - egui::vec2(0.0, 10.0);
        h.hover_at(map.min + egui::vec2(5.0, 5.0));
        h.run();
        h.hover_at(needle);
        h.run();
        assert!(
            label_count(&h, text) > base,
            "tooltip {text:?} after a drag for {call:?}"
        );
    }
}

#[test]
fn needle_press_without_move_sets_no_tooltip() {
    for (call, text) in [
        ("!!", "Please enter a valid callsign first."),
        ("TE1ST", "TE1ST"),
    ] {
        let mut h = user_harness(|w| w.draft.my_call = call.into());
        let map = rect_of(&settled_trace(&mut h), "gm_Callsign");
        let needle = map.center() - egui::vec2(0.0, 10.0);
        let before = (h.state().w.draft.my_lat, h.state().w.draft.my_lon);
        h.hover_at(map.min + egui::vec2(5.0, 5.0));
        h.run();
        let base = label_count(&h, text);
        // `gm_Callsign_MouseMove` sets the tooltip; a press and release on the spot moves
        // nothing.
        h.hover_at(needle);
        h.run();
        h.drag_at(needle);
        h.step();
        h.step();
        h.drop_at(needle);
        h.run();
        h.hover_at(map.min + egui::vec2(5.0, 5.0));
        h.run();
        h.hover_at(needle);
        h.run();
        assert_eq!(
            label_count(&h, text),
            base,
            "no tooltip after a press without a move {call:?}"
        );
        let after = (h.state().w.draft.my_lat, h.state().w.draft.my_lon);
        assert_eq!(before, after, "the position stays {call:?}");
    }
}

#[test]
fn needle_drag_needs_the_primary_button() {
    let mut h = user_harness(|_| {});
    let map = rect_of(&settled_trace(&mut h), "gm_Callsign");
    let before = (h.state().w.draft.my_lat, h.state().w.draft.my_lon);
    let grab = map.center() - egui::vec2(0.0, 10.0);
    h.hover_at(grab);
    h.run();
    let press = |h: &mut Harness<'static, Wiz>, pressed: bool, at: egui::Pos2| {
        h.event(egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Secondary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
        h.step();
    };
    press(&mut h, true, grab);
    h.hover_at(grab + egui::vec2(20.0, 15.0));
    h.step();
    h.hover_at(grab + egui::vec2(40.0, 30.0));
    h.step();
    press(&mut h, false, grab + egui::vec2(40.0, 30.0));
    h.run();
    let after = (h.state().w.draft.my_lat, h.state().w.draft.my_lon);
    assert_eq!(
        before, after,
        "a right-button drag does not move the needle"
    );
}

#[test]
fn needle_stays_after_invalid_input() {
    let mut h = user_harness(|_| {});
    h.run();
    let (lat, lon) = loc_centre("JO50AA");
    assert_eq!(h.state().w.user_needle(), (lat, lon));
    type_text_into(&mut h, "Locator:", "JO6");
    assert!(h.state().w.draft.my_lat.is_nan(), "no position");
    assert_eq!(
        h.state().w.user_needle(),
        (lat, lon),
        "the needle keeps its last position"
    );
    // The needle can still be dragged back to a position.
    let (_, after, _, _) = drag_needle(&mut h, egui::vec2(40.0, 30.0));
    assert!(after.0.is_finite() && after.1.is_finite(), "{after:?}");
    assert!(
        after.0 < lat && after.1 > lon,
        "dragged south-east {after:?}"
    );
    assert_eq!(h.state().w.user_needle(), after);
}

#[test]
fn needle_starts_at_zero() {
    let mut h = user_harness(|w| (w.draft.my_lat, w.draft.my_lon) = (f64::NAN, f64::NAN));
    h.run();
    assert_eq!(h.state().w.user_needle(), (0.0, 0.0));
    assert_eq!(h.state().w.user_square(), None, "no square yet");
    // The needle at (0, 0) can be dragged; the map stays over (0, 0) meanwhile, so the
    // position follows the pointer: 40 points at zoom 1 are about 28 degrees.
    let (_, after, camera, camera_after) = drag_needle(&mut h, egui::vec2(40.0, 0.0));
    assert_eq!(camera, camera_after, "the map does not move");
    let want = 40.0 * 360.0 / 512.0;
    assert!((after.1 - want).abs() < 2.0, "{after:?} vs lon {want}");
    // The grab point is the needle head, 10 points above the position (about 7 degrees).
    assert!(after.0 > 5.0 && after.0 < 9.0, "{after:?}");
}

#[test]
fn locator_square_kept_after_invalid_input() {
    let bounds = |loc: &str| {
        let b = as_geo::maidenhead::bounds_from_loc(loc).unwrap();
        Some([b.min_lat, b.min_lon, b.max_lat, b.max_lon])
    };
    let mut h = user_harness(|_| {});
    h.run();
    assert_eq!(h.state().w.user_square(), bounds("JO50AA"));
    type_text_into(&mut h, "Locator:", "JO6");
    assert_eq!(
        h.state().w.user_square(),
        bounds("JO50AA"),
        "the square stays where it was"
    );
    type_text_into(&mut h, "Locator:", "JO60AB");
    assert_eq!(h.state().w.user_square(), bounds("JO60AB"));
}

#[test]
fn zoom_buttons_and_readout() {
    let mut h = user_harness(|_| {});
    h.run();
    assert_eq!(h.state().w.user_camera().1, 12.0);
    assert_eq!(zoom_text(&h), "12");
    click_button(&mut h, "+");
    assert_eq!(h.state().w.user_camera().1, 13.0);
    assert_eq!(zoom_text(&h), "13");
    for _ in 0..14 {
        click_button(&mut h, "-");
    }
    assert_eq!(h.state().w.user_camera().1, 0.0, "- at 0 stays 0");
    assert_eq!(zoom_text(&h), "0");
    for _ in 0..22 {
        click_button(&mut h, "+");
    }
    assert_eq!(h.state().w.user_camera().1, 20.0, "+ at 20 stays 20");
    assert_eq!(zoom_text(&h), "20");
    assert_eq!(entry(&settled_trace(&mut h), "tb_Zoom").text, "20");
}

/// One notch of a plain mouse wheel (no modifier), `up` away from the user.
fn wheel(h: &mut Harness<'static, Wiz>, up: bool) {
    h.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Line,
        delta: egui::vec2(0.0, if up { 1.0 } else { -1.0 }),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
        modifiers: egui::Modifiers::NONE,
    });
    h.step();
}

/// The cursor positions the last frame of `h` asked the window to move the pointer to.
fn cursor_warps(h: &Harness<'static, Wiz>) -> Vec<egui::Pos2> {
    h.output()
        .viewport_output
        .get(&egui::ViewportId::ROOT)
        .map(|v| {
            v.commands
                .iter()
                .filter_map(|c| match c {
                    egui::ViewportCommand::CursorPosition(p) => Some(*p),
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Degrees of longitude per point at whole `zoom`.
fn lon_per_point(zoom: i32) -> f64 {
    360.0 / (256.0 * 2f64.powi(zoom))
}

#[test]
fn wheel_anchor_resets_after_a_button_zoom() {
    let mut h = user_harness(|_| {});
    h.run();
    let map = rect_of(&settled_trace(&mut h), "gm_Callsign");
    let spot = map.center() + egui::vec2(60.0, 40.0);
    h.hover_at(spot);
    h.run();
    wheel(&mut h, true);
    assert_eq!(h.state().w.user_camera().1, 13.0);
    // A zoom that is not a wheel step clears `Core.mouseLastZoom` (`Core.cs:681`).
    click_button(&mut h, "+");
    let (Some((lon0, _)), 14.0) = h.state().w.user_camera() else {
        panic!("{:?}", h.state().w.user_camera());
    };
    h.hover_at(spot);
    h.run();
    wheel(&mut h, true);
    let (Some((lon, _)), 15.0) = h.state().w.user_camera() else {
        panic!("{:?}", h.state().w.user_camera());
    };
    let px = lon_per_point(14);
    let want = lon0 + 60.0 * px;
    assert!(
        (lon - want).abs() < px * 2.0,
        "the wheel at the same spot recentres again: {lon} vs {want}"
    );
}

#[test]
fn wheel_at_the_limit_keeps_the_centre_for_the_next_zoom() {
    let mut h = user_harness(|_| {});
    h.run();
    for _ in 0..8 {
        click_button(&mut h, "+");
    }
    let map = rect_of(&settled_trace(&mut h), "gm_Callsign");
    let (Some((lon0, lat0)), 20.0) = h.state().w.user_camera() else {
        panic!("{:?}", h.state().w.user_camera());
    };
    h.hover_at(map.center() + egui::vec2(60.0, 40.0));
    h.run();
    // At zoom 20 GMap still sets `Core.position` to the point under the pointer and moves the
    // pointer to the centre (`GMapControl.cs:2418-2445`); the camera stays.
    wheel(&mut h, true);
    assert_eq!(cursor_warps(&h), vec![map.center()]);
    assert_eq!(h.state().w.user_camera(), (Some((lon0, lat0)), 20.0));
    // The next zoom change centres on that position (`Core.Zoom`, `Core.cs:104-134`).
    click_button(&mut h, "-");
    let (Some((lon, lat)), 19.0) = h.state().w.user_camera() else {
        panic!("{:?}", h.state().w.user_camera());
    };
    let px = lon_per_point(20);
    let want = lon0 + 60.0 * px;
    assert!((lon - want).abs() < px * 2.0, "{lon} vs {want}");
    assert!(lat < lat0, "south {lat} {lat0}");

    // A pan in between replaces that position (`Core.Drag`, `Core.cs:744`).
    let mut h = user_harness(|_| {});
    h.run();
    for _ in 0..8 {
        click_button(&mut h, "+");
    }
    h.hover_at(map.center() + egui::vec2(60.0, 40.0));
    h.run();
    wheel(&mut h, true);
    let from = map.center() + egui::vec2(-80.0, -60.0);
    h.hover_at(from);
    h.run();
    h.drag_at(from);
    h.step();
    h.hover_at(from + egui::vec2(10.0, 0.0));
    h.step();
    h.hover_at(from + egui::vec2(20.0, 0.0));
    h.step();
    // Hold still before the release, so the pan has no momentum left.
    for _ in 0..3 {
        h.step();
    }
    h.drop_at(from + egui::vec2(20.0, 0.0));
    h.run_steps(30);
    let (Some(panned), 20.0) = h.state().w.user_camera() else {
        panic!("{:?}", h.state().w.user_camera());
    };
    assert_ne!(panned, (lon0, lat0), "the map panned");
    click_button(&mut h, "-");
    let (Some(after), 19.0) = h.state().w.user_camera() else {
        panic!("{:?}", h.state().w.user_camera());
    };
    assert_eq!(after, panned, "the zoom keeps the panned centre");
}

#[test]
fn plain_wheel_zooms_in_whole_steps() {
    let mut h = user_harness(|_| {});
    h.run();
    let (Some((lon0, lat0)), 12.0) = h.state().w.user_camera() else {
        panic!("{:?}", h.state().w.user_camera());
    };
    let map = rect_of(&settled_trace(&mut h), "gm_Callsign");
    let off = egui::vec2(60.0, 40.0);
    h.hover_at(map.center() + off);
    h.run();
    wheel(&mut h, true);
    assert_eq!(
        cursor_warps(&h),
        vec![map.center()],
        "the pointer goes to the centre"
    );
    let (centre, zoom) = h.state().w.user_camera();
    assert_eq!(zoom, 13.0, "one notch, one whole step");
    // `MousePositionAndCenter`: the point under the pointer becomes the centre.
    let (lon, lat) = centre.unwrap();
    let px = 360.0 / (256.0 * 2f64.powi(12));
    let want_lon = lon0 + off.x as f64 * px;
    assert!((lon - want_lon).abs() < px * 2.0, "{lon} vs {want_lon}");
    assert!(lat < lat0, "moved south {lat} {lat0}");
    h.run();
    assert_eq!(zoom_text(&h), "13");
    wheel(&mut h, false);
    assert_eq!(h.state().w.user_camera().1, 12.0, "wheel down, one step");
    for _ in 0..12 {
        wheel(&mut h, true);
    }
    assert_eq!(h.state().w.user_camera().1, 20.0, "the wheel stops at 20");
    h.run();
    assert_eq!(zoom_text(&h), "20");
    assert_eq!(entry(&settled_trace(&mut h), "tb_Zoom").text, "20");
    for _ in 0..24 {
        wheel(&mut h, false);
    }
    assert_eq!(h.state().w.user_camera().1, 0.0, "the wheel stops at 0");
}

#[test]
fn map_shows_scale_info() {
    let mut h = user_harness(|_| {});
    h.run();
    // `MapScaleInfoEnabled` (`GMapControl.cs:1737-1813`): at zoom 12 over JO50AA (about 25 m
    // per point) only the 1km bar (about 41 points) fits the 320-point map and its zoom rule.
    assert_eq!(h.state().w.user_scale_labels(), vec!["1km"]);
    for _ in 0..4 {
        click_button(&mut h, "-");
    }
    // Zoom 8 (about 393 m per point): 100Km (about 254 points) fits; 10Km needs zoom > 8.
    assert_eq!(h.state().w.user_scale_labels(), vec!["100Km"]);
    click_button(&mut h, "+");
    // Zoom 9: 100Km (about 509 points) no longer fits, 10Km (about 51) does.
    assert_eq!(h.state().w.user_scale_labels(), vec!["10Km"]);
}

#[test]
fn locator_length_sets_zoom() {
    for (loc, zoom) in [("JO50AA", 12.0), ("JO50AA12", 15.0), ("JO50AA12BC", 17.0)] {
        let mut h = user_harness(|w| (w.draft.my_lat, w.draft.my_lon) = loc_centre(loc));
        h.run();
        let (lat, lon) = loc_centre(loc);
        let (centre, z) = h.state().w.user_camera();
        assert_eq!(loc_text(&h), loc);
        assert_eq!(z, zoom, "{loc}");
        let (clon, clat) = centre.expect("detached at the locator centre");
        assert!(
            (clon - lon).abs() < 1e-6 && (clat - lat).abs() < 1e-6,
            "{loc}"
        );
    }
}

#[test]
fn call_hit_recentres_map() {
    let mut h = user_harness(|_| {});
    h.run();
    let (lat, lon) = loc_centre("JO60AA");
    h.state_mut()
        .w
        .apply_call_lookup("TE1ST", Some(as_geo::latlon::GPoint::new(lat, lon)));
    h.run();
    let (centre, zoom) = h.state().w.user_camera();
    let (clon, clat) = centre.unwrap();
    assert!((clon - lon).abs() < 1e-6 && (clat - lat).abs() < 1e-6);
    assert_eq!(zoom, 12.0);
}

#[test]
fn four_char_locator_names_the_locator() {
    let mut h = user_harness(|_| {});
    h.run();
    type_text_into(&mut h, "Locator:", "JO50");
    assert!(!h.state().w.allow_next());
    let e = h.state_mut().w.next().unwrap_err();
    assert_eq!(e, "The locator is not valid (e.g. JO50AA)");
    assert_eq!(h.state().w.page, WizardPage::User);
    // the other refusals, in their order
    let mut h = user_harness(|w| w.draft.my_call = "!!".into());
    h.run();
    assert_eq!(
        h.state_mut().w.next().unwrap_err(),
        "The call sign is not valid"
    );
}

#[test]
fn locator_box_colours() {
    const PALE_GREEN: egui::Color32 = egui::Color32::from_rgb(152, 251, 152);
    const FLORAL_WHITE: egui::Color32 = egui::Color32::from_rgb(255, 250, 240);
    let mut h = user_harness(|w| (w.draft.my_lat, w.draft.my_lon) = (50.01, 10.01));
    h.run();
    let (bg, fg) = h.state().w.locator_fill();
    assert_eq!(
        (bg, fg),
        (palette::VALID_BG, palette::VALID_TEXT),
        "more precise than the locator"
    );
    assert_eq!((bg.light, fg.light), (PALE_GREEN, egui::Color32::BLACK));
    let mut h = user_harness(|_| {});
    h.run();
    let (bg, fg) = h.state().w.locator_fill();
    assert_eq!(
        (bg, fg),
        (palette::FIELD_BG, palette::FIELD_TEXT),
        "the locator centre"
    );
    assert_eq!((bg.light, fg.light), (FLORAL_WHITE, egui::Color32::BLACK));
}

#[test]
fn user_map_is_cache_only() {
    let mut h = harness_with_store(WizardPage::User, None, user_setup);
    h.run();
    assert!(!h.state().w.user_has_tile_layer(), "no store, no layer");

    let dir = tempfile::tempdir().unwrap();
    let (store, err) = airscout::tiles::open_store(dir.path());
    assert!(err.is_none(), "{err:?}");
    let mut h = harness_with_store(WizardPage::User, store, user_setup);
    h.run();
    assert!(
        h.state().w.user_has_tile_layer(),
        "the cache-only layer over the local store"
    );
}

#[test]
fn stored_out_of_range_position_is_kept() {
    use egui::accesskit::Role;
    let mut h = user_harness(|w| (w.draft.my_lat, w.draft.my_lon) = (91.5, 181.25));
    h.run();
    for (caption, stored) in [("Latitude:", 91.5), ("Longitude:", 181.25)] {
        let shown = h
            .get_by_role_and_label(Role::SpinButton, caption)
            .accesskit_node()
            .numeric_value();
        assert_eq!(shown, Some(stored), "{caption}");
    }
    h.state_mut().w.back();
    h.run();
    h.state_mut().w.page = WizardPage::User;
    h.run();
    let d = &h.state().w.draft;
    assert_eq!((d.my_lat, d.my_lon), (91.5, 181.25));
    assert_eq!(
        h.state_mut().w.next().unwrap_err(),
        "The locator is not valid (e.g. JO50AA)"
    );
}

#[test]
fn stale_call_lookup_is_ignored() {
    let mut h = user_harness(|w| w.draft.my_call = String::new());
    h.run();
    type_text_into(&mut h, "Callsign:", "te1st");
    assert_eq!(h.state_mut().w.take_call_lookup().as_deref(), Some("TE1ST"));
    type_text_into(&mut h, "Callsign:", "te2st");
    let before = (h.state().w.draft.my_lat, h.state().w.draft.my_lon);
    let (lat, lon) = loc_centre("JO60AA");
    h.state_mut()
        .w
        .apply_call_lookup("TE1ST", Some(as_geo::latlon::GPoint::new(lat, lon)));
    h.run();
    let d = &h.state().w.draft;
    assert_eq!(
        (d.my_lat.to_bits(), d.my_lon.to_bits()),
        (before.0.to_bits(), before.1.to_bits())
    );
    assert_eq!(d.my_call, "TE2ST");
}

#[test]
fn map_without_position_starts_at_zoom_one() {
    let mut h = user_harness(|w| (w.draft.my_lat, w.draft.my_lon) = (f64::NAN, f64::NAN));
    h.run();
    assert_eq!(h.state().w.user_camera(), (None, 1.0));
    assert_eq!(zoom_text(&h), "1");
}

/// `label20` (`FirstRunWizard.resx:175-181`, `\r\n` normalised).
const FEEDS_INTRO: &str = "Plane feeds are necessary to get aircraft positions in real time.\nYou can choose between web feeds, local feeds or dummy feed only for demonstration.\nYou can combine up to three different feeds.\n\nPlease enter at least one plane feed to continue.";

/// The captions and combos of `wp_PlaneFeeds`, top to bottom: `(label, caption, combo)`.
const FEED_ROWS: [(&str, &str, &str); 3] = [
    ("label14", "Plane Feed 1:", "cb_PlaneFeed1"),
    ("label15", "Plane Feed 2:", "cb_PlaneFeed2"),
    ("label16", "Plane Feed 3:", "cb_PlaneFeed3"),
];

/// Three distinct feeds in the slots, one of them with a disclaimer not yet accepted.
fn feeds_setup(w: &mut WizardState) {
    w.draft.feed = "OpenSky".into();
    w.draft.feed2 = "VRSWebServer".into();
    w.draft.feed3 = "ADSBSupport".into();
}

#[test]
fn feeds_page_matches_designer() {
    for (size, ppp) in RENDER_SETTINGS {
        let at = format!("{size:?} ppp {ppp}");
        let t = trace_wizard_page(WizardPage::Feed, size, ppp, feeds_setup);
        assert_subtree("FirstRunWizard", "wp_PlaneFeeds", None, &t);
        let mut names = vec!["label20"];
        for (label, _, combo) in FEED_ROWS {
            names.extend([label, combo]);
        }
        assert_designer_rects("FirstRunWizard", &t, &names);
        assert_eq!(entry(&t, "label20").text, FEEDS_INTRO, "{at}");
        for (label, caption, combo) in FEED_ROWS {
            assert_eq!(entry(&t, label).text, caption, "{label} {at}");
            assert_eq!(
                entry(&t, combo).path,
                ["sw_FirstRun", "wp_PlaneFeeds"],
                "{at}"
            );
        }
        assert!(
            !t.iter().any(|e| e.name == "label13"),
            "the empty stub is not drawn {at}"
        );
        let sw = rect_of(&t, "sw_FirstRun");
        let page = rect_of(&t, "wp_PlaneFeeds");
        assert_eq!(page.min - sw.min, egui::vec2(224.0, 72.0), "{at}");
        assert_eq!(page.size(), egui::vec2(586.0, 398.0), "{at}");
    }
}

#[test]
fn feeds_page_fits() {
    use egui::accesskit::Role;
    for (size, ppp) in RENDER_SETTINGS {
        let at = format!("{size:?} ppp {ppp}");
        let mut h = harness(WizardPage::Feed, size, ppp, feeds_setup);
        let t = settled_trace(&mut h);
        let page = rect_of(&t, "wp_PlaneFeeds");

        // The intro inside its Designer rect, above the feed rows.
        let intro = h.get_by_label(FEEDS_INTRO).rect();
        assert!(
            inside(intro, rect_of(&t, "label20")),
            "label20 {intro:?} {at}"
        );
        let mut above = intro;
        for (label, caption, combo) in FEED_ROWS {
            let l = h.get_by_role_and_label(Role::Label, caption).rect();
            let c = h.get_by_role_and_label(Role::ComboBox, caption).rect();
            assert!(inside(l, page), "{label} {l:?} {at}");
            assert!(l.height() <= ONE_LINE, "{label} wraps {l:?} {at}");
            assert!(l.max.x <= c.min.x + 0.5, "{label} runs into {combo} {at}");
            assert!(inside(c, page), "{combo} {c:?} {at}");
            assert!(inside(c, rect_of(&t, combo)), "{combo} {c:?} {at}");
            assert!(
                l.min.y >= above.max.y - 0.5,
                "{label} overlaps {above:?} {at}"
            );
            assert!(
                c.min.y >= above.max.y - 0.5,
                "{combo} overlaps {above:?} {at}"
            );
            above = c.union(l);
        }
    }
}

/// The feed combo the focused node is, by its caption.
fn focused_feed_combo(h: &Harness<'static, Wiz>) -> Option<&'static str> {
    use egui::accesskit::Role;
    FEED_ROWS
        .iter()
        .find(|(_, caption, _)| {
            h.get_by_role_and_label(Role::ComboBox, caption)
                .is_focused()
        })
        .map(|(_, _, combo)| *combo)
}

#[test]
fn tabbing_through_the_feeds_page_keeps_the_slots() {
    let mut h = harness(
        WizardPage::Feed,
        egui::vec2(1366.0, 768.0),
        1.0,
        feeds_setup,
    );
    h.run();
    let mut order: Vec<&str> = Vec::new();
    for _ in 0..12 {
        h.key_press(egui::Key::Tab);
        h.run();
        if let Some(c) = focused_feed_combo(&h) {
            if !order.contains(&c) {
                order.push(c);
            }
        }
    }
    // The Designer TabIndex order: cb_PlaneFeed1 3, cb_PlaneFeed2 4, cb_PlaneFeed3 5.
    assert_eq!(
        order,
        ["cb_PlaneFeed1", "cb_PlaneFeed2", "cb_PlaneFeed3"],
        "Tab order"
    );
    let d = &h.state().w.draft;
    assert_eq!(
        [d.feed.as_str(), d.feed2.as_str(), d.feed3.as_str()],
        ["OpenSky", "VRSWebServer", "ADSBSupport"]
    );
    assert!(h.state().w.disclaimer_dlg.is_none());
}

#[test]
fn feed_combos_show_their_slots() {
    use egui::accesskit::Role;
    let mut h = harness(WizardPage::Feed, egui::vec2(1366.0, 768.0), 1.0, |w| {
        w.draft.feed = String::new();
        w.draft.feed2 = "VRSWebServer".into();
        w.draft.feed3 = "[none]".into();
    });
    h.run();
    for (caption, shown) in [
        ("Plane Feed 1:", "[none]"),
        ("Plane Feed 2:", "VRSWebServer"),
        ("Plane Feed 3:", "[none]"),
    ] {
        let value = h
            .get_by_role_and_label(Role::ComboBox, caption)
            .value()
            .unwrap_or_default();
        assert_eq!(value, shown, "{caption}");
    }
}

// --- Whole window (Task 8) ---

/// Every page of the wizard, in Designer order.
fn all_pages() -> Vec<WizardPage> {
    WizardPage::ALL.iter().map(|p| p.0).collect()
}

/// The setup the page tests draw `page` with: TE1ST in JO50AA on the User page, three feeds
/// on the feeds page.
fn page_setup(page: WizardPage) -> fn(&mut WizardState) {
    match page {
        WizardPage::User => user_setup,
        WizardPage::Feed => feeds_setup,
        _ => |_| {},
    }
}

#[test]
fn whole_wizard_matches_reference() {
    let reference = gui_ref::load("FirstRunWizard");
    let allow = load_allow("FirstRunWizard");
    let deviations = load_deviations();
    for (size, ppp) in RENDER_SETTINGS {
        let t = merge_traces(
            all_pages()
                .into_iter()
                .map(|p| trace_wizard_page(p, size, ppp, page_setup(p))),
        );
        let mismatches = compare(&reference, &t, &allow, &deviations);
        assert!(
            mismatches.is_empty(),
            "FirstRunWizard whole-window fidelity mismatches at {size:?} ppp {ppp}:\n{}",
            mismatches
                .iter()
                .map(|m| format!("- {m:?}"))
                .collect::<Vec<_>>()
                .join("\n")
        );
    }
}

/// The multi-line labels of the pages.
const WRAPPED_LABELS: [&str; 5] = [
    "lbl_TermsAndConditions_Port",
    "label6",
    "label19",
    "label20",
    "lbl_Finish",
];

/// The Designer kinds whose content is not a row of one-line controls: the two rich text boxes
/// (scrolled text, taller than the box) and the maps (scale labels and the needle tooltip drawn
/// over the map). The page controls stay clear of them.
const NOT_ONE_LINE_KINDS: [&str; 2] = ["RichTextBox", "GMapControl"];

/// The Designer labels with no text and no width: they draw nothing.
const EMPTY_LABELS: [&str; 2] = ["label12", "label13"];

/// The boxes and their caption labels: a box's accessible label is its caption's text.
const BOX_CAPTIONS: [(&str, &str); 12] = [
    ("ud_MinLon", "label1"),
    ("ud_MaxLon", "label2"),
    ("ud_MinLat", "label3"),
    ("ud_MaxLat", "label4"),
    ("tb_Callsign", "label8"),
    ("tb_Latitude", "label9"),
    ("tb_Longitude", "label10"),
    ("tb_Locator", "label11"),
    ("tb_Zoom", "label18"),
    ("cb_PlaneFeed1", "label14"),
    ("cb_PlaneFeed2", "label15"),
    ("cb_PlaneFeed3", "label16"),
];

/// The controls that are taller than one line by design, with their height: the number boxes,
/// the zoom box and the zoom and QRZ buttons (their Designer heights), and the Rust-only
/// "Show coverage" buttons (23 pt, `options/coverage.rs` `BUTTON_SIZE`). Every other control
/// must fit `ONE_LINE`.
const TALLER_BY_DESIGN: [(&str, f32); 13] = [
    ("ud_MinLon", 23.0),
    ("ud_MaxLon", 23.0),
    ("ud_MinLat", 23.0),
    ("ud_MaxLat", 23.0),
    ("tb_Zoom", 23.0),
    ("btn_Zoom_In", 25.0),
    ("btn_Zoom_Out", 25.0),
    ("btn_QRZ", 26.0),
    ("btn_GLOBE_ShowCoverage", 23.0),
    ("btn_SRTM3_ShowCoverage", 23.0),
    ("btn_SRTM1_ShowCoverage", 23.0),
    ("btn_ASTER3_ShowCoverage", 23.0),
    ("btn_ASTER1_ShowCoverage", 23.0),
];

/// The accessible role the port draws a control of Designer `kind` with.
fn role_of(kind: &str) -> egui::accesskit::Role {
    use egui::accesskit::Role;
    match kind {
        "Label" => Role::Label,
        "CheckBox" => Role::CheckBox,
        "Button" => Role::Button,
        "NumericUpDown" | "DoubleTextBox" => Role::SpinButton,
        "TextBox" | "CallsignTextBox" | "LocatorTextBox" => Role::TextInput,
        "ComboBox" => Role::ComboBox,
        _ => panic!("no role for the Designer kind {kind}"),
    }
}

/// The controls of `page` the fit sweep checks, with their Designer kind: every Designer child
/// of the page except the rich text boxes, the maps and the empty labels, plus the Rust-only
/// controls (the Terms port note, the "Show coverage" button of a model page).
fn page_controls(reference: &gui_ref::model::Window, page: WizardPage) -> Vec<(String, String)> {
    let mut controls: Vec<(String, String)> = reference
        .controls
        .iter()
        .filter(|c| {
            c.parent == page.name()
                && !NOT_ONE_LINE_KINDS.contains(&c.kind.as_str())
                && !EMPTY_LABELS.contains(&c.name.as_str())
        })
        .map(|c| (c.name.clone(), c.kind.clone()))
        .collect();
    if page == WizardPage::Terms {
        controls.push(("lbl_TermsAndConditions_Port".into(), "Label".into()));
    }
    if page.model().is_some() {
        let m = page.name().trim_start_matches("wp_");
        controls.push((format!("btn_{m}_ShowCoverage"), "Button".into()));
    }
    controls
}

/// The clip rect of the text `text` the last frame of `h` painted, if it painted it.
fn painted_clip<S>(h: &Harness<'static, S>, text: &str) -> Option<egui::Rect> {
    fn find(shape: &egui::Shape, text: &str) -> bool {
        match shape {
            egui::Shape::Text(t) => t.galley.text() == text,
            egui::Shape::Vec(v) => v.iter().any(|s| find(s, text)),
            _ => false,
        }
    }
    h.output()
        .shapes
        .iter()
        .find(|c| find(&c.shape, text))
        .map(|c| c.clip_rect)
}

/// For every page at every render setting: each control of the page (selected by its name in
/// the reference, found by its role and text) is drawn once, inside the page, on one line
/// unless it is taller by design, clear of the other controls and of the page's rich text
/// boxes and maps; the multi-line labels stay inside their Designer rect; the Terms page
/// encloses the port note and ends above the command row; the command row stays on one line
/// below the page; and at 900×600, scrolled to each of them, the command buttons and `ss_Main`
/// are painted inside the scroll area's clip and the viewport.
#[test]
fn wizard_pages_fit() {
    use egui::accesskit::Role;
    use egui_kittest::kittest::By;
    let reference = gui_ref::load("FirstRunWizard");
    let designer = |name: &str| {
        reference
            .controls
            .iter()
            .find(|c| c.name == name)
            .unwrap_or_else(|| panic!("{name} not in the reference"))
    };
    for name in EMPTY_LABELS {
        let c = designer(name);
        assert_eq!(c.kind, "Label", "{name}");
        assert_eq!(c.text.as_deref().unwrap_or(""), "", "{name}");
        assert_eq!(c.size.map(|s| s[0]), Some(0), "{name}");
    }
    for (name, height) in TALLER_BY_DESIGN {
        if !name.ends_with("_ShowCoverage") {
            let h = designer(name).size.expect("a size")[1] as f32;
            assert_eq!(h, height, "{name} Designer height");
        }
    }

    // Every failure of every page and setting, reported together.
    let mut fails: Vec<String> = Vec::new();
    macro_rules! check {
        ($ok:expr, $($msg:tt)+) => {
            let ok: bool = $ok;
            if !ok {
                fails.push(format!($($msg)+));
            }
        };
    }
    for (size, ppp) in RENDER_SETTINGS {
        for page in all_pages() {
            let at = format!("{page:?} at {size:?} ppp {ppp}");
            let mut h = harness(page, size, ppp, page_setup(page));
            if page.model().is_some() {
                // The longest progress text, as after "Show coverage".
                h.run();
                h.state_mut().w.show_coverage();
            }
            let t = settled_trace(&mut h);
            let sw = rect_of(&t, "sw_FirstRun");
            let p = rect_of(&t, page.name());
            // The rich text boxes and maps of the page, at their traced rect.
            let blocks: Vec<(String, egui::Rect)> = reference
                .controls
                .iter()
                .filter(|c| {
                    c.parent == page.name() && NOT_ONE_LINE_KINDS.contains(&c.kind.as_str())
                })
                .map(|c| (c.name.clone(), rect_of(&t, &c.name)))
                .collect();

            // Each control by its name: its traced text, then its node by role and text.
            let mut nodes: Vec<(String, egui::Rect)> = Vec::new();
            for (name, kind) in page_controls(&reference, page) {
                let Some(e) = t.iter().find(|e| e.name == name) else {
                    fails.push(format!("{name} not drawn, {at}"));
                    continue;
                };
                let text = match BOX_CAPTIONS.iter().find(|(b, _)| *b == name) {
                    Some((_, caption)) => match t.iter().find(|e| e.name == *caption) {
                        Some(c) => c.text.clone(),
                        None => {
                            fails.push(format!("{name}: its caption {caption} not drawn, {at}"));
                            continue;
                        }
                    },
                    None => e.text.clone(),
                };
                let role = role_of(&kind);
                let found: Vec<egui::Rect> = h
                    .query_all(By::new().predicate(|n| {
                        n.role() == role
                            && n.label().or_else(|| n.value()).unwrap_or_default() == text
                    }))
                    .map(|n| n.rect())
                    .collect();
                let [r] = found[..] else {
                    fails.push(format!(
                        "{name}: {} {role:?} nodes with its text {:?}, {at}",
                        found.len(),
                        text.chars().take(40).collect::<String>()
                    ));
                    continue;
                };
                check!(inside(r, p), "{name} {r:?} outside the page {p:?}, {at}");
                if WRAPPED_LABELS.contains(&name.as_str()) {
                    // A multi-line label inside its Designer rect (the port note: its Task 1
                    // rect).
                    check!(
                        inside(r, e.rect),
                        "{name} {r:?} outside its Designer rect {:?}, {at}",
                        e.rect
                    );
                } else {
                    let limit = TALLER_BY_DESIGN
                        .iter()
                        .find(|(n, _)| *n == name)
                        .map_or(ONE_LINE, |(_, h)| *h);
                    check!(
                        r.height() <= limit + 0.5,
                        "{name} {r:?} wraps (limit {limit}), {at}"
                    );
                }
                for (b, rb) in &blocks {
                    if name.ends_with("_ShowCoverage") {
                        // The Rust-only button is drawn over its map.
                        check!(inside(r, *rb), "{name} {r:?} outside {b} {rb:?}, {at}");
                    } else {
                        let o = r.intersect(*rb);
                        check!(
                            o.width() <= 0.5 || o.height() <= 0.5,
                            "{name} {r:?} overlaps {b} {rb:?}, {at}"
                        );
                    }
                }
                nodes.push((name, r));
            }
            // No other control is drawn on the page: every node of a control role that starts
            // on the page, outside its rich text boxes and maps, is one of the controls above.
            const ROLES: [Role; 8] = [
                Role::Label,
                Role::CheckBox,
                Role::RadioButton,
                Role::Button,
                Role::TextInput,
                Role::SpinButton,
                Role::ComboBox,
                Role::Link,
            ];
            for n in h.query_all(By::new().predicate(|n| ROLES.contains(&n.role()))) {
                let r = n.rect();
                let on_page = p.expand(0.5).contains(r.min)
                    && !blocks.iter().any(|(_, b)| b.expand(0.5).contains(r.min));
                if on_page && !nodes.iter().any(|(_, m)| *m == r) {
                    let a = n.accesskit_node();
                    let text = a.label().or_else(|| a.value()).unwrap_or_default();
                    fails.push(format!(
                        "an unexpected {:?} {:?} {r:?} on the page, {at}",
                        a.role(),
                        text.chars().take(40).collect::<String>()
                    ));
                }
            }
            for (i, (a, ra)) in nodes.iter().enumerate() {
                for (b, rb) in &nodes[i + 1..] {
                    let o = ra.intersect(*rb);
                    check!(
                        o.width() <= 0.5 || o.height() <= 0.5,
                        "{a} {ra:?} overlaps {b} {rb:?}, {at}"
                    );
                }
            }

            // The command row: one line each, below the page, clear of each other, inside
            // `sw_FirstRun`.
            let next = if page == WizardPage::Finish {
                "Finish"
            } else {
                "Next"
            };
            let mut row = Vec::new();
            for text in ["Back", next, "Cancel"] {
                let r = h.get_by_role_and_label(Role::Button, text).rect();
                check!(inside(r, sw), "{text} {r:?} outside sw_FirstRun, {at}");
                check!(r.height() <= 23.5, "{text} {r:?} wraps, {at}");
                check!(r.min.y >= p.max.y - 0.5, "{text} overlaps the page, {at}");
                row.push((text, r));
            }
            for w in row.windows(2) {
                check!(
                    w[0].1.max.x <= w[1].1.min.x + 0.5,
                    "{} runs into {}, {at}",
                    w[0].0,
                    w[1].0
                );
            }
            if page == WizardPage::Terms {
                check!(
                    inside(rect_of(&t, "lbl_TermsAndConditions_Port"), p),
                    "the Terms page does not enclose the port note, {at}"
                );
                check!(
                    p.max.y <= row[0].1.min.y + 0.5,
                    "the Terms page runs into the command row, {at}"
                );
            }

            // At 900×600 each command button and the status strip, scrolled to, is painted
            // inside the clip of the wizard's scroll area and the viewport. `tsl_Status` gets a
            // text so that the strip paints one.
            if size == egui::vec2(900.0, 600.0) {
                h.state_mut().w.status = "Status.".into();
                h.run();
                let viewport = h.ctx.content_rect();
                for (role, text) in [
                    (Role::Button, "Back"),
                    (Role::Button, next),
                    (Role::Button, "Cancel"),
                    (Role::Label, "Status."),
                ] {
                    h.get_by_role_and_label(role, text).scroll_to_me();
                    h.run();
                    let r = h.get_by_role_and_label(role, text).rect();
                    let Some(clip) = painted_clip(&h, text) else {
                        fails.push(format!("{text} not painted, {at}"));
                        continue;
                    };
                    let mut shown = vec![(text, r)];
                    if text == "Status." {
                        let t = settled_trace(&mut h);
                        shown.push(("ss_Main", rect_of(&t, "ss_Main")));
                    }
                    for (what, r) in shown {
                        check!(
                            inside(r, clip) && inside(r, viewport),
                            "{what} {r:?} not visible: clip {clip:?}, viewport {viewport:?}, {at}"
                        );
                    }
                }
            }
        }
    }
    assert!(
        fails.is_empty(),
        "{} fit failures:\n{}",
        fails.len(),
        fails.join("\n")
    );
}

/// The identifiers of `src`: maximal runs of `[A-Za-z0-9_]`, comments included.
fn identifiers(src: &str) -> Vec<&str> {
    src.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .filter(|s| !s.is_empty())
        .collect()
}

/// No wizard map builds a tile layer itself: the wizard's map code never names the online
/// layer or its HTTP options and draws every map from the caller's `MapTiles` (the app passes
/// the main map's, D-046; `WizardState::show` passes `MapTiles::cache_only`). The three shared
/// map types build their layer only through the caller's `MapTiles` and never name the online
/// layer themselves. `gm_Callsign` is the shared `StationMap`: the wizard page names it and
/// builds no layer itself.
#[test]
fn wizard_maps_build_no_tile_layer_themselves() {
    const WIZARD: [(&str, &str); 5] = [
        (
            "wizard/mod.rs",
            include_str!("../src/ui/dialogs/wizard/mod.rs"),
        ),
        (
            "wizard/pages.rs",
            include_str!("../src/ui/dialogs/wizard/pages.rs"),
        ),
        (
            "wizard/coverage.rs",
            include_str!("../src/ui/dialogs/wizard/coverage.rs"),
        ),
        (
            "wizard/models.rs",
            include_str!("../src/ui/dialogs/wizard/models.rs"),
        ),
        (
            "wizard/user.rs",
            include_str!("../src/ui/dialogs/wizard/user.rs"),
        ),
    ];
    // `gm_Callsign` (the `StationMap`), `gm_Coverage` (the `AreaPreview`) and `gm_<M>` (the
    // `CoverageView`).
    const SHARED: [(&str, &str); 3] = [
        (
            "ui/station_map.rs",
            include_str!("../src/ui/station_map.rs"),
        ),
        (
            "options/general.rs",
            include_str!("../src/ui/options/general.rs"),
        ),
        (
            "options/coverage.rs",
            include_str!("../src/ui/options/coverage.rs"),
        ),
    ];
    const FORBIDDEN: [&str; 6] = [
        "tile_layer",
        "cached_tile_layer",
        "http_options",
        "HttpOptions",
        "HttpTiles",
        "HttpSource",
    ];
    for (file, src) in WIZARD.iter().chain(SHARED.iter()) {
        let ids = identifiers(src);
        for bad in FORBIDDEN {
            assert!(!ids.contains(&bad), "{file} names `{bad}`");
        }
    }
    for (file, src) in SHARED {
        assert!(
            identifiers(src).contains(&"MapTiles"),
            "{file} does not build its map from the caller's `MapTiles`"
        );
    }
    let user = identifiers(include_str!("../src/ui/dialogs/wizard/user.rs"));
    assert!(
        !user.contains(&"layer"),
        "wizard/user.rs builds a map layer itself"
    );
    // On code, not on the doc comments: the page draws `gm_Callsign` through the wizard's
    // `user_map`, which is a `StationMap`.
    let code = |src: &'static str| -> String {
        src.lines()
            .filter(|l| !l.trim_start().starts_with("//"))
            .collect::<Vec<_>>()
            .join("\n")
    };
    assert!(
        code(include_str!("../src/ui/dialogs/wizard/user.rs")).contains("st.user_map.show("),
        "wizard/user.rs does not draw `gm_Callsign` with the wizard's `user_map`"
    );
    assert!(
        code(include_str!("../src/ui/dialogs/wizard/mod.rs")).contains("user_map: StationMap,"),
        "the wizard's `user_map` is not a `StationMap`"
    );
    assert!(
        code(include_str!("../src/ui/dialogs/wizard/mod.rs"))
            .contains("pages::show(ui, st, rect, &tiles);"),
        "the wizard pages do not draw their maps from the caller's tiles"
    );
    assert!(
        code(include_str!("../src/app/shell.rs")).contains("w.show_with(ui, tiles)"),
        "the app does not hand the wizard the main map's tiles"
    );
}

#[test]
fn identifiers_match_whole_words() {
    let ids = identifiers("tiles::cached_tile_layer(x); // has_tile_layer, a-tile_layer!");
    assert_eq!(
        ids,
        [
            "tiles",
            "cached_tile_layer",
            "x",
            "has_tile_layer",
            "a",
            "tile_layer"
        ]
    );
    assert!(!identifiers("cached_tile_layer has_tile_layer").contains(&"tile_layer"));
    assert!(identifiers("use crate::tiles::{tile_layer};").contains(&"tile_layer"));
}

/// Click the number box labelled `caption`, select its text and type `text` one key per frame,
/// as a user does; no Enter.
fn type_keys(
    h: &mut Harness<'static, Wiz>,
    role: egui::accesskit::Role,
    caption: &str,
    text: &str,
) {
    h.get_by_role_and_label(role, caption).click();
    h.run();
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.run();
    for key in text.chars() {
        h.get_all_by_role(role)
            .find(|n| n.accesskit_node().is_focused())
            .unwrap_or_else(|| panic!("{caption} has focus"))
            .type_text(&key.to_string());
        h.run();
    }
}

/// The area boxes judge the typed number as a whole, once it is committed (Enter, focus loss),
/// like the C# `NumericUpDown`, never each partial number.
#[test]
fn coverage_bounds_typed_key_by_key_are_judged_whole() {
    use egui::accesskit::Role;
    let max_lat = COVERAGE_BOXES[1].1;
    let min_lat = COVERAGE_BOXES[0].1;

    // "5" alone is below the minimum 35; "50" is not.
    let mut h = harness(WizardPage::Coverage, egui::vec2(1366.0, 768.0), 1.0, |w| {
        w.draft.area.min_lat = 35.0;
        w.draft.area.max_lat = 60.0;
    });
    h.run();
    type_keys(&mut h, Role::SpinButton, max_lat, "50");
    assert_eq!(h.state().w.draft.area.max_lat, 60.0, "not committed yet");
    h.key_press(egui::Key::Enter);
    h.run();
    assert_eq!(h.state().w.draft.area.max_lat, 50.0);
    assert_eq!(h.state().w.draft.area.min_lat, 35.0);

    // "6" alone is below the maximum 55; "60" is not, so the minimum stays 40.
    let mut h = harness(WizardPage::Coverage, egui::vec2(1366.0, 768.0), 1.0, |w| {
        w.draft.area.min_lat = 40.0;
        w.draft.area.max_lat = 55.0;
    });
    h.run();
    type_keys(&mut h, Role::SpinButton, min_lat, "60");
    h.key_press(egui::Key::Enter);
    h.run();
    assert_eq!(h.state().w.draft.area.min_lat, 40.0, "min above max");
    assert_eq!(
        h.get_by_role_and_label(Role::SpinButton, min_lat)
            .accesskit_node()
            .numeric_value(),
        Some(40.0),
        "the box shows the draft again"
    );
}

/// A click on Next commits the box being typed into before Next judges the page.
#[test]
fn next_commits_the_typed_coverage_bound() {
    use egui::accesskit::Role;
    let max_lat = COVERAGE_BOXES[1].1;
    let min_lat = COVERAGE_BOXES[0].1;

    let mut h = harness(WizardPage::Coverage, egui::vec2(1366.0, 768.0), 1.0, |w| {
        w.draft.area.min_lat = 35.0;
        w.draft.area.max_lat = 60.0;
    });
    h.run();
    type_keys(&mut h, Role::SpinButton, max_lat, "50");
    click_button(&mut h, "Next");
    assert_eq!(h.state().w.draft.area.max_lat, 50.0);
    assert_eq!(h.state().w.page, WizardPage::Elevation);

    // A refused bound is dropped as a whole; Next is judged on the stored area.
    let mut h = harness(WizardPage::Coverage, egui::vec2(1366.0, 768.0), 1.0, |w| {
        w.draft.area.min_lat = 40.0;
        w.draft.area.max_lat = 55.0;
    });
    h.run();
    type_keys(&mut h, Role::SpinButton, min_lat, "60");
    click_button(&mut h, "Next");
    assert_eq!(h.state().w.draft.area.min_lat, 40.0);
    assert_eq!(h.state().w.draft.area.max_lat, 55.0);
    assert_eq!(h.state().w.page, WizardPage::Elevation);
}

/// After a call miss both boxes are empty (NaN); a minus typed first is kept, so a west or south
/// position typed key by key keeps its sign.
#[test]
fn empty_coordinate_keeps_a_typed_minus() {
    use egui::accesskit::Role;
    let mut h = user_harness(|w| {
        w.draft.my_lat = f64::NAN;
        w.draft.my_lon = f64::NAN;
    });
    h.run();
    type_keys(&mut h, Role::SpinButton, "Longitude:", "-75");
    h.key_press(egui::Key::Enter);
    h.run();
    assert_eq!(h.state().w.draft.my_lon, -75.0);
    assert!(
        h.state().w.draft.my_lat.is_nan(),
        "the other box is not edited"
    );
    type_keys(&mut h, Role::SpinButton, "Latitude:", "-33.5");
    h.key_press(egui::Key::Enter);
    h.run();
    assert_eq!(h.state().w.draft.my_lat, -33.5);
    assert_eq!(h.state().w.draft.my_lon, -75.0);
}

/// Passing over the empty boxes is no edit: the NaN position stays.
#[test]
fn tabbing_over_empty_coordinates_keeps_them_empty() {
    use egui::accesskit::Role;
    let mut h = user_harness(|w| {
        w.draft.my_lat = f64::NAN;
        w.draft.my_lon = f64::NAN;
    });
    h.run();
    h.get_by_role_and_label(Role::SpinButton, "Latitude:")
        .click();
    h.run();
    for _ in 0..3 {
        h.key_press(egui::Key::Tab);
        h.run();
    }
    let d = &h.state().w.draft;
    assert!(
        d.my_lat.is_nan() && d.my_lon.is_nan(),
        "{} {}",
        d.my_lat,
        d.my_lon
    );
}

/// One settled pass of `h`: its trace and its low-contrast texts outside the wizard maps (map
/// content) and the disabled widgets, against the panel fill.
fn wizard_low(h: &mut Harness<'static, Wiz>) -> (Vec<Entry>, Vec<LowText>) {
    let t = settled_trace(h);
    let mut skip: Vec<egui::Rect> = t
        .iter()
        .filter(|e| e.name.starts_with("gm_"))
        .map(|e| e.rect)
        .collect();
    skip.extend(disabled_rects(h));
    let base = h.ctx.global_style().visuals.panel_fill;
    let low = low_contrast(h.output(), base, &skip);
    (t, low)
}

#[test]
fn every_wizard_page_is_readable_in_dark_mode() {
    let mut low = Vec::new();
    for (page, name, ..) in WizardPage::ALL {
        let size = egui::vec2(1366.0, 768.0);
        let mut h = harness_in(egui::Theme::Dark, page, size, 1.0, page_setup(page));
        let (_, l) = wizard_low(&mut h);
        assert!(h.ctx.global_style().visuals.dark_mode, "{name}");
        low.extend(l.into_iter().map(|l| (name, l)));
    }
    assert!(low.is_empty(), "{low:#?}");
}

#[test]
fn every_wizard_page_keeps_its_layout_in_light_mode() {
    for (size, ppp) in RENDER_SETTINGS {
        for (page, name, ..) in WizardPage::ALL {
            let mut h = harness_in(egui::Theme::Light, page, size, ppp, page_setup(page));
            let t = settled_trace(&mut h);
            assert!(!h.ctx.global_style().visuals.dark_mode, "{name}");
            assert_subtree("FirstRunWizard", name, None, &t);
            assert_subtree("FirstRunWizard", "ss_Main", None, &t);
        }
    }
}

/// Replace the text of the focused-on-click text box labelled `caption` by `text`; the box
/// keeps the focus.
fn replace_text(h: &mut Harness<'static, Wiz>, caption: &str, text: &str) {
    use egui::accesskit::Role;
    h.get_by_role_and_label(Role::TextInput, caption).click();
    h.run();
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.run();
    h.key_press(egui::Key::Backspace);
    h.run();
    if !text.is_empty() {
        h.get_by_role_and_label(Role::TextInput, caption)
            .type_text(text);
        h.run();
    }
}

/// The call sign and locator boxes of the User page in every state of their text and fill.
#[test]
fn user_page_station_states_are_readable_in_dark_mode() {
    // (case, a position more precise than the locator, box caption, typed text)
    let cases = [
        ("valid locator, precise position", true, "", ""),
        ("valid locator, locator centre", false, "", ""),
        ("invalid locator", false, "Locator:", "JO50A!"),
        ("empty locator", false, "Locator:", ""),
        ("invalid call sign", false, "Callsign:", "TE1ST!"),
        ("empty call sign", false, "Callsign:", ""),
    ];
    let mut low = Vec::new();
    for (case, precise, caption, text) in cases {
        let mut h = harness_in(
            egui::Theme::Dark,
            WizardPage::User,
            egui::vec2(1366.0, 768.0),
            1.0,
            |w| {
                user_setup(w);
                if precise {
                    (w.draft.my_lat, w.draft.my_lon) = (50.01, 10.01);
                }
            },
        );
        h.run();
        if !caption.is_empty() {
            replace_text(&mut h, caption, text);
            let shown = if caption == "Locator:" {
                loc_text(&h)
            } else {
                h.state().w.draft.my_call.clone()
            };
            assert_eq!(shown, text, "{case}");
        }
        let (_, l) = wizard_low(&mut h);
        low.extend(l.into_iter().map(|l| (case, l)));
    }
    assert!(low.is_empty(), "{low:#?}");
}
