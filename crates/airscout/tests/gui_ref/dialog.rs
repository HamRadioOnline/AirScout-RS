//! Dialog harnesses and the geometry fit checks of the dialog tasks.
//!
//! There is no pixel renderer: a dialog's fit is checked on its trace (the requested Designer
//! rects) and on the painted text bounds the text widgets record ([`Fit`]).

use super::model::Window;
use airscout::ui::forms::trace::{self, Entry, Fit, Kind};
use eframe::egui::{self, vec2, Pos2, Rect, Vec2};
use egui_kittest::Harness;

/// The window sizes and pixels per point every dialog is checked at: 1366×768 and 900×600 at
/// 1×, and 900×600 at 2×.
pub const RENDER_SETTINGS: [(Vec2, f32); 3] = [
    (vec2(1366.0, 768.0), 1.0),
    (vec2(900.0, 600.0), 1.0),
    (vec2(900.0, 600.0), 2.0),
];

/// A Designer control this high or higher holds two text lines, so its text may wrap.
const TWO_LINES: f32 = 26.0;

/// Painted text may pass its rect by this much (rounding).
const TOLERANCE: f32 = 0.5;

/// Siblings may overlap by this much (a shared border).
const OVERLAP: f32 = 1.0;

/// The most passes [`settled`] runs.
const MAX_PASSES: usize = 32;

thread_local! {
    /// The theme of the harnesses [`dialog_harness`] builds; `None` keeps kittest's (dark).
    static THEME: std::cell::Cell<Option<egui::Theme>> = const { std::cell::Cell::new(None) };
}

/// Run `f` with every [`dialog_harness`] it builds in `theme`.
pub fn in_theme<R>(theme: egui::Theme, f: impl FnOnce() -> R) -> R {
    struct Restore(Option<egui::Theme>);
    impl Drop for Restore {
        fn drop(&mut self) {
            THEME.set(self.0);
        }
    }
    let _restore = Restore(THEME.replace(Some(theme)));
    f()
}

/// A harness of `size` points at `ppp` pixels per point that draws `draw` on `state`, with the
/// forms trace on in every pass. Inside [`in_theme`] it draws in that theme.
pub fn dialog_harness<S: 'static>(
    state: S,
    size: Vec2,
    ppp: f32,
    mut draw: impl FnMut(&egui::Context, &mut S) + 'static,
) -> Harness<'static, S> {
    let mut builder = Harness::builder()
        .with_size(size)
        .with_pixels_per_point(ppp);
    if let Some(theme) = THEME.get() {
        builder = builder.with_theme(theme);
    }
    builder.build_ui_state(
        move |ui, s: &mut S| {
            begin_pass(ui.ctx());
            draw(ui.ctx(), s);
        },
        state,
    )
}

/// Start a draw pass of a test harness: turn the forms trace on and clear the trace, the fits
/// and the map probes, so the buffers hold only the pass that runs. egui runs a discarded pass
/// again within one `Harness::step` (`Context::run_ui`), so draining between steps is not
/// enough. Every harness closure of `gui_ref` calls this first.
pub fn begin_pass(ctx: &egui::Context) {
    airscout::app::shell::pin_layout(ctx);
    trace::enable(ctx);
    trace::take(ctx);
    trace::take_fits(ctx);
    airscout::tiles::take_map_probes(ctx);
}

/// Run `h` until no pass asks for an immediate repaint (at most [`MAX_PASSES`] passes), then
/// return the trace and the fits of the last pass only. `h` must clear them at the start of each
/// draw pass ([`begin_pass`], as every harness of `gui_ref` does): a discarded pass runs again
/// within the same step.
pub fn settled<S>(h: &mut Harness<'static, S>) -> (Vec<Entry>, Vec<Fit>) {
    for _ in 0..MAX_PASSES {
        h.step();
        let idle = h
            .output()
            .viewport_output
            .get(&egui::ViewportId::ROOT)
            .is_none_or(|v| v.repaint_delay > std::time::Duration::ZERO);
        if idle {
            break;
        }
    }
    (trace::take(&h.ctx), trace::take_fits(&h.ctx))
}

/// The rect of control `name` in `t`; a container entry (a page body) wins over its header.
pub fn rect_of(t: &[Entry], name: &str) -> Rect {
    t.iter()
        .filter(|e| e.name == name)
        .max_by_key(|e| e.kind == Kind::Container)
        .unwrap_or_else(|| panic!("`{name}` not in the trace"))
        .rect
}

/// Whether `inner` lies inside `outer`, within half a point.
pub fn inside(inner: Rect, outer: Rect) -> bool {
    outer.expand(TOLERANCE).contains_rect(inner)
}

/// Drag the pointer from `from` to `to`: press at `from`, move in steps, release at `to`, one
/// pass per event.
pub fn drag<S>(h: &mut Harness<'static, S>, from: Pos2, to: Pos2) {
    h.hover_at(from);
    h.step();
    h.drag_at(from);
    h.step();
    const STEPS: usize = 5;
    for i in 1..=STEPS {
        h.hover_at(from + (to - from) * (i as f32 / STEPS as f32));
        h.step();
    }
    h.event(egui::Event::PointerButton {
        pos: to,
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: egui::Modifiers::NONE,
    });
    h.step();
}

/// The fit failures of a drawn `window`, one text each:
///
/// - the `painted` text of a fit lies inside its control's trace rect;
/// - it is one row, unless the widget wraps its text by design ([`Fit::wraps`], recorded by the
///   wrapping label helpers) or its Designer control is at least two text lines high
///   ([`TWO_LINES`]); a tall allocation alone is no permission to wrap;
/// - an elided text shows its full text (the trace text) on hover;
/// - no two sibling controls (same trace path, different names, `$this` is no sibling) overlap
///   by more than 1 pt, except the pairs in `overlap_exceptions` (either order).
pub fn fit_failures(
    window: &str,
    trace: &[Entry],
    fits: &[Fit],
    overlap_exceptions: &[(&str, &str)],
) -> Vec<String> {
    let reference = super::load(window);
    failures(&reference, trace, fits, overlap_exceptions)
}

fn failures(
    reference: &Window,
    trace: &[Entry],
    fits: &[Fit],
    overlap_exceptions: &[(&str, &str)],
) -> Vec<String> {
    let mut out = Vec::new();
    for fit in fits {
        let entries: Vec<&Entry> = trace.iter().filter(|e| e.name == fit.name).collect();
        if entries.is_empty() {
            out.push(format!(
                "`{}` painted text but is not in the trace",
                fit.name
            ));
            continue;
        }
        if !entries.iter().any(|e| inside(fit.painted, e.rect)) {
            out.push(format!(
                "`{}` painted {:?} outside its rect {:?}",
                fit.name, fit.painted, entries[0].rect
            ));
        }
        if fit.rows != 1 && !fit.wraps {
            let designer = reference
                .controls
                .iter()
                .find(|c| c.name == fit.name)
                .and_then(|c| c.size)
                .map(|[_, h]| h as f32);
            match designer {
                Some(height) if height >= TWO_LINES => {}
                Some(height) => out.push(format!(
                    "`{}` painted {} rows in a one-line control ({height} pt)",
                    fit.name, fit.rows
                )),
                None => out.push(format!(
                    "`{}` painted {} rows without wrap intent (no Designer height)",
                    fit.name, fit.rows
                )),
            }
        }
        if fit.elided
            && !entries
                .iter()
                .any(|e| fit.hover.as_deref() == Some(e.text.as_str()))
        {
            out.push(format!(
                "`{}` is elided without its full text on hover ({:?})",
                fit.name, fit.hover
            ));
        }
    }
    let excepted = |a: &str, b: &str| {
        overlap_exceptions
            .iter()
            .any(|&(x, y)| (x == a && y == b) || (x == b && y == a))
    };
    for (i, a) in trace.iter().enumerate() {
        for b in &trace[i + 1..] {
            // `$this` is recorded at the path of its root controls (`trace::record_window`),
            // but it is their parent, not a sibling.
            let window = a.name == "$this" || b.name == "$this";
            if window || a.name == b.name || a.path != b.path || excepted(&a.name, &b.name) {
                continue;
            }
            let common = a.rect.intersect(b.rect);
            if common.width() > OVERLAP && common.height() > OVERLAP {
                out.push(format!(
                    "`{}` {:?} overlaps `{}` {:?}",
                    a.name, a.rect, b.name, b.rect
                ));
            }
        }
    }
    out
}
