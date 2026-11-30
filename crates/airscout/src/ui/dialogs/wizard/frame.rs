//! The AeroWizard chrome of `sw_FirstRun` (title, step list, page header, Back, Next or Finish,
//! Cancel) and the status strip `ss_Main`, drawn at the Designer client of `FirstRunWizard`.

use super::{pages, WizardAction, WizardPage, WizardState};
use crate::ui::forms::geometry::designer_rect;
use crate::ui::forms::{trace, widgets};
use eframe::egui::{
    self, pos2, vec2, Align, Button, CentralPanel, Layout, Rect, RichText, ScrollArea, Sense, Ui,
    UiBuilder,
};

/// The form's client (`FirstRunWizard.Designer.cs:1212`).
const CLIENT: [i32; 2] = [834, 561];
/// `sw_FirstRun`, docked Fill above the status strip.
const WIZARD: [i32; 2] = [834, 539];
/// `ss_Main`, docked Bottom.
const STATUS_ORIGIN: [i32; 2] = [0, 539];
const STATUS_SIZE: [i32; 2] = [834, 22];
/// The AeroWizard title band.
const TITLE_HEIGHT: f32 = 32.0;
/// `StepListWidth` (`FirstRunWizard.Designer.cs:154`).
const STEP_LIST_WIDTH: f32 = 200.0;
const STEP_ROW_HEIGHT: f32 = 22.0;
/// The header label with the page `Text`.
const HEADER_ORIGIN: [i32; 2] = [224, 40];
const HEADER_SIZE: [i32; 2] = [586, 28];
/// Where every page body starts.
pub(super) const PAGE_ORIGIN: [i32; 2] = [224, 72];
/// The top of the command row.
const COMMAND_TOP: f32 = 506.0;
const BACK_ORIGIN: [i32; 2] = [566, 506];
const NEXT_ORIGIN: [i32; 2] = [651, 506];
const CANCEL_ORIGIN: [i32; 2] = [744, 506];
const BUTTON_SIZE: [i32; 2] = [80, 23];

/// Draw the wizard client centred in the window (it scrolls below the client size, D-005), with
/// `body` drawing the current page in its rect; the button the user pressed.
pub(super) fn frame(
    ui: &mut Ui,
    st: &mut WizardState,
    body: impl FnOnce(&mut Ui, &mut WizardState, Rect),
) -> WizardAction {
    let mut action = WizardAction::None;
    CentralPanel::default().show(ui, |ui| {
        ScrollArea::both()
            .id_salt("wizard_scroll")
            .auto_shrink(false)
            .show(ui, |ui| {
                let size = vec2(CLIENT[0] as f32, CLIENT[1] as f32);
                let (area, _) =
                    ui.allocate_exact_size(size.max(ui.available_size()), Sense::hover());
                let min = area.center() - size / 2.0;
                let client = Rect::from_min_size(pos2(min.x.round(), min.y.round()), size);
                trace::record_window(ui, client);
                let sw = designer_rect(client, [0, 0], WIZARD);
                trace::scope(ui, "sw_FirstRun", sw, |ui| {
                    chrome(ui, st, sw);
                    let page = st.page;
                    let rect = designer_rect(sw, PAGE_ORIGIN, pages::size(page));
                    trace::scope(ui, page.name(), rect, |ui| {
                        widgets::scoped(ui, rect, |ui| body(ui, st, rect));
                    });
                    action = commands(ui, st, sw);
                });
                widgets::status_strip(
                    ui,
                    "ss_Main",
                    "tsl_Status",
                    &st.status,
                    designer_rect(client, STATUS_ORIGIN, STATUS_SIZE),
                );
            });
    });
    action
}

/// The untraced AeroWizard internals: title, step list and page header.
fn chrome(ui: &mut Ui, st: &WizardState, sw: Rect) {
    let stroke = ui.visuals().widgets.noninteractive.bg_stroke;
    let title = Rect::from_min_size(sw.min, vec2(sw.width(), TITLE_HEIGHT));
    ui.scope_builder(
        UiBuilder::new()
            .max_rect(title.shrink2(vec2(8.0, 0.0)))
            .layout(Layout::left_to_right(Align::Center)),
        |ui| ui.label(RichText::new("Welcome to AirScout").heading()),
    );
    ui.painter().hline(sw.x_range(), title.max.y, stroke);

    // The step list: one row per page that is not suppressed, the current one strong
    // (`StepList.cs:162-192`).
    let list = Rect::from_min_max(
        pos2(sw.min.x, title.max.y),
        pos2(sw.min.x + STEP_LIST_WIDTH, sw.min.y + COMMAND_TOP - 4.0),
    );
    let mut y = list.min.y + 8.0;
    for (page, _, _, step) in WizardPage::ALL {
        if st.suppressed(page) {
            continue;
        }
        let row = Rect::from_min_size(
            pos2(list.min.x + 12.0, y),
            vec2(list.width() - 20.0, STEP_ROW_HEIGHT),
        );
        let mut text = one_line_fit(ui, step, row.width());
        if page == st.page {
            text = text.strong();
        }
        widgets::put_left(ui, row, egui::Label::new(text));
        y += STEP_ROW_HEIGHT;
    }
    ui.painter().vline(list.max.x, list.y_range(), stroke);
    ui.painter().hline(sw.x_range(), list.max.y, stroke);

    let header = designer_rect(sw, HEADER_ORIGIN, HEADER_SIZE);
    widgets::put_left(
        ui,
        header,
        egui::Label::new(RichText::new(st.page.text()).heading()),
    );
}

/// `text` in the body font if it fits `width` on one line, else in the small font.
fn one_line_fit(ui: &Ui, text: &str, width: f32) -> RichText {
    let font = egui::TextStyle::Body.resolve(ui.style());
    let w = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font, egui::Color32::WHITE)
        .size()
        .x;
    if w <= width {
        RichText::new(text)
    } else {
        RichText::new(text).small()
    }
}

/// Back, Next (or Finish on the last page) and Cancel. Back is disabled on the first page; Next
/// and Finish are disabled while the page refuses them, and the hover text says why (plan
/// Decision 3).
fn commands(ui: &mut Ui, st: &mut WizardState, sw: Rect) -> WizardAction {
    let mut action = WizardAction::None;
    let first = st.is_first();
    let back = designer_rect(sw, BACK_ORIGIN, BUTTON_SIZE);
    if ui
        .put(back, |ui: &mut Ui| {
            ui.add_enabled(!first, Button::new("Back"))
        })
        .clicked()
    {
        st.back();
    }
    // One button, "Finish" on the last page (`WizardPageContainer.cs:551-554`); both run
    // `next`, which ends the wizard on the last page.
    let next = designer_rect(sw, NEXT_ORIGIN, BUTTON_SIZE);
    let label = if st.page == WizardPage::Finish {
        "Finish"
    } else {
        "Next"
    };
    let refusal = st.next_refusal();
    let enabled = refusal.is_none();
    let mut response = ui.put(next, |ui: &mut Ui| {
        ui.add_enabled(enabled, Button::new(label))
    });
    if let Some(reason) = refusal {
        response = response.on_disabled_hover_text(reason);
    }
    if response.clicked() {
        if let Ok(a) = st.next() {
            action = a;
        }
    }
    let cancel = designer_rect(sw, CANCEL_ORIGIN, BUTTON_SIZE);
    if ui.put(cancel, Button::new("Cancel")).clicked() {
        action = WizardAction::Cancel;
    }
    action
}
