//! WinForms-style widgets: each draws itself at an explicit designer `rect`
//! (via [`egui::Ui::put`]) and records what it drew into the frame trace.
//!
//! The Designer control `name` is the recorded identity; the widget's own
//! egui label is the displayed text, so `egui_kittest` still finds widgets by
//! their (mnemonic-stripped) label.

use crate::ui::forms::dialog;
use crate::ui::forms::geometry::{split, Orientation, SPLITTER_WIDTH};
use crate::ui::forms::trace::{self, Kind};
use eframe::egui::{self, pos2, vec2, Color32, Rect, Sense};

/// Height reserved for a `group_box` title at the top of the frame.
const GROUP_TITLE_HEIGHT: f32 = 20.0;

/// Strip the WinForms mnemonic: `&&` renders a literal `&`, a lone `&`
/// marks the following character and is not shown.
fn strip_mnemonic(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c == '&' {
            if chars.clone().next() == Some('&') {
                chars.next();
                out.push('&');
            }
            // A lone '&' is a mnemonic marker and is dropped.
        } else {
            out.push(c);
        }
    }
    out
}

/// A plain text label placed at `rect`. Text in a fixed Designer rect must not
/// wrap: it renders on a single line and may extend to the right past `rect`
/// (WinForms labels auto-size the same way).
///
/// Like every text widget here, it records the galley it painted as a [`trace::Fit`]; the trace
/// rect stays `rect`.
pub fn label(ui: &mut egui::Ui, name: &str, text: &str, rect: Rect) -> egui::Response {
    let display = strip_mnemonic(text);
    trace::record(ui, name, Kind::Text, &display, rect);
    trace::painted(ui, name, Some(&display), |ui| {
        put_left(ui, rect, egui::Label::new(display.clone()).extend())
    })
}

/// A single-line label that elides with "…" instead of overflowing (for runtime
/// values in fixed rects).
pub fn label_truncated(ui: &mut egui::Ui, name: &str, text: &str, rect: Rect) -> egui::Response {
    let display = strip_mnemonic(text);
    trace::record(ui, name, Kind::Text, &display, rect);
    trace::painted(ui, name, Some(&display), |ui| {
        put_left(ui, rect, egui::Label::new(display.clone()).truncate())
    })
}

/// Place `widget` at `rect` with a top-left origin (the WinForms `Label`
/// `TextAlign = TopLeft`): the content starts at `rect.min` and grows or
/// truncates to the right. [`egui::Ui::put`] uses a centred layout that shifts
/// overflowing text left of `rect` and centres short values inside it.
pub fn put_left(ui: &mut egui::Ui, rect: Rect, widget: impl egui::Widget) -> egui::Response {
    ui.scope_builder(
        egui::UiBuilder::new()
            .max_rect(rect)
            .layout(egui::Layout::left_to_right(egui::Align::Min)),
        |ui| ui.add(widget),
    )
    .inner
}

/// Place the number field `drag` with `place` so that it leaves its value alone unless the user
/// typed into it.
///
/// A `DragValue` that gets keyboard focus (Tab or a click) turns into a text edit, and when it
/// loses focus it parses that text again and clamps the result to its range (egui 0.37
/// `drag_value.rs:532-547`). Without this, passing over a field rewrites a stored value outside
/// the range, or drops the decimals the field does not show. Here the text is parsed only when
/// the user typed, pasted or deleted while the field had focus, or when it differs from what the
/// field showed; typed text goes to `parse` and is clamped as before, also when it repeats the
/// shown text. `format` replaces the field's formatter (pass [`number_text`] for the egui
/// default) and `parse` its parser (pass [`egui_number`] for the egui default).
pub fn number_field<'a>(
    ui: &mut egui::Ui,
    drag: egui::DragValue<'a>,
    format: impl 'a + Fn(f64, std::ops::RangeInclusive<usize>) -> String,
    parse: impl 'a + Fn(&str) -> Option<f64>,
    place: impl FnOnce(&mut egui::Ui, egui::DragValue<'a>) -> egui::Response,
) -> egui::Response {
    use std::{cell::RefCell, rc::Rc};
    // Whether the user typed into the field since it got focus, from the frames before this one.
    let key = ui.next_auto_id().with("number_field_typed");
    let typed = ui.data(|d| d.get_temp::<bool>(key)).unwrap_or(false);
    // The formatter runs once per frame, before the text is parsed (`drag_value.rs:522`).
    let shown = Rc::new(RefCell::new(String::new()));
    let last = Rc::clone(&shown);
    let drag = drag
        .custom_formatter(move |value, decimals| {
            let text = format(value, decimals);
            last.borrow_mut().clone_from(&text);
            text
        })
        .custom_parser(move |text| {
            if !typed && text.trim() == shown.borrow().trim() {
                None
            } else {
                parse(text)
            }
        });
    let response = place(ui, drag);
    // A focused number field is a single-line text box: Enter in it is the dialog's Enter.
    dialog::note_single_line(ui.ctx(), response.id);
    // Kept after focus is lost: egui may parse the text in the frame after that. Gaining focus
    // starts afresh.
    if response.has_focus() {
        let typing = ui.input(|i| i.events.iter().any(is_typing));
        let typed = typing || (typed && !response.gained_focus());
        ui.data_mut(|d| d.insert_temp(key, typed));
    }
    response
}

/// Whether `event` changes the text of a focused text edit.
fn is_typing(event: &egui::Event) -> bool {
    use egui::{Event, ImeEvent, Key};
    matches!(
        event,
        Event::Text(_)
            | Event::Paste(_)
            | Event::Cut
            | Event::Ime(ImeEvent::Commit(_))
            | Event::AccessKitActionRequest(egui::accesskit::ActionRequest {
                action: egui::accesskit::Action::ReplaceSelectedText,
                ..
            })
            | Event::Key {
                key: Key::Backspace | Key::Delete,
                pressed: true,
                ..
            }
    )
}

/// The egui default number text (`Style::number_formatter`, which this app does not change).
pub fn number_text(value: f64, decimals: std::ops::RangeInclusive<usize>) -> String {
    egui::emath::format_with_decimals_in_range(value, decimals)
}

/// The egui default number parser: whitespace ignored, U+2212 read as minus.
pub fn egui_number(text: &str) -> Option<f64> {
    let text: String = text
        .chars()
        .filter(|c| !c.is_whitespace())
        .map(|c| if c == '\u{2212}' { '-' } else { c })
        .collect();
    text.parse::<f64>().ok()
}

/// A docked `StatusStrip` `strip` at `rect` with its one `ToolStripStatusLabel` `label`: a line
/// along the top edge, and `text` on one line at `rect.min + (4, 2.5)`, 17 pt high and truncated
/// to the strip, with the full text as hover text when it is not empty. A dialog places the strip
/// docked Bottom at `[0, h−22] w×22` of its client.
pub fn status_strip(ui: &mut egui::Ui, strip: &str, label: &str, text: &str, rect: Rect) {
    status_strip_with(ui, strip, label, text, &[], rect);
}

/// [`status_strip`] with further, empty `ToolStripStatusLabel`s `empty` after `label`: each is
/// recorded with no width at the right end of the strip (`Spring` is off, so an empty label
/// takes no room).
pub fn status_strip_with(
    ui: &mut egui::Ui,
    strip: &str,
    label: &str,
    text: &str,
    empty: &[&str],
    rect: Rect,
) {
    ui.painter().hline(
        rect.x_range(),
        rect.min.y,
        ui.visuals().widgets.noninteractive.bg_stroke,
    );
    trace::scope(ui, strip, rect, |ui| {
        let at = Rect::from_min_size(rect.min + vec2(4.0, 2.5), vec2(rect.width() - 8.0, 17.0));
        let response = label_truncated(ui, label, text, at);
        if !text.is_empty() {
            response.on_hover_text(text);
        }
        let end = pos2(rect.max.x - 4.0, rect.min.y + 2.5);
        for name in empty {
            trace::record(
                ui,
                name,
                Kind::Text,
                "",
                Rect::from_min_size(end, vec2(0.0, 17.0)),
            );
        }
    });
}

/// A `PercentageControl` (`PercentageControl.cs:19-23`): 0..=1, dragged in steps of 0.01, shown
/// as a whole percentage ([`percent_text`], `Text = Value.ToString("0%")`). A typed text goes
/// through [`parse_percent`] and is clamped to `0..=1` in `f64` before it is stored, so a huge
/// finite number cannot overflow the `f32`; a text that does not parse leaves `*value` alone. A
/// stored value outside the range, or between whole percentages, is shown as is and kept until
/// the user types (see [`number_field`]).
pub fn percentage_field(
    ui: &mut egui::Ui,
    name: &str,
    value: &mut f32,
    rect: Rect,
) -> egui::Response {
    trace::record(ui, name, Kind::Text, "", rect);
    let drag = egui::DragValue::from_get_set(|edit| {
        if let Some(edit) = edit.filter(|edit| edit.is_finite()) {
            *value = edit.clamp(0.0, 1.0) as f32;
        }
        f64::from(*value)
    })
    .range(0.0..=1.0)
    .speed(0.01)
    .clamp_existing_to_range(false)
    .min_size(rect.size());
    number_field(
        ui,
        drag,
        // `v` is the stored `f32` widened to `f64`, so narrowing it back is exact; only on the
        // frame of a drag or arrow step is it the stepped value, a whole percentage either way.
        |v, _| percent_text(v as f32),
        parse_percent,
        |ui, w| ui.put(rect, w),
    )
}

/// The `PercentageControl` text, `Value.ToString("0%")`: the value as a whole percentage,
/// computed in `f64` so that an `f32` near a half percent rounds as its exact value. Rust `round`
/// rounds half away from zero, like .NET.
pub fn percent_text(v: f32) -> String {
    format!("{}%", (f64::from(v) * 100.0).round())
}

/// A typed `PercentageControl` text, trimmed: with a `%` suffix the number before it divided by
/// 100 ("30%" and "30 %" give 0.3), without it the bare number is the fraction ("0.3" gives 0.3,
/// "30" gives 30.0). A text that does not parse, or a non-finite result, gives `None`.
pub fn parse_percent(text: &str) -> Option<f64> {
    let text = text.trim();
    let value = match text.strip_suffix('%') {
        Some(pct) => pct.trim().parse::<f64>().ok().map(|v| v / 100.0),
        None => text.parse::<f64>().ok(),
    }?;
    value.is_finite().then_some(value)
}

/// Place the single-line text edit `edit` at `rect` and register it with the dialog key router
/// ([`dialog::note_single_line`]): Enter in it is the dialog's Enter (the WinForms
/// `AcceptButton`), as in a `TextBox` with `Multiline = false`. Every single-line text box of the
/// forms goes through here; a multi-line editor never does, so Enter there is a newline.
pub fn single_line(ui: &mut egui::Ui, rect: Rect, edit: egui::TextEdit<'_>) -> egui::Response {
    let response = ui.put(rect, edit);
    dialog::note_single_line(ui.ctx(), response.id);
    response
}

/// A single-line `TextBox` at its Designer `rect` (see [`single_line`]).
pub fn text_box(ui: &mut egui::Ui, name: &str, value: &mut String, rect: Rect) -> egui::Response {
    trace::record(ui, name, Kind::Text, "", rect);
    single_line(
        ui,
        rect,
        egui::TextEdit::singleline(value)
            .desired_width(rect.width())
            .min_size(rect.size()),
    )
}

/// A push button placed at `rect`.
pub fn button(ui: &mut egui::Ui, name: &str, text: &str, rect: Rect) -> egui::Response {
    let display = strip_mnemonic(text);
    trace::record(ui, name, Kind::Text, &display, rect);
    trace::painted(ui, name, None, |ui| {
        ui.put(rect, egui::Button::new(display.clone()))
    })
}

/// A push button at its Designer `rect` on one line, grown to the right to fit its egui text
/// (never below the Designer size, D-004). It records its painted text.
pub fn grown_button(ui: &mut egui::Ui, name: &str, text: &str, rect: Rect) -> egui::Response {
    let galley = ui.painter().layout_no_wrap(
        text.to_owned(),
        egui::TextStyle::Button.resolve(ui.style()),
        Color32::WHITE,
    );
    let width = galley.size().x.ceil() + 2.0 * ui.spacing().button_padding.x;
    let rect = Rect::from_min_size(rect.min, vec2(width.max(rect.width()), rect.height()));
    trace::record(ui, name, Kind::Text, text, rect);
    trace::painted(ui, name, None, |ui| {
        put_left(
            ui,
            rect,
            egui::Button::new(text)
                .wrap_mode(egui::TextWrapMode::Extend)
                .min_size(rect.size()),
        )
    })
}

/// A WinForms `AutoSize` label at its Designer `rect`: one line, its rect the Designer size
/// grown to fit the egui text (never below it, D-004). The text is in the body font if it then
/// ends before `right` (the screen x of the control to its right), else in the small font. It
/// records its painted text.
pub fn auto_label(
    ui: &mut egui::Ui,
    name: &str,
    text: &str,
    rect: Rect,
    right: f32,
) -> egui::Response {
    let measure = |style: egui::TextStyle| {
        ui.painter()
            .layout_no_wrap(text.to_owned(), style.resolve(ui.style()), Color32::WHITE)
            .size()
    };
    let body = measure(egui::TextStyle::Body);
    let (rich, galley) = if rect.left() + body.x <= right - 2.0 {
        (egui::RichText::new(text), body)
    } else {
        (
            egui::RichText::new(text).small(),
            measure(egui::TextStyle::Small),
        )
    };
    let rect = Rect::from_min_size(rect.min, rect.size().max(galley.ceil()));
    trace::record(ui, name, Kind::Text, text, rect);
    trace::painted(ui, name, Some(text), |ui| {
        put_left(ui, rect, egui::Label::new(rich).extend())
    })
}

/// A WinForms `AutoSize` check box at its Designer `rect` on one line: its rect is the Designer
/// size grown to fit the egui text (never below it, D-004), at most to `right` (the screen x it
/// must end before); a text that is still too wide is elided with the full text on hover (the C#
/// has no tooltips, so a text that fits has none). The text is measured in `TextStyle::Body`,
/// the font egui 0.37 paints a `Checkbox` with (`theme/default_style.rs`). It records its painted
/// text.
pub fn grown_checkbox(
    ui: &mut egui::Ui,
    name: &str,
    text: &str,
    value: &mut bool,
    rect: Rect,
    right: f32,
) -> egui::Response {
    let spacing = ui.spacing();
    let icon = spacing.icon_width + spacing.icon_spacing + spacing.button_padding.x * 2.0;
    let galley = ui.painter().layout_no_wrap(
        text.to_owned(),
        egui::TextStyle::Body.resolve(ui.style()),
        Color32::WHITE,
    );
    let max = (right - rect.left()).max(rect.width());
    let wanted = galley.size().x.ceil() + icon;
    let elided = wanted > max;
    let width = wanted.clamp(rect.width(), max);
    let rect = Rect::from_min_size(rect.min, vec2(width, rect.height()));
    trace::record(ui, name, Kind::Text, text, rect);
    trace::painted(ui, name, Some(text), |ui| {
        ui.scope_builder(
            egui::UiBuilder::new()
                .max_rect(rect)
                .layout(egui::Layout::left_to_right(egui::Align::Min)),
            |ui| {
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
                let response = ui.add(egui::Checkbox::new(value, text));
                if elided {
                    response.on_hover_text(text)
                } else {
                    response
                }
            },
        )
        .inner
    })
}

/// A push button with a fixed background fill (the WinForms `BackColor`) in the theme of `ui`.
pub fn button_fill(
    ui: &mut egui::Ui,
    name: &str,
    text: &str,
    rect: Rect,
    fill: crate::ui::palette::Pair,
) -> egui::Response {
    let display = strip_mnemonic(text);
    let fill = fill.of(ui);
    trace::record(ui, name, Kind::Text, &display, rect);
    trace::painted(ui, name, None, |ui| {
        ui.put(rect, egui::Button::new(display.clone()).fill(fill))
    })
}

/// A checkbox placed at `rect`.
pub fn checkbox(
    ui: &mut egui::Ui,
    name: &str,
    text: &str,
    value: &mut bool,
    rect: Rect,
) -> egui::Response {
    let display = strip_mnemonic(text);
    trace::record(ui, name, Kind::Text, &display, rect);
    trace::painted(ui, name, None, |ui| {
        ui.put(rect, egui::Checkbox::new(value, display.clone()))
    })
}

/// A radio button placed at `rect`, left-aligned like [`label`] (see [`put_left`]).
pub fn radio(
    ui: &mut egui::Ui,
    name: &str,
    text: &str,
    selected: bool,
    rect: Rect,
) -> egui::Response {
    let display = strip_mnemonic(text);
    trace::record(ui, name, Kind::Text, &display, rect);
    trace::painted(ui, name, None, |ui| {
        put_left(ui, rect, egui::RadioButton::new(selected, display.clone()))
    })
}

/// A titled group box around `rect`; `f` draws its contents.
pub fn group_box<R>(
    ui: &mut egui::Ui,
    name: &str,
    title: &str,
    rect: Rect,
    f: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let display = strip_mnemonic(title);

    // Draw a visible frame around the group. Soften corners in Liquid Glass mode
    // while keeping exact 0 px Designer corners in Classic mode.
    let radius = if as_glass::popup::active_material(ui.ctx()).is_some() {
        6.0
    } else {
        0.0
    };
    ui.painter().rect_stroke(
        rect,
        radius,
        ui.visuals().widgets.noninteractive.bg_stroke,
        egui::StrokeKind::Inside,
    );

    // The title sits at the top of the frame. Placed directly (not through
    // [`label`]) so only the `Container` entry is recorded for the group.
    if !display.is_empty() {
        let title_rect = Rect::from_min_size(
            rect.min + vec2(8.0, 0.0),
            vec2((rect.width() - 8.0).max(0.0), GROUP_TITLE_HEIGHT),
        );
        trace::painted(ui, name, Some(&display), |ui| {
            ui.put(title_rect, egui::Label::new(display.clone()))
        });
    }

    // Run the body in a child `Ui` bounded (and clipped) to the group rect.
    trace::scope_with_text(ui, name, &display, rect, |ui| scoped(ui, rect, f))
}

/// A tab control: the `pages` (`(name, text)`) are selectable tabs along the
/// top of `rect`; the active page's `body` runs in a child `Ui` scoped to the
/// content rect below the tab strip (which wraps onto additional rows when the
/// next header would pass `rect.max.x`).
pub fn tab_control(
    ui: &mut egui::Ui,
    name: &str,
    rect: Rect,
    pages: &[(&str, &str)],
    selected: &mut usize,
    body: impl FnOnce(&mut egui::Ui, usize),
) {
    tab_control_with_guard(ui, name, rect, pages, selected, |_| true, body);
}

/// Like [`tab_control`], with the option to refuse a click before drawing its page.
pub fn tab_control_with_selection(
    ui: &mut egui::Ui,
    name: &str,
    rect: Rect,
    pages: &[(&str, &str)],
    selected: &mut usize,
    allow_change: bool,
    body: impl FnOnce(&mut egui::Ui, usize),
) {
    tab_control_with_guard(ui, name, rect, pages, selected, move |_| allow_change, body);
}

/// Like [`tab_control`], but each click on tab `i` is refused unless `allow(i)`
/// accepts the switch. The active page's body always runs.
pub fn tab_control_with_guard(
    ui: &mut egui::Ui,
    name: &str,
    rect: Rect,
    pages: &[(&str, &str)],
    selected: &mut usize,
    allow: impl FnMut(usize) -> bool,
    body: impl FnOnce(&mut egui::Ui, usize),
) {
    trace::scope(ui, name, rect, |ui| {
        let content_rect = tab_strip(ui, rect, pages, selected, allow);
        tab_body(ui, pages, *selected, content_rect, body);
    });
}

/// Like [`tab_control`], but a click never changes the selection: the strip and the body of
/// page `selected` are drawn as by [`tab_control_with_guard`], and the index of a clicked tab
/// other than `selected` is returned, so the caller switches pages after the draw (where it
/// may hold `&mut self`). The destination page draws on the next frame.
pub fn tab_control_deferred(
    ui: &mut egui::Ui,
    name: &str,
    rect: Rect,
    pages: &[(&str, &str)],
    selected: usize,
    body: impl FnOnce(&mut egui::Ui, usize),
) -> Option<usize> {
    let mut clicked = None;
    trace::scope(ui, name, rect, |ui| {
        let mut current = selected;
        let content_rect = tab_strip(ui, rect, pages, &mut current, |i| {
            clicked = Some(i);
            false
        });
        tab_body(ui, pages, selected, content_rect, body);
    });
    clicked
}

/// The tab headers along the top of `rect`, wrapping onto additional rows when the next header
/// would pass `rect.max.x`. A click on tab `i` other than `*selected` selects it if `allow(i)`
/// accepts. Returns the content rect below the strip.
fn tab_strip(
    ui: &mut egui::Ui,
    rect: Rect,
    pages: &[(&str, &str)],
    selected: &mut usize,
    mut allow: impl FnMut(usize) -> bool,
) -> Rect {
    const TAB_HEIGHT: f32 = 24.0;
    let mut x = rect.min.x;
    let mut y = rect.min.y;
    for (i, (page_name, text)) in pages.iter().enumerate() {
        let display = strip_mnemonic(text);
        let width = tab_width(ui, &display);
        if x > rect.min.x && x + width > rect.max.x {
            // Wrap onto a new header row instead of overflowing.
            x = rect.min.x;
            y += TAB_HEIGHT;
        }
        let header = Rect::from_min_size(pos2(x, y), vec2(width, TAB_HEIGHT));
        trace::record(ui, page_name, Kind::Text, &display, header);
        let response = ui.put(header, egui::Button::selectable(*selected == i, display));
        // A click on the already-selected tab is not a switch: skip the guard so
        // a no-op re-click cannot spuriously run departing-page validation.
        if response.clicked() && *selected != i && allow(i) {
            *selected = i;
        }
        x += width;
    }
    // Clamp so a control shorter than the tab strip never yields an inverted
    // (negative-height) content rect.
    let content_top = (y + TAB_HEIGHT).min(rect.max.y);
    Rect::from_min_max(pos2(rect.min.x, content_top), rect.max)
}

/// The page `active`, recorded as a container at `[.., name, page_name]`, with its body run in
/// a rect-scoped child Ui of `content_rect`.
fn tab_body(
    ui: &mut egui::Ui,
    pages: &[(&str, &str)],
    active: usize,
    content_rect: Rect,
    body: impl FnOnce(&mut egui::Ui, usize),
) {
    if let Some((page_name, _)) = pages.get(active) {
        trace::scope(ui, page_name, content_rect, |ui| {
            scoped(ui, content_rect, |ui| body(ui, active));
        });
    }
}

/// A `SplitContainer`: splits `rect` into two panels at `*distance` and runs
/// `first` / `second` in each. The splitter bar between them is draggable and
/// updates `*distance` (clamped as in [`split`]).
///
/// Records a `Container` for `name` (the whole area) and scoped `Container`s
/// for `<name>.Panel1` and `<name>.Panel2`.
pub fn split_container(
    ui: &mut egui::Ui,
    name: &str,
    orientation: Orientation,
    distance: &mut f32,
    rect: Rect,
    first: impl FnOnce(&mut egui::Ui),
    second: impl FnOnce(&mut egui::Ui),
) {
    let mut first = Some(first);
    let mut second = Some(second);
    split_panels(ui, name, orientation, distance, rect, |ui, idx| {
        if idx == 0 {
            first.take().expect("Panel1 is drawn once")(ui);
        } else {
            second.take().expect("Panel2 is drawn once")(ui);
        }
    });
}

/// Draw both panels via a single callback so they can share a mutable borrow.
/// Returns true when a drag supplies a new splitter distance.
pub(crate) fn split_panels(
    ui: &mut egui::Ui,
    name: &str,
    orientation: Orientation,
    distance: &mut f32,
    rect: Rect,
    mut body: impl FnMut(&mut egui::Ui, usize),
) -> bool {
    let (panel1, panel2) = split(rect, orientation, *distance);

    // The splitter is the gap `split` leaves between the panels.
    let splitter = splitter_rect(rect, panel1, panel2, orientation);
    let response = ui.interact(
        splitter,
        ui.scope_id().with(name).with("splitter"),
        Sense::drag(),
    );
    let drag_pointer = response
        .interact_pointer_pos()
        .filter(|_| response.dragged());
    if let Some(pointer) = drag_pointer {
        let new_distance = match orientation {
            Orientation::Vertical => pointer.x - rect.min.x - SPLITTER_WIDTH * 0.5,
            Orientation::Horizontal => pointer.y - rect.min.y - SPLITTER_WIDTH * 0.5,
        };
        let extent = match orientation {
            Orientation::Vertical => rect.width(),
            Orientation::Horizontal => rect.height(),
        };
        *distance = new_distance.clamp(0.0, (extent - SPLITTER_WIDTH).max(0.0));
    }
    let splitter_color = if response.dragged() || response.hovered() {
        ui.visuals().widgets.active.bg_fill
    } else {
        ui.visuals().widgets.noninteractive.bg_stroke.color
    };
    ui.painter().rect_filled(splitter, 0.0, splitter_color);

    if trace::is_enabled(ui.ctx()) {
        trace::scope(ui, name, rect, |ui| {
            trace::scope(ui, &format!("{name}.Panel1"), panel1, |ui| {
                scoped(ui, panel1, |ui| body(ui, 0));
            });
            trace::scope(ui, &format!("{name}.Panel2"), panel2, |ui| {
                scoped(ui, panel2, |ui| body(ui, 1));
            });
        });
    } else {
        // Tracing off: run the panels directly, with no panel-name allocation.
        scoped(ui, panel1, |ui| body(ui, 0));
        scoped(ui, panel2, |ui| body(ui, 1));
    }
    drag_pointer.is_some()
}

/// Run `f` in a fresh child `Ui` bounded (and clipped) to `rect`, so the body
/// can read its panel via `ui.max_rect()` and cannot paint outside `rect`.
pub(crate) fn scoped<R>(ui: &mut egui::Ui, rect: Rect, f: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect));
    child.shrink_clip_rect(rect);
    f(&mut child)
}

/// The gap between the two panels of a split container.
fn splitter_rect(area: Rect, panel1: Rect, panel2: Rect, orientation: Orientation) -> Rect {
    match orientation {
        Orientation::Vertical => Rect::from_min_max(
            pos2(panel1.max.x, area.min.y),
            pos2(panel2.min.x, area.max.y),
        ),
        Orientation::Horizontal => Rect::from_min_max(
            pos2(area.min.x, panel1.max.y),
            pos2(area.max.x, panel2.min.y),
        ),
    }
}

/// The natural width of a tab header: text plus the button padding.
fn tab_width(ui: &egui::Ui, text: &str) -> f32 {
    let font = egui::TextStyle::Button.resolve(ui.style());
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font, egui::Color32::WHITE);
    galley.size().x + 2.0 * ui.spacing().button_padding.x
}
