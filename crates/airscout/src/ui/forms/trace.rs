//! Per-frame trace of what the WinForms-style widgets draw.
//!
//! Tracing is off by default: nothing is allocated or recorded until
//! [`enable`] is called on the [`egui::Context`]. While on, every widget and
//! container records an [`Entry`] into a per-context buffer, and [`scope`]
//! maintains a stack of container names so entries can be given a stable
//! `["gb_Map_Zoom", "gb_Map_Zoom.Panel1", …]`-style path. [`take`] drains the
//! buffer for a single frame's assertions.
//!
//! Next to the entries, the text widgets record a [`Fit`] per control: the rect of the text
//! galley they painted, its row count and whether it was elided, so the fit tests can check
//! painted text against the Designer rect without a pixel renderer. [`take_fits`] drains them.

use eframe::egui::{self, Rect};

/// What kind of control an entry describes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A container: group box, split panel, tab control, window.
    Container,
    /// A leaf with text: label, button, check, radio, tab, group title,
    /// column, status item.
    Text,
}

/// One control drawn this frame.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    /// The container names scoped around this entry, outermost first.
    pub path: Vec<String>,
    /// The Designer control name.
    pub name: String,
    pub kind: Kind,
    /// The displayed text, mnemonic already stripped.
    pub text: String,
    /// The designer rect the control was placed in.
    pub rect: Rect,
}

/// The text one control painted this frame.
#[derive(Clone, Debug, PartialEq)]
pub struct Fit {
    /// The Designer control name, as in its [`Entry`].
    pub name: String,
    /// The rect of the painted text galley (the union, if the control painted several).
    pub painted: Rect,
    /// The number of text rows painted.
    pub rows: usize,
    /// Whether the text was elided with "…".
    pub elided: bool,
    /// The text shown on hover, if any.
    pub hover: Option<String>,
    /// Whether the widget wraps its text by design (a wrapped Designer label), so more than
    /// one row is intended.
    pub wraps: bool,
}

/// Fixed [`egui::Id`]s for the per-context trace storage.
const ENABLED: &str = "airscout.forms.trace.enabled";
const ENTRIES: &str = "airscout.forms.trace.entries";
const FITS: &str = "airscout.forms.trace.fits";
const PATH: &str = "airscout.forms.trace.path";

/// Turn tracing on for `ctx`. Idempotent; does not clear existing entries.
pub fn enable(ctx: &egui::Context) {
    ctx.data_mut(|d| {
        d.insert_temp(egui::Id::unique(ENABLED), true);
    });
}

/// Whether tracing is currently on.
pub fn is_enabled(ctx: &egui::Context) -> bool {
    ctx.data(|d| {
        d.get_temp::<bool>(egui::Id::unique(ENABLED))
            .unwrap_or(false)
    })
}

/// Drain every entry recorded since the last [`take`] (or [`enable`]).
pub fn take(ctx: &egui::Context) -> Vec<Entry> {
    ctx.data_mut(|d| std::mem::take(d.get_temp_mut_or(egui::Id::unique(ENTRIES), Vec::new())))
}

/// Drain every [`Fit`] recorded since the last [`take_fits`] (or [`enable`]).
pub fn take_fits(ctx: &egui::Context) -> Vec<Fit> {
    ctx.data_mut(|d| std::mem::take(d.get_temp_mut_or(egui::Id::unique(FITS), Vec::new())))
}

/// Record the text control `name` painted on one line: the galley rect `painted`, its `rows`,
/// whether it was `elided` and its `hover` text. A no-op while tracing is off.
pub fn record_fit(
    ui: &egui::Ui,
    name: &str,
    painted: Rect,
    rows: usize,
    elided: bool,
    hover: Option<&str>,
) {
    push_fit(ui, name, painted, rows, elided, hover, false);
}

/// Like [`record_fit`], for a widget that wraps its text by design ([`Fit::wraps`]).
pub fn record_wrapped_fit(
    ui: &egui::Ui,
    name: &str,
    painted: Rect,
    rows: usize,
    elided: bool,
    hover: Option<&str>,
) {
    push_fit(ui, name, painted, rows, elided, hover, true);
}

fn push_fit(
    ui: &egui::Ui,
    name: &str,
    painted: Rect,
    rows: usize,
    elided: bool,
    hover: Option<&str>,
    wraps: bool,
) {
    if !is_enabled(ui.ctx()) {
        return;
    }
    ui.ctx().data_mut(|d| {
        d.get_temp_mut_or(egui::Id::unique(FITS), Vec::new())
            .push(Fit {
                name: name.to_owned(),
                painted,
                rows,
                elided,
                hover: hover.map(str::to_owned),
                wraps,
            });
    });
}

/// Run `f`, which paints the text of control `name`, and record the text it painted as a
/// [`Fit`]: the text shapes `f` added to the layer of `ui`, read back from the layer's paint
/// list. `elided_hover` is the text the widget shows on hover when its text is elided (an
/// [`egui::Label`] shows its full text); `None` for a widget without such a tooltip. Nothing is
/// recorded while tracing is off or when `f` painted no text (a control outside the clip).
pub(crate) fn painted<R>(
    ui: &mut egui::Ui,
    name: &str,
    elided_hover: Option<&str>,
    f: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    painted_text(ui, name, elided_hover, false, f)
}

/// Like [`painted`], for a widget that wraps its text by design ([`Fit::wraps`]).
pub(crate) fn painted_wrapped<R>(
    ui: &mut egui::Ui,
    name: &str,
    elided_hover: Option<&str>,
    f: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    painted_text(ui, name, elided_hover, true, f)
}

fn painted_text<R>(
    ui: &mut egui::Ui,
    name: &str,
    elided_hover: Option<&str>,
    wraps: bool,
    f: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    if !is_enabled(ui.ctx()) {
        return f(ui);
    }
    let layer = ui.layer_id();
    let start = ui
        .ctx()
        .graphics(|g| g.get(layer).map_or(0, |list| list.next_idx().0));
    let result = f(ui);
    let text = ui.ctx().graphics(|g| {
        let mut text: Option<(Rect, usize, bool)> = None;
        if let Some(list) = g.get(layer) {
            for clipped in list.all_entries().skip(start) {
                if let egui::Shape::Text(shape) = &clipped.shape {
                    let rect = shape.galley.rect.translate(shape.pos.to_vec2());
                    let rows = shape.galley.rows.len();
                    let elided = shape.galley.elided;
                    text = Some(match text {
                        None => (rect, rows, elided),
                        Some((r, n, e)) => (r.union(rect), n + rows, e || elided),
                    });
                }
            }
        }
        text
    });
    if let Some((rect, rows, elided)) = text {
        let hover = elided_hover.filter(|_| elided);
        push_fit(ui, name, rect, rows, elided, hover, wraps);
    }
    result
}

/// Record one entry. A no-op while tracing is off.
pub fn record(ui: &egui::Ui, name: &str, kind: Kind, text: &str, rect: Rect) {
    if !is_enabled(ui.ctx()) {
        return;
    }
    let path = path(ui.ctx());
    ui.ctx().data_mut(|d| {
        d.get_temp_mut_or(egui::Id::unique(ENTRIES), Vec::new())
            .push(Entry {
                path,
                name: name.to_owned(),
                kind,
                text: text.to_owned(),
                rect,
            });
    });
}

/// Record the window rect as a `"$this"` container without pushing it onto the
/// path stack, so top-level docked controls can be measured against the actual
/// window rect rather than the reference's assumed `(0,0)+client_size`.
pub fn record_window(ui: &egui::Ui, rect: Rect) {
    record(ui, "$this", Kind::Container, "", rect);
}

/// Record a `Container` and run `f` with `name` pushed onto the trace path.
///
/// Nested calls nest the path, and the path is restored afterwards. A no-op
/// (beyond running `f`) while tracing is off.
pub fn scope<R>(
    ui: &mut egui::Ui,
    name: &str,
    rect: Rect,
    f: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    scope_with_text(ui, name, "", rect, f)
}

/// Like [`scope`], but the container carries `text` (a group title, say).
pub(crate) fn scope_with_text<R>(
    ui: &mut egui::Ui,
    name: &str,
    text: &str,
    rect: Rect,
    f: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    if !is_enabled(ui.ctx()) {
        return f(ui);
    }
    record(ui, name, Kind::Container, text, rect);
    push(ui.ctx(), name);
    let result = f(ui);
    pop(ui.ctx());
    result
}

fn path(ctx: &egui::Context) -> Vec<String> {
    ctx.data(|d| {
        d.get_temp::<Vec<String>>(egui::Id::unique(PATH))
            .unwrap_or_default()
    })
}

fn push(ctx: &egui::Context, name: &str) {
    ctx.data_mut(|d| {
        d.get_temp_mut_or(egui::Id::unique(PATH), Vec::new())
            .push(name.to_owned());
    });
}

fn pop(ctx: &egui::Context) {
    ctx.data_mut(|d| {
        d.get_temp_mut_or(egui::Id::unique(PATH), Vec::<String>::new())
            .pop();
    });
}
