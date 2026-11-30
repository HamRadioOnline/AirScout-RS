//! Validation of the Options draft and the field helpers the tabs share.

use super::{cat, network, speclab, track};
use crate::ui::forms::trace::{self, Kind};
use crate::ui::forms::widgets;
use as_geo::latlon::GRect;
use as_settings::{Area, Settings};
use eframe::egui::{self, emath::Numeric, Rect, RichText};
use std::ops::RangeInclusive;

fn positive(x: f64) -> bool {
    x > 0.0
}

fn non_negative(x: f64) -> bool {
    x >= 0.0
}

/// Reasons the draft cannot be applied; empty if it is valid.
pub fn validate(s: &Settings) -> Vec<String> {
    let mut e = validate_area(s);
    e.extend(validate_planes(s));
    let b = &s.background;
    if b.update_periodically && b.update_period_min == 0 {
        e.push("Database: the update period must be at least 1 minute".to_string());
    }
    if !non_negative(s.gui.alarm_distance_km) {
        e.push("Alarm: the distance must not be negative".to_string());
    }
    if !positive(s.path_max_length_km) {
        e.push("Path: the maximum length must be above 0 km".to_string());
    }
    for (band, bs) in &s.band_settings {
        if !positive(bs.k_factor) {
            e.push(format!("Path {}: K-Factor must be above 0", band.name()));
        }
    }
    e.extend(network::validate(s));
    e.extend(speclab::validate(s));
    e.extend(track::validate(s));
    e.extend(cat::validate(s));
    e
}

/// The Planes page allows equal minimum and maximum altitudes (OptionsDlg.cs:2215).
pub(super) fn validate_planes(s: &Settings) -> Option<String> {
    (s.planes_max_alt_m < s.planes_min_alt_m)
        .then(|| "MaxAlt must be greater than MinAlt.".to_string())
}

/// Reasons the area of interest is invalid under the strict Options rule (`min < max`).
/// The first-run wizard accepts equal bounds and uses [`validate_area_bounds_inclusive`].
pub fn validate_area(s: &Settings) -> Vec<String> {
    validate_area_bounds(&s.area)
}

/// Reasons an [`Area`]'s bounds are invalid; empty if it is a proper rectangle.
pub fn validate_area_bounds(a: &Area) -> Vec<String> {
    let mut e = Vec::new();
    if !(-90.0..=90.0).contains(&a.min_lat) || !(-90.0..=90.0).contains(&a.max_lat) {
        e.push("Area: latitude must be within -90..90".to_string());
    } else if a.min_lat.partial_cmp(&a.max_lat) != Some(std::cmp::Ordering::Less) {
        e.push("Area: min latitude must be below max latitude".to_string());
    }
    if !(-180.0..=180.0).contains(&a.min_lon) || !(-180.0..=180.0).contains(&a.max_lon) {
        e.push("Area: longitude must be within -180..180".to_string());
    } else if a.min_lon.partial_cmp(&a.max_lon) != Some(std::cmp::Ordering::Less) {
        e.push("Area: min longitude must be below max longitude".to_string());
    }
    e
}

/// The area of interest as a [`GRect`], or `None` when its bounds are invalid.
pub(crate) fn covered_area(a: &Area) -> Option<GRect> {
    if !validate_area_bounds(a).is_empty() {
        return None;
    }
    Some(GRect::new(a.min_lat, a.min_lon, a.max_lat, a.max_lon))
}

/// Like [`covered_area`], but equal minimum and maximum bounds are a valid (degenerate) area:
/// the first-run wizard stores `min <= max` (`ud_*_ValueChanged`, `FirstRunWizard.cs:258-292`)
/// and draws and fits that area (`UpdateCoverage`, `:237-252`). The Options validation
/// ([`validate_area_bounds`]) is unchanged.
pub(crate) fn covered_area_inclusive(a: &Area) -> Option<GRect> {
    validate_area_bounds_inclusive(a)
        .is_empty()
        .then(|| GRect::new(a.min_lat, a.min_lon, a.max_lat, a.max_lon))
}

/// Like [`validate_area_bounds`], but equal minimum and maximum bounds are valid: the rule of
/// the whole first-run wizard (its Coverage page Next, the model maps and their catalogue
/// requests; see [`covered_area_inclusive`]). Empty if the area is valid.
pub(crate) fn validate_area_bounds_inclusive(a: &Area) -> Vec<String> {
    let mut e = Vec::new();
    if !(-90.0..=90.0).contains(&a.min_lat) || !(-90.0..=90.0).contains(&a.max_lat) {
        e.push("Area: latitude must be within -90..90".to_string());
    } else if a.min_lat > a.max_lat {
        e.push("Area: min latitude must not be above max latitude".to_string());
    }
    if !(-180.0..=180.0).contains(&a.min_lon) || !(-180.0..=180.0).contains(&a.max_lon) {
        e.push("Area: longitude must be within -180..180".to_string());
    } else if a.min_lon > a.max_lon {
        e.push("Area: min longitude must not be above max longitude".to_string());
    }
    e
}

/// A whole-number field at its Designer `rect` (an `Int32TextBox` or an integer
/// `NumericUpDown`). An edit is rounded to a whole number and clamped to `range`, also for an
/// `f64` setting; a stored value outside `range`, or with decimals, is shown as is and kept
/// until the user changes the text (Tab or a click alone is no edit). An
/// `Int32TextBox` with `MinValue == MaxValue == 0` is unbounded: pass the type's full range.
pub(crate) fn whole_number<N: Numeric>(
    ui: &mut egui::Ui,
    name: &str,
    value: &mut N,
    range: RangeInclusive<N>,
    rect: Rect,
) -> egui::Response {
    whole_number_step(ui, name, value, range, 1.0, rect)
}

/// Like [`whole_number`], but typed text is stored only when it is committed (Enter or focus
/// loss), as a `NumericUpDown` validates it; the arrow keys and a drag still store at once. For
/// a field whose stored value a caller judges against other values, so that it judges the typed
/// number and never a partial one.
pub(crate) fn whole_number_on_commit<N: Numeric>(
    ui: &mut egui::Ui,
    name: &str,
    value: &mut N,
    range: RangeInclusive<N>,
    rect: Rect,
) -> egui::Response {
    whole_number_field(ui, name, value, range, 1.0, rect, false)
}

/// Like [`whole_number`], with the drag step (`NumericUpDown.Increment`).
pub(super) fn whole_number_step<N: Numeric>(
    ui: &mut egui::Ui,
    name: &str,
    value: &mut N,
    range: RangeInclusive<N>,
    step: f64,
    rect: Rect,
) -> egui::Response {
    whole_number_field(ui, name, value, range, step, rect, true)
}

/// [`whole_number_step`]; `while_editing: false` stores typed text only when it is committed.
fn whole_number_field<N: Numeric>(
    ui: &mut egui::Ui,
    name: &str,
    value: &mut N,
    range: RangeInclusive<N>,
    step: f64,
    rect: Rect,
    while_editing: bool,
) -> egui::Response {
    trace::record(ui, name, Kind::Text, "", rect);
    let (min, max) = (range.start().to_f64(), range.end().to_f64());
    let drag = egui::DragValue::from_get_set(|edit| {
        if let Some(edit) = edit.filter(|edit| edit.is_finite()) {
            *value = N::from_f64(edit.round().clamp(min, max));
        }
        value.to_f64()
    })
    .range(min..=max)
    .speed(step)
    .max_decimals(0)
    .clamp_existing_to_range(false)
    .update_while_editing(while_editing)
    .min_size(rect.size());
    widgets::number_field(
        ui,
        drag,
        widgets::number_text,
        |text| text.trim().parse::<f64>().ok().map(f64::round),
        |ui, w| ui.put(rect, w),
    )
}

/// A `DoubleTextBox` at its Designer `rect`, showing `decimals` places. An edit is clamped to
/// `range`; `None` is the C# `NaN` limits (unbounded). A stored value outside `range`, or with
/// more decimals than shown, is shown as is and kept until the user changes the text (Tab or a
/// click alone is no edit). Typed text must be a finite number: "inf", "-inf" and "NaN" leave
/// the value unchanged.
pub(super) fn decimal_number(
    ui: &mut egui::Ui,
    name: &str,
    value: &mut f64,
    range: Option<RangeInclusive<f64>>,
    decimals: usize,
    rect: Rect,
) -> egui::Response {
    trace::record(ui, name, Kind::Text, "", rect);
    decimal_value(ui, value, range, Some(decimals), 0.1, |ui, w| {
        ui.put(rect, w.min_size(rect.size()))
    })
}

/// The untraced field of [`decimal_number`], for the cells of a grid (one Designer control),
/// placed by `place`: `decimals: None` shows the shortest text that reads back as the value
/// (`double.ToString()`); `speed` is the value change per dragged point.
pub(crate) fn decimal_value<'a>(
    ui: &mut egui::Ui,
    value: &'a mut f64,
    range: Option<RangeInclusive<f64>>,
    decimals: Option<usize>,
    speed: f64,
    place: impl FnOnce(&mut egui::Ui, egui::DragValue<'a>) -> egui::Response,
) -> egui::Response {
    let range = range.unwrap_or(f64::NEG_INFINITY..=f64::INFINITY);
    let drag = egui::DragValue::new(value)
        .range(range)
        .speed(speed)
        .clamp_existing_to_range(false);
    let drag = match decimals {
        Some(decimals) => drag.fixed_decimals(decimals),
        None => drag,
    };
    let format = move |v: f64, shown: RangeInclusive<usize>| match decimals {
        Some(_) => widgets::number_text(v, shown),
        None => v.to_string(),
    };
    widgets::number_field(ui, drag, format, finite_number, place)
}

/// The egui number parser (whitespace ignored, U+2212 as minus), limited to finite values.
fn finite_number(text: &str) -> Option<f64> {
    widgets::egui_number(text).filter(|v| v.is_finite())
}

/// A single-line `TextBox` at its Designer `rect`.
pub(super) fn text_field(
    ui: &mut egui::Ui,
    name: &str,
    value: &mut String,
    rect: Rect,
) -> egui::Response {
    widgets::text_box(ui, name, value, rect)
}

/// A read-only `TextBox` at its Designer `rect` showing `text` (a runtime value, so the trace
/// records no Designer text).
pub(crate) fn read_only_text(
    ui: &mut egui::Ui,
    name: &str,
    text: &str,
    rect: Rect,
) -> egui::Response {
    trace::record(ui, name, Kind::Text, "", rect);
    let mut shown = text;
    widgets::single_line(
        ui,
        rect,
        egui::TextEdit::singleline(&mut shown)
            .desired_width(rect.width())
            .min_size(rect.size()),
    )
}

/// A multi-line Designer label in the small font, so its lines fit the Designer height.
pub(super) fn small_label(ui: &mut egui::Ui, name: &str, text: &str, rect: Rect) -> egui::Response {
    trace::record(ui, name, Kind::Text, text, rect);
    widgets::put_left(
        ui,
        rect,
        egui::Label::new(RichText::new(text).small()).extend(),
    )
}

/// `text` in the body font if it is at most `max_width` wide, else in the small font, so it stays
/// clear of the control to its right and inside its group.
pub(super) fn fitted(ui: &egui::Ui, text: &str, max_width: f32) -> RichText {
    let font = egui::TextStyle::Body.resolve(ui.style());
    let width = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font, egui::Color32::WHITE)
        .size()
        .x;
    if width <= max_width {
        RichText::new(text)
    } else {
        RichText::new(text).small()
    }
}

/// `text` wrapped at the width of `rect`, in the body font if its lines fit the height of
/// `rect`, else in the small font (the egui font is wider than the Designer font).
pub(super) fn fitted_wrapped(ui: &egui::Ui, text: &str, rect: Rect) -> RichText {
    let font = egui::TextStyle::Body.resolve(ui.style());
    let height = ui
        .painter()
        .layout(text.to_owned(), font, egui::Color32::WHITE, rect.width())
        .size()
        .y;
    if height <= rect.height() {
        RichText::new(text)
    } else {
        RichText::new(text).small()
    }
}

/// A multi-line Designer label wrapped within its `rect`, fitted by [`fitted_wrapped`]. It
/// records the galley it painted as a wrapping [`trace::Fit`].
pub(crate) fn fitted_wrapped_label(
    ui: &mut egui::Ui,
    name: &str,
    text: &str,
    rect: Rect,
) -> egui::Response {
    trace::record(ui, name, Kind::Text, text, rect);
    let full = text;
    let text = fitted_wrapped(ui, text, rect);
    trace::painted_wrapped(ui, name, Some(full), |ui| {
        widgets::put_left(ui, rect, egui::Label::new(text).wrap())
    })
}

/// [`fitted_wrapped_label`] in the text `color` (a Designer `ForeColor`).
pub(crate) fn fitted_wrapped_coloured_label(
    ui: &mut egui::Ui,
    name: &str,
    text: &str,
    rect: Rect,
    color: egui::Color32,
) -> egui::Response {
    trace::record(ui, name, Kind::Text, text, rect);
    let full = text;
    let text = fitted_wrapped(ui, text, rect).color(color);
    trace::painted_wrapped(ui, name, Some(full), |ui| {
        widgets::put_left(ui, rect, egui::Label::new(text).wrap())
    })
}

/// Like [`fitted_wrapped_label`], centred in `rect` (`TextAlign = MiddleCenter`): each wrapped
/// line is centred and the text block sits in the vertical middle of `rect`.
pub(crate) fn fitted_wrapped_centred_label(
    ui: &mut egui::Ui,
    name: &str,
    text: &str,
    rect: Rect,
) -> egui::Response {
    centred_label(ui, name, text, rect, None)
}

/// [`fitted_wrapped_centred_label`] in the text `color` (a Designer `ForeColor`).
pub(crate) fn fitted_wrapped_centred_coloured_label(
    ui: &mut egui::Ui,
    name: &str,
    text: &str,
    rect: Rect,
    color: egui::Color32,
) -> egui::Response {
    centred_label(ui, name, text, rect, Some(color))
}

fn centred_label(
    ui: &mut egui::Ui,
    name: &str,
    text: &str,
    rect: Rect,
    color: Option<egui::Color32>,
) -> egui::Response {
    trace::record(ui, name, Kind::Text, text, rect);
    let full = text;
    let text = fitted_wrapped(ui, text, rect);
    let text = match color {
        Some(c) => text.color(c),
        None => text,
    };
    let height = egui::WidgetText::from(text.clone())
        .into_galley(
            ui,
            Some(egui::TextWrapMode::Wrap),
            rect.width(),
            egui::TextStyle::Body,
        )
        .size()
        .y;
    let band = Rect::from_center_size(
        rect.center(),
        egui::vec2(rect.width(), height.min(rect.height())),
    );
    // Not `ui.put`: its centred-and-justified layout justifies the lines and answers with the
    // whole `rect`.
    trace::painted_wrapped(ui, name, Some(full), |ui| {
        ui.scope_builder(
            egui::UiBuilder::new()
                .max_rect(band)
                .layout(egui::Layout::top_down(egui::Align::Center)),
            |ui| ui.add(egui::Label::new(text).wrap()),
        )
        .inner
    })
}

/// A label at its Designer `rect`, fitted to end before `right` (the next control).
pub(crate) fn fitted_label(
    ui: &mut egui::Ui,
    name: &str,
    text: &str,
    rect: Rect,
    right: f32,
) -> egui::Response {
    trace::record(ui, name, Kind::Text, text, rect);
    let text = fitted(ui, text, right - rect.left() - 2.0);
    widgets::put_left(ui, rect, egui::Label::new(text).extend())
}

/// A check box at its Designer `rect`, left-aligned, its text fitted inside `group`.
pub(crate) fn fitted_checkbox(
    ui: &mut egui::Ui,
    name: &str,
    text: &str,
    value: &mut bool,
    rect: Rect,
    group: Rect,
) -> egui::Response {
    trace::record(ui, name, Kind::Text, text, rect);
    let spacing = ui.spacing();
    let icon = spacing.icon_width + spacing.icon_spacing + spacing.button_padding.x * 2.0;
    let text = fitted(ui, text, group.right() - rect.left() - icon - 2.0);
    widgets::put_left(ui, rect, egui::Checkbox::new(value, text))
}

/// A push button at its Designer `rect`, left-aligned, on one line: its text in the body font if
/// the button then ends before `right` (the group's or page's right edge), else in the small
/// font. It grows to the right to fit its text, never below the Designer size.
pub(super) fn fitted_button(
    ui: &mut egui::Ui,
    name: &str,
    text: &str,
    rect: Rect,
    right: f32,
) -> egui::Response {
    trace::record(ui, name, Kind::Text, text, rect);
    let padding = ui.spacing().button_padding.x * 2.0;
    let text = fitted(ui, text, right - rect.left() - padding - 2.0);
    widgets::put_left(
        ui,
        rect,
        egui::Button::new(text)
            .wrap_mode(egui::TextWrapMode::Extend)
            .min_size(rect.size()),
    )
}

/// A radio button at its Designer `rect`, left-aligned, its text fitted to end before `right`
/// (the next control or the group's right edge).
pub(super) fn fitted_radio(
    ui: &mut egui::Ui,
    name: &str,
    text: &str,
    selected: bool,
    rect: Rect,
    right: f32,
) -> egui::Response {
    trace::record(ui, name, Kind::Text, text, rect);
    let spacing = ui.spacing();
    let icon = spacing.icon_width + spacing.icon_spacing + spacing.button_padding.x * 2.0;
    let text = fitted(ui, text, right - rect.left() - icon - 2.0);
    widgets::put_left(ui, rect, egui::RadioButton::new(selected, text))
}

/// A Designer label in the small font that wraps within its rect width, so it stays within the
/// Designer height. It records the galley it painted as a wrapping [`trace::Fit`].
pub(crate) fn small_wrapped_label(
    ui: &mut egui::Ui,
    name: &str,
    text: &str,
    rect: Rect,
) -> egui::Response {
    trace::record(ui, name, Kind::Text, text, rect);
    trace::painted_wrapped(ui, name, Some(text), |ui| {
        widgets::put_left(
            ui,
            rect,
            egui::Label::new(RichText::new(text).small()).wrap(),
        )
    })
}

#[cfg(test)]
mod tests {
    use super::{
        decimal_number, decimal_value, read_only_text, text_field, whole_number, whole_number_step,
    };
    use crate::ui::forms::trace;
    use eframe::egui::{self, pos2, vec2, Rect};
    use egui_kittest::Harness;

    fn field_rect() -> Rect {
        Rect::from_min_size(pos2(10.0, 10.0), vec2(80.0, 22.0))
    }

    /// A caption the field is labelled by (the harness checks every widget has a name).
    fn caption(ui: &mut egui::Ui) -> egui::Id {
        ui.label("Field").id
    }

    #[test]
    fn decimal_number_keeps_stored_value() {
        let mut h = Harness::new_ui_state(
            |ui, v: &mut f64| {
                let l = caption(ui);
                decimal_number(ui, "tb_Test", v, Some(0.0..=1000.0), 2, field_rect())
                    .labelled_by(l);
            },
            5000.0,
        );
        h.run();
        assert_eq!(*h.state(), 5000.0);
    }

    /// Type `text` into the only spin button of `h` and confirm it with Enter.
    fn type_into_spin<S>(h: &mut Harness<'_, S>, text: &str) {
        use egui::accesskit::Role;
        use egui_kittest::kittest::{NodeT, Queryable};
        h.get_by_role(Role::SpinButton).click();
        h.run();
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        h.run();
        h.get_all_by_role(Role::SpinButton)
            .find(|n| n.accesskit_node().is_focused())
            .expect("the field has focus")
            .type_text(text);
        h.run();
        h.key_press(egui::Key::Enter);
        h.run();
    }

    #[test]
    fn decimal_number_rejects_non_finite_text() {
        for range in [None, Some(0.0..=1000.0)] {
            for text in ["inf", "-inf", "NaN"] {
                let r = range.clone();
                let mut h = Harness::new_ui_state(
                    move |ui, v: &mut f64| {
                        let l = caption(ui);
                        decimal_number(ui, "tb_Test", v, r.clone(), 2, field_rect()).labelled_by(l);
                    },
                    5.0,
                );
                h.run();
                type_into_spin(&mut h, text);
                assert_eq!(*h.state(), 5.0, "{text:?} with range {range:?}");
            }
        }
        // A finite edit still lands.
        let mut h = Harness::new_ui_state(
            |ui, v: &mut f64| {
                let l = caption(ui);
                decimal_number(ui, "tb_Test", v, None, 2, field_rect()).labelled_by(l);
            },
            5.0,
        );
        h.run();
        type_into_spin(&mut h, "7.25");
        assert_eq!(*h.state(), 7.25);
    }

    #[test]
    fn whole_number_unbounded_keeps_stored_value() {
        let mut h = Harness::new_ui_state(
            |ui, v: &mut i32| {
                let l = caption(ui);
                whole_number(ui, "tb_Test", v, i32::MIN..=i32::MAX, field_rect()).labelled_by(l);
            },
            i32::MAX,
        );
        h.run();
        assert_eq!(*h.state(), i32::MAX);
    }

    /// How the user passes over a field without typing into it.
    #[derive(Clone, Copy, Debug)]
    enum Pass {
        /// Tab onto the field and off it again.
        Tab,
        /// Click into the field, then click another control.
        Click,
    }

    /// Show `field` between two buttons, pass over it with `how` and return the state. Asserts
    /// that the field really had keyboard focus on the way.
    fn pass_over<S: 'static>(
        state: S,
        how: Pass,
        field: impl Fn(&mut egui::Ui, &mut S, Rect) -> egui::Response + 'static,
    ) -> S {
        use egui::accesskit::Role;
        use egui_kittest::kittest::{NodeT, Queryable};
        let mut h = Harness::new_ui_state(
            move |ui, s: &mut S| {
                let _ = ui.button("Before");
                let l = caption(ui);
                let rect = Rect::from_min_size(pos2(10.0, 120.0), vec2(80.0, 22.0));
                field(ui, s, rect).labelled_by(l);
                let _ = ui.button("After");
            },
            state,
        );
        h.run();
        match how {
            Pass::Tab => {
                for _ in 0..2 {
                    h.key_press(egui::Key::Tab);
                    h.run();
                }
                assert!(
                    h.get_by_role(Role::SpinButton)
                        .accesskit_node()
                        .is_focused(),
                    "Tab reaches the field"
                );
                h.key_press(egui::Key::Tab);
                h.run();
            }
            Pass::Click => {
                h.get_by_role(Role::SpinButton).click();
                h.run();
                assert!(
                    h.get_by_role(Role::SpinButton)
                        .accesskit_node()
                        .is_focused(),
                    "the click focuses the field"
                );
                h.get_by_label("After").click();
                h.run();
            }
        }
        assert!(
            !h.get_by_role(Role::SpinButton)
                .accesskit_node()
                .is_focused(),
            "the field lost focus"
        );
        h.run();
        h.into_state()
    }

    #[test]
    fn whole_number_keeps_stored_value_when_passed_over() {
        for how in [Pass::Tab, Pass::Click] {
            let v = pass_over(20_000_u32, how, |ui, v, r| {
                whole_number_step(ui, "ud_Test", v, 0..=1000, 5.0, r)
            });
            assert_eq!(v, 20_000, "{how:?}");
            // An `f64` setting behind an `Int32TextBox` keeps its hidden decimals.
            for stored in [5000.0, 123.4] {
                let v = pass_over(stored, how, |ui, v: &mut f64, r| {
                    whole_number(ui, "tb_Test", v, 0.0..=1000.0, r)
                });
                assert_eq!(v, stored, "{how:?}");
            }
        }
    }

    #[test]
    fn decimal_number_keeps_stored_value_when_passed_over() {
        for how in [Pass::Tab, Pass::Click] {
            // Outside the range, and with more decimals than the field shows.
            for (stored, decimals) in [(20_000.0, 0), (123.4, 0), (1.23456, 2), (-5.5, 1)] {
                let v = pass_over(stored, how, move |ui, v: &mut f64, r| {
                    decimal_number(ui, "tb_Test", v, Some(0.0..=1000.0), decimals, r)
                });
                assert_eq!(v, stored, "{how:?} F{decimals}");
            }
            // The grid cell form, shortest text, with a range.
            let v = pass_over(5000.0, how, |ui, v: &mut f64, r| {
                decimal_value(ui, v, Some(0.0..=1000.0), None, 0.1, |ui, w| ui.put(r, w))
            });
            assert_eq!(v, 5000.0, "{how:?} grid cell");
        }
    }

    #[test]
    fn typed_edits_still_clamp() {
        let mut h = Harness::new_ui_state(
            |ui, v: &mut f64| {
                let l = caption(ui);
                decimal_number(ui, "tb_Test", v, Some(0.0..=1000.0), 0, field_rect())
                    .labelled_by(l);
            },
            20_000.0,
        );
        h.run();
        // Typing the shown text again is an edit too.
        type_into_spin(&mut h, "20000");
        assert_eq!(*h.state(), 1000.0);
        type_into_spin(&mut h, "5000");
        assert_eq!(*h.state(), 1000.0);
        let mut h = Harness::new_ui_state(
            |ui, v: &mut u32| {
                let l = caption(ui);
                whole_number(ui, "tb_Test", v, 0..=1000, field_rect()).labelled_by(l);
            },
            20_000,
        );
        h.run();
        type_into_spin(&mut h, "20000");
        assert_eq!(*h.state(), 1000);
        type_into_spin(&mut h, "999.6");
        assert_eq!(*h.state(), 1000);
        type_into_spin(&mut h, "-3");
        assert_eq!(*h.state(), 0);
    }

    #[test]
    fn helpers_trace_their_names() {
        #[derive(Default)]
        struct State {
            step: u32,
            decimal: f64,
            text: String,
        }
        let mut h = Harness::new_ui_state(
            |ui, s: &mut State| {
                trace::enable(ui.ctx());
                let r = field_rect();
                let l = caption(ui);
                whole_number_step(ui, "ud_Step", &mut s.step, 0..=100, 5.0, r).labelled_by(l);
                decimal_number(ui, "tb_Decimal", &mut s.decimal, None, 1, r).labelled_by(l);
                text_field(ui, "tb_Text", &mut s.text, r).labelled_by(l);
                read_only_text(ui, "tb_ReadOnly", "TE1ST", r).labelled_by(l);
            },
            State::default(),
        );
        h.run();
        trace::take(&h.ctx);
        h.step();
        let names: Vec<String> = trace::take(&h.ctx).into_iter().map(|e| e.name).collect();
        for name in ["ud_Step", "tb_Decimal", "tb_Text", "tb_ReadOnly"] {
            assert!(names.iter().any(|n| n == name), "{name} not traced");
        }
    }

    /// The wrapping label helpers record their fit with the wrap intent ([`trace::Fit::wraps`]),
    /// so a wrapped label is not reported as a one-line text that wrapped.
    #[test]
    fn wrapping_helpers_record_wrap_intent() {
        const TEXT: &str = "A Designer label text that wraps onto several rows of its rect";
        let at = |y: f32| Rect::from_min_size(pos2(10.0, y), vec2(90.0, 60.0));
        let mut h = Harness::new_ui(|ui| {
            trace::enable(ui.ctx());
            trace::take_fits(ui.ctx());
            super::fitted_wrapped_label(ui, "lbl_Wrapped", TEXT, at(10.0));
            super::fitted_wrapped_coloured_label(
                ui,
                "lbl_Coloured",
                TEXT,
                at(80.0),
                egui::Color32::RED,
            );
            super::fitted_wrapped_centred_label(ui, "lbl_Centred", TEXT, at(150.0));
            super::small_wrapped_label(ui, "lbl_Small", TEXT, at(220.0));
        });
        h.step();
        let fits = trace::take_fits(&h.ctx);
        for name in ["lbl_Wrapped", "lbl_Coloured", "lbl_Centred", "lbl_Small"] {
            let found: Vec<_> = fits.iter().filter(|f| f.name == name).collect();
            assert_eq!(found.len(), 1, "{name}: {fits:#?}");
            assert!(found[0].rows > 1, "{name} wraps: {:?}", found[0]);
            assert!(found[0].wraps, "{name} records its wrap intent");
        }
    }
}
