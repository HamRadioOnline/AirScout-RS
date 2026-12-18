//! The shared modal frame of the Designer dialogs and the stack-wide Escape/Enter router.
//!
//! Every C# dialog is its own form opened with `ShowDialog`; the port draws it as an in-app
//! modal window ([`DesignerDialog`]) with the C# caption, a × button and the Designer client,
//! which scrolls below the Designer size (D-005, D-051).
//!
//! # The key router
//!
//! WinForms gives Enter to the `AcceptButton` and Escape to the `CancelButton` of the active
//! form only. egui's `Memory::top_modal_layer` records the modals *drawn* in the last pass,
//! before the app has acted on a click (egui `containers/modal.rs:84`, `memory/mod.rs:652`),
//! so a key pressed while a dialog opens or closes could act on the wrong one. The router
//! (one per context) therefore records every pass and decides a key only two passes after the
//! press:
//!
//! - *Record.* Every [`DesignerDialog::show`] and [`message_box`] registers its modal layer in
//!   draw order. A pass's record is the ordered list of registered layers (`stack`), with a
//!   foreign marker on top when egui's top modal layer is not the last registered one (the
//!   Options and wizard frames, a plain `egui::Modal`), whether the top dialog has an
//!   `AcceptButton` and a `CancelButton` (as registered), and a `transition` flag: a pointer
//!   button pressed or released, a widget clicked by keyboard (observed at the end of the
//!   pass), a `close` or a delivered key of the frame, an answer of a message box, or
//!   [`note_transition`].
//! - *Capture*, at the begin of pass N (the press is in N's input): when the top of the record
//!   of N−1 is a registered dialog and no popup is open, Escape is consumed, and so is Enter
//!   when nothing has focus or the focused widget is a single-line field
//!   ([`note_single_line`]). Enter on a focused button stays in the input: egui presses that
//!   button (`context.rs:1761`), which is the button's own click. Neither key is captured when
//!   a key owner ([`note_key_owner`], a grid cell) had focus at the end of N−1: both stay in the
//!   input for it.
//! - *Delivery*, at the begin of pass N+2: the key goes to its dialog only when the records of
//!   N−1, N and N+1 have the same stack with that dialog on top, the dialog registered the
//!   key's button (`CancelButton` for Escape, `AcceptButton` for Enter) in all three, neither N
//!   nor N+1 is a transition, and no popup was open. Otherwise it is dropped. The router asks
//!   for repaints until every captured key is decided.

use crate::ui::forms::trace;
use eframe::egui::{
    self, pos2, vec2, Align, Area, Event, Id, Key, Layout, Modifiers, Order, Pos2, Rect, RichText,
    ScrollArea, Sense, TextStyle, Ui, UiBuilder, UiKind, Vec2, ViewportId,
};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard};

/// What the user asked of a dialog in this pass.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DialogInput {
    /// The caption × was clicked, or the backdrop was clicked while
    /// [`DesignerDialog::close_on_click_outside`] is on.
    pub close: bool,
    /// Escape was routed to this dialog, and it has a `CancelButton`.
    pub escape: bool,
    /// Enter was routed to this dialog, and it has an `AcceptButton`.
    pub enter: bool,
}

/// The client a dialog body draws in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DialogClient {
    /// At least `designer`; the live resized size with [`DesignerDialog::live_client`].
    pub rect: Rect,
    /// The Designer client size.
    pub designer: Vec2,
}

/// The rects of a dialog frame in its last pass, for the fit tests.
#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DialogFrameInfo {
    /// The modal frame.
    pub outer: Rect,
    /// The visible part of the scroll area.
    pub scroll_viewport: Rect,
    /// The client rect.
    pub client: Rect,
    /// `ctx.content_rect()`.
    pub viewport: Rect,
}

fn info_id(id: &str) -> Id {
    Id::unique(id).with("airscout.dialog.frame_info")
}

/// The frame rects of dialog `id` in its last pass.
#[doc(hidden)]
pub fn last_frame(ctx: &egui::Context, id: &str) -> Option<DialogFrameInfo> {
    ctx.data(|d| d.get_temp(info_id(id)))
}

/// A Designer dialog drawn as an in-app modal window.
pub struct DesignerDialog<'a> {
    id: &'a str,
    caption: &'a str,
    designer: Vec2,
    accept: bool,
    cancel: bool,
    click_outside: bool,
    live: bool,
}

impl<'a> DesignerDialog<'a> {
    /// Dialog `id` (its modal's `Id`) with the C# `caption` and the Designer client size.
    pub fn new(id: &'a str, caption: &'a str, designer: Vec2) -> Self {
        Self {
            id,
            caption,
            designer,
            accept: false,
            cancel: false,
            click_outside: false,
            live: false,
        }
    }

    /// Whether the form has an `AcceptButton`: a routed Enter gives [`DialogInput::enter`].
    pub fn accept_button(mut self, yes: bool) -> Self {
        self.accept = yes;
        self
    }

    /// Whether the form has a `CancelButton`: a routed Escape gives [`DialogInput::escape`].
    pub fn cancel_button(mut self, yes: bool) -> Self {
        self.cancel = yes;
        self
    }

    /// Whether a click on the backdrop gives [`DialogInput::close`]. Off by default: a
    /// WinForms modal ignores clicks outside it.
    pub fn close_on_click_outside(mut self, yes: bool) -> Self {
        self.click_outside = yes;
        self
    }

    /// Whether the client follows the Resize handle (the anchored dialogs). Off by default:
    /// the client stays at the Designer size.
    pub fn live_client(mut self, yes: bool) -> Self {
        self.live = yes;
        self
    }

    /// Draw the dialog: the caption row, then `body` in the client inside a scroll area and a
    /// Resize handle. The body gets the client rect; `R` is its result.
    pub fn show<R>(
        self,
        ctx: &egui::Context,
        body: impl FnOnce(&mut Ui, &DialogClient) -> R,
    ) -> (R, DialogInput) {
        let Self {
            id,
            caption,
            designer,
            accept,
            cancel,
            click_outside,
            live,
        } = self;
        let router = router(ctx);
        let area_id = Id::unique(id);
        let placed = placement(ctx, area_id, designer, lock(&router).pass);
        let pos = placed.pos;
        // Not `Modal::default_area`: the centre anchor would move the corner of the Resize
        // handle while it is dragged. The dialog is centred when it opens and when the window
        // changes size, and keeps its top-left corner in between.
        let area = Area::new(area_id)
            .kind(UiKind::Modal)
            .sense(Sense::hover())
            .order(Order::Foreground)
            .interactable(true)
            .movable(false)
            .constrain(true)
            .current_pos(pos);
        let layer = area.layer();
        let delivered = {
            let mut r = lock(&router);
            r.current.entries.push(Registered {
                layer,
                accept,
                cancel,
                takes_keys: true,
            });
            r.delivered
                .iter()
                .filter(|d| d.1 == layer)
                .map(|d| d.0)
                .collect::<Vec<_>>()
        };

        // Never `ModalResponse::should_close`: its backdrop branch always closes, and its
        // Escape test reads the previous pass's top layer (egui `containers/modal.rs:151-162`).
        let response =
            as_glass::popup::show_modal(ctx, egui::Modal::new(area_id).area(area), |ui| {
                // The room right of and below the settled top-left corner (the whole viewport while
                // the dialog is being centred on its real size), less the frame's margin and its
                // stroke on both sides; never a negative size. Bounded by that room, a frame grown
                // by its Resize handle stops at the window edge, so `constrain` never moves its
                // corner. `Area` keeps the previous pass's size, so the bound is set every pass (as
                // the Options frame does).
                let viewport = ctx.content_rect();
                let room = if placed.settled {
                    viewport.max - pos
                } else {
                    viewport.size()
                };
                let margin = ui.spacing().menu_margin;
                let stroke = 2.0 * ui.visuals().window_stroke.width;
                ui.set_max_size(vec2(
                    (room.x - f32::from(margin.left) - f32::from(margin.right) - stroke).max(0.0),
                    (room.y - f32::from(margin.top) - f32::from(margin.bottom) - stroke).max(0.0),
                ));

                // The caption row stays fixed while the client below it scrolls. Its width is the
                // caption and the ×; the × moves to the right edge once the client is drawn.
                let font = TextStyle::Heading.resolve(ui.style());
                let title = ui.painter().layout_no_wrap(
                    caption.to_owned(),
                    font,
                    ui.visuals().text_color(),
                );
                let cross = ui.painter().layout_no_wrap(
                    "×".to_owned(),
                    TextStyle::Button.resolve(ui.style()),
                    ui.visuals().text_color(),
                );
                let height = ui.spacing().interact_size.y;
                let close_size = vec2(
                    (cross.size().x + 2.0 * ui.spacing().button_padding.x).max(height),
                    height,
                );
                let row_size = vec2(
                    title.size().x + ui.spacing().item_spacing.x + close_size.x,
                    title.size().y.max(close_size.y),
                );
                let (row, _) = ui.allocate_exact_size(row_size, Sense::hover());

                let scroll = ScrollArea::both().id_salt((id, "scroll")).show(ui, |ui| {
                    egui::Resize::default()
                        .id_salt((id, "resize"))
                        .default_size(designer)
                        .min_size(designer)
                        .show(ui, |ui| {
                            let size = if live {
                                ui.available_size().max(designer)
                            } else {
                                designer
                            };
                            let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
                            trace::record_window(ui, rect);
                            let client = DialogClient { rect, designer };
                            (body(ui, &client), rect)
                        })
                });

                // Untraced chrome, like the wizard title.
                let right = ui.min_rect().max.x;
                ui.scope_builder(
                    UiBuilder::new()
                        .max_rect(Rect::from_min_size(
                            row.min,
                            vec2(title.size().x, row.height()),
                        ))
                        .layout(Layout::left_to_right(Align::Center)),
                    |ui| ui.label(RichText::new(caption).heading()),
                );
                let close_rect = Rect::from_min_size(
                    pos2((right - close_size.x).max(row.min.x), row.min.y),
                    vec2(close_size.x, row.height()),
                );
                let close = ui
                    .put(close_rect, egui::Button::new("×"))
                    .on_hover_text("Close")
                    .clicked();
                let (inner, client) = scroll.inner;
                (inner, client, scroll.inner_rect, close)
            });
        let (inner, client, scroll_viewport, close) = response.inner;

        // The router delivers a key only to a dialog that registered its button around the
        // press; the button must still be there in this pass.
        let input = DialogInput {
            close: close || (click_outside && response.backdrop_response.clicked()),
            escape: cancel && delivered.contains(&Key::Escape),
            enter: accept && delivered.contains(&Key::Enter),
        };
        if input.close || input.escape || input.enter {
            lock(&router).current.transition = true;
        }
        let info = DialogFrameInfo {
            outer: response.response.rect,
            scroll_viewport,
            client,
            viewport: ctx.content_rect(),
        };
        ctx.data_mut(|d| d.insert_temp(info_id(id), info));
        (inner, input)
    }
}

/// Where a dialog was placed, so it keeps its top-left corner while it stays open.
#[derive(Clone, Copy, Debug)]
struct Placement {
    pos: Pos2,
    /// The router pass in which the dialog was last drawn.
    pass: u64,
    /// The viewport the position was centred in.
    viewport: Vec2,
    /// Whether the position was centred on the dialog's real size.
    settled: bool,
}

/// The placement of dialog `area_id` in router pass `pass`: its top-left corner, centred in the
/// viewport when the dialog opens (it was not drawn in the previous pass) or the viewport changed
/// size, kept otherwise.
fn placement(ctx: &egui::Context, area_id: Id, designer: Vec2, pass: u64) -> Placement {
    let key = area_id.with("airscout.dialog.placement");
    let viewport = ctx.content_rect();
    let stored: Option<Placement> = ctx.data(|d| d.get_temp(key));
    let open = stored.filter(|p| p.pass + 1 >= pass && p.viewport == viewport.size());
    let placed = match open {
        Some(p) if p.settled => Placement { pass, ..p },
        _ => {
            // The real size is the area's size in the last pass; before the first pass, the
            // client plus the caption row and the frame.
            let last = ctx.memory(|m| m.area_rect(area_id));
            let size = last
                .map(|r| r.size())
                .unwrap_or(designer + vec2(20.0, 50.0))
                .min(viewport.size());
            let pos = viewport.center() - size / 2.0;
            Placement {
                pos: pos2(pos.x.round(), pos.y.round()),
                pass,
                viewport: viewport.size(),
                settled: open.is_some() && last.is_some(),
            }
        }
    };
    ctx.data_mut(|d| d.insert_temp(key, placed));
    placed
}

/// Record that this pass had a dialog transition that no input of the pass shows (a dialog
/// opened or closed by a job event, say): a key pressed around it acts on nothing.
pub fn note_transition(ctx: &egui::Context) {
    if let Some(router) = installed(ctx) {
        lock(&router).current.transition = true;
    }
}

/// Record `id` as a focusable single-line field in this pass: Enter while it has focus is the
/// dialog's Enter (the `AcceptButton`). A multi-line editor never calls this.
pub fn note_single_line(ctx: &egui::Context, id: Id) {
    if let Some(router) = installed(ctx) {
        lock(&router).current.single_lines.push(id);
    }
}

/// Record `id` as a widget that takes Enter and Escape itself while it has focus, as a WinForms
/// `DataGridView` cell does (`ProcessDialogKey`): while `id` has focus at the end of a pass,
/// the router captures neither key of the next pass, so both stay in the input for `id`.
pub fn note_key_owner(ctx: &egui::Context, id: Id) {
    if let Some(router) = installed(ctx) {
        lock(&router).current.key_owners.push(id);
    }
}

/// The buttons of a [`message_box`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MsgButtons {
    Ok,
    YesNo,
}

/// The answer of a [`message_box`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MsgAnswer {
    Ok,
    Yes,
    No,
}

/// Width of the message box text.
const MESSAGE_WIDTH: f32 = 360.0;
/// Size of a message box button.
const MESSAGE_BUTTON: Vec2 = vec2(75.0, 23.0);

/// A modal message box on the router: `title` as heading, `text` wrapped, the buttons centred;
/// `Some` in the pass in which a button was clicked. It has no ×. Escape and Enter are never
/// routed to it (Decision 6: a Win32 `MB_YESNO` has no Cancel, and Enter must not answer by
/// default); a focused button still takes Enter through egui. A backdrop click does nothing.
pub fn message_box(
    ctx: &egui::Context,
    id: &str,
    title: &str,
    text: &str,
    buttons: MsgButtons,
) -> Option<MsgAnswer> {
    let router = router(ctx);
    let modal = egui::Modal::new(Id::unique(id));
    lock(&router).current.entries.push(Registered {
        layer: modal.area.layer(),
        accept: false,
        cancel: false,
        takes_keys: false,
    });
    let mut answer = None;
    let labels: &[(&str, MsgAnswer)] = match buttons {
        MsgButtons::Ok => &[("OK", MsgAnswer::Ok)],
        MsgButtons::YesNo => &[("Yes", MsgAnswer::Yes), ("No", MsgAnswer::No)],
    };
    as_glass::popup::show_modal(ctx, modal, |ui| {
        ui.set_width(MESSAGE_WIDTH);
        ui.heading(title);
        ui.add(egui::Label::new(text).wrap());
        ui.add_space(ui.spacing().item_spacing.y);
        ui.horizontal(|ui| {
            let n = labels.len() as f32;
            let total = n * MESSAGE_BUTTON.x + (n - 1.0) * ui.spacing().item_spacing.x;
            ui.add_space(((ui.available_width() - total) / 2.0).max(0.0));
            for &(label, value) in labels {
                if ui
                    .add(egui::Button::new(label).min_size(MESSAGE_BUTTON))
                    .clicked()
                {
                    answer = Some(value);
                }
            }
        });
    });
    if answer.is_some() {
        lock(&router).current.transition = true;
    }
    answer
}

/// One registered modal of a pass. Its layer's id is the dialog's `Id`.
#[derive(Clone, Copy, Debug)]
struct Registered {
    layer: egui::LayerId,
    /// Whether the dialog has an `AcceptButton` in this pass.
    accept: bool,
    /// Whether the dialog has a `CancelButton` in this pass.
    cancel: bool,
    /// `false` for a message box, which never acts on a key.
    takes_keys: bool,
}

/// An entry of a pass's stack.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Slot {
    Dialog(egui::LayerId),
    /// An egui modal that is not on the router.
    Foreign,
}

/// The pass being recorded.
#[derive(Debug, Default)]
struct Recording {
    entries: Vec<Registered>,
    single_lines: Vec<Id>,
    /// The widgets that take Enter and Escape themselves while focused ([`note_key_owner`]).
    key_owners: Vec<Id>,
    /// Whether a key owner had focus at the end of this pass.
    owner_focused: bool,
    transition: bool,
    /// Whether the router saw the begin of this pass (not on the pass that installed it).
    begun: bool,
    /// Whether Space or Enter is in this pass's input after the capture: a focused widget may
    /// take it as a click.
    click_key: bool,
    /// The focused widget at the begin of this pass.
    focus_at_begin: Option<Id>,
}

/// A closed pass.
#[derive(Debug)]
struct Record {
    pass: u64,
    stack: Vec<Slot>,
    /// Whether the top of `stack` is a dialog that takes Enter (a registered `AcceptButton`).
    top_accept: bool,
    /// Whether the top of `stack` is a dialog that takes Escape (a registered `CancelButton`).
    top_cancel: bool,
    transition: bool,
    /// Whether a popup was open at the end of the pass.
    popup: bool,
    single_lines: Vec<Id>,
    /// Whether a key owner had focus at the end of the pass.
    owner_focused: bool,
}

/// A key captured at the begin of pass `pass`, for `layer`.
#[derive(Clone, Copy, Debug)]
struct Capture {
    key: Key,
    layer: egui::LayerId,
    pass: u64,
}

#[derive(Debug, Default)]
struct Router {
    /// The router's pass number; the pass being recorded.
    pass: u64,
    /// The egui pass whose begin the router last handled.
    last_begin: Option<u64>,
    /// The egui pass whose end the router last handled.
    last_end: Option<u64>,
    current: Recording,
    /// The last three closed passes, oldest first.
    closed: VecDeque<Record>,
    pending: Vec<Capture>,
    /// The keys delivered in this pass.
    delivered: Vec<(Key, egui::LayerId)>,
}

type Shared = Arc<Mutex<Router>>;

fn router_id() -> Id {
    Id::unique("airscout.dialog.router")
}

fn lock(router: &Shared) -> MutexGuard<'_, Router> {
    router.lock().unwrap_or_else(|e| e.into_inner())
}

/// The router of `ctx`, if a dialog installed it.
fn installed(ctx: &egui::Context) -> Option<Shared> {
    ctx.data(|d| d.get_temp::<Shared>(router_id()))
}

/// The router of `ctx`; the first call installs it with one begin-pass callback.
fn router(ctx: &egui::Context) -> Shared {
    if let Some(router) = installed(ctx) {
        return router;
    }
    let router: Shared = Arc::default();
    ctx.data_mut(|d| d.insert_temp(router_id(), Arc::clone(&router)));
    let hooked = Arc::clone(&router);
    ctx.on_begin_pass(
        "dialog_router",
        Arc::new(move |ui: &mut Ui| begin_pass(ui.ctx(), &hooked)),
    );
    let hooked = Arc::clone(&router);
    ctx.on_end_pass(
        "dialog_router",
        Arc::new(move |ui: &mut Ui| end_pass(ui.ctx(), &hooked)),
    );
    router
}

/// Close the record of the previous pass, deliver the keys captured two passes ago and capture
/// the keys of this pass.
fn begin_pass(ctx: &egui::Context, router: &Shared) {
    if ctx.viewport_id() != ViewportId::ROOT {
        return;
    }
    let egui_pass = ctx.cumulative_pass_nr();
    // What the previous pass left: its top drawn modal, an open popup, the focused widget.
    let top_modal = ctx.memory(|m| m.top_modal_layer());
    let popup = egui::Popup::is_any_open(ctx);
    let focused = ctx.memory(|m| m.focused());

    let mut r = lock(router);
    if r.last_begin == Some(egui_pass) {
        return;
    }
    r.last_begin = Some(egui_pass);

    // Close the record of the previous pass.
    let rec = std::mem::take(&mut r.current);
    let last = rec.entries.last().copied();
    let mut stack: Vec<Slot> = rec.entries.iter().map(|e| Slot::Dialog(e.layer)).collect();
    if top_modal.is_some() && top_modal != last.map(|e| e.layer) {
        stack.push(Slot::Foreign);
    }
    let foreign = stack.last() == Some(&Slot::Foreign);
    let top = last.filter(|e| !foreign && e.takes_keys);
    let closed = Record {
        pass: r.pass,
        stack,
        top_accept: top.is_some_and(|e| e.accept),
        top_cancel: top.is_some_and(|e| e.cancel),
        transition: rec.transition || !rec.begun,
        popup,
        single_lines: rec.single_lines,
        owner_focused: rec.owner_focused,
    };
    r.closed.push_back(closed);
    while r.closed.len() > 3 {
        r.closed.pop_front();
    }
    r.pass += 1;
    let pass = r.pass;

    // Deliver the keys pressed two passes ago; drop those that may not act.
    r.delivered.clear();
    for capture in std::mem::take(&mut r.pending) {
        if capture.pass + 2 > pass {
            r.pending.push(capture);
        } else if capture.pass + 2 == pass && deliverable(&r.closed, capture) {
            r.delivered.push((capture.key, capture.layer));
        }
    }

    // The input of this pass: a pointer button or an accessibility click is a transition. A
    // click by Enter or Space on a focused widget is observed at the end of the pass, since
    // the widget that takes it may gain focus while the pass is drawn (`end_pass`).
    let pointer = ctx.input(|i| {
        i.events.iter().any(|e| {
            matches!(e, Event::PointerButton { .. })
                || matches!(
                    e,
                    Event::AccessKitActionRequest(egui::accesskit::ActionRequest {
                        action: egui::accesskit::Action::Click,
                        ..
                    })
                )
        })
    });
    r.current = Recording {
        begun: true,
        transition: pointer,
        focus_at_begin: focused,
        ..Recording::default()
    };

    // Capture the keys of this pass for the top dialog of the previous pass. A key owner that
    // had focus at the end of that pass keeps both keys; the focus at the end is the one to
    // read, since egui drops the focus on Escape before this callback (`memory/mod.rs:598`).
    let previous = r.closed.back().expect("the record just closed");
    if let (false, false, Some(Slot::Dialog(layer))) = (
        popup,
        previous.owner_focused,
        previous.stack.last().copied(),
    ) {
        let enter_routable = focused.is_none_or(|id| previous.single_lines.contains(&id));
        let (escape, enter) = ctx.input_mut(|i| {
            let escape = i.consume_key(Modifiers::NONE, Key::Escape);
            let enter = enter_routable && i.consume_key(Modifiers::NONE, Key::Enter);
            (escape, enter)
        });
        for (key, yes) in [(Key::Escape, escape), (Key::Enter, enter)] {
            if yes {
                r.pending.push(Capture { key, layer, pass });
            }
        }
    }
    // What is left of Space and Enter after the capture is what a focused widget can click on.
    r.current.click_key = ctx.input(|i| i.key_pressed(Key::Space) || i.key_pressed(Key::Enter));
    let undecided = !r.pending.is_empty();
    drop(r);
    if undecided {
        ctx.request_repaint();
    }
}

/// Mark the pass a transition when a widget took Space or Enter as a click (egui's key-to-click,
/// `context.rs:1758`): a widget that had focus at the begin or has it at the end of the pass,
/// that is enabled and senses clicks, and is not a text field. The end catches a widget that
/// gained focus while the pass was drawn (Tab and Space in one pass); egui's own focus move by
/// the arrow keys comes after this callback (`memory/mod.rs:636`).
fn end_pass(ctx: &egui::Context, router: &Shared) {
    if ctx.viewport_id() != ViewportId::ROOT {
        return;
    }
    let egui_pass = ctx.cumulative_pass_nr();
    let focused = ctx.memory(|m| m.focused());
    let (begin_focus, check) = {
        let mut r = lock(router);
        if r.last_end == Some(egui_pass) {
            return;
        }
        r.last_end = Some(egui_pass);
        let owner = focused.is_some_and(|id| r.current.key_owners.contains(&id));
        r.current.owner_focused = owner;
        let rec = &r.current;
        // A pass that is already a transition has no need to look; with a pointer press the
        // read below could also surrender focus.
        (
            rec.focus_at_begin,
            rec.begun && rec.click_key && !rec.transition,
        )
    };
    if !check {
        return;
    }
    let clicks = |id: Id| {
        egui::text_edit::TextEditState::load(ctx, id).is_none()
            && ctx
                .read_response(id)
                .is_some_and(|r| r.enabled() && r.sense.senses_click())
    };
    if begin_focus.into_iter().chain(focused).any(clicks) {
        lock(router).current.transition = true;
    }
}

/// Whether `capture` may act: the records of the pass before the press, the pass of the press
/// and the pass after it have the same stack with its dialog on top, the dialog registered the
/// key's button in all three, neither the pass of the press nor the one after it is a
/// transition, and no popup was open.
fn deliverable(closed: &VecDeque<Record>, capture: Capture) -> bool {
    let find = |pass: u64| closed.iter().find(|r| r.pass == pass);
    let (Some(before), Some(press), Some(after)) = (
        capture.pass.checked_sub(1).and_then(find),
        find(capture.pass),
        find(capture.pass + 1),
    ) else {
        return false;
    };
    let top = Some(&Slot::Dialog(capture.layer));
    let button = |r: &Record| match capture.key {
        Key::Escape => r.top_cancel,
        Key::Enter => r.top_accept,
        _ => false,
    };
    [before, press, after]
        .iter()
        .all(|r| r.stack == before.stack && r.stack.last() == top && button(r) && !r.popup)
        && !press.transition
        && !after.transition
}

#[cfg(test)]
mod tests {
    use super::{note_key_owner, note_single_line, DesignerDialog, DialogInput};
    use eframe::egui::{self, vec2, Event, Key, Modifiers};
    use egui_kittest::kittest::Queryable;
    use egui_kittest::Harness;

    /// A dialog with an `AcceptButton` and a `CancelButton` and one single-line field.
    #[derive(Default)]
    struct World {
        /// Whether the field is a key owner ([`note_key_owner`]).
        owner: bool,
        text: String,
        /// What the frame gave the dialog, over all passes.
        routed: Vec<DialogInput>,
        /// The keys the field saw while it had focus at the begin of the pass.
        field_keys: Vec<Key>,
    }

    fn harness(owner: bool) -> Harness<'static, World> {
        let world = World {
            owner,
            text: "TE1ST".to_owned(),
            ..World::default()
        };
        let mut h = Harness::builder()
            .with_size(vec2(800.0, 600.0))
            .with_accessibility_check(false)
            .build_ui_state(
                |ui, w: &mut World| {
                    let ctx = ui.ctx().clone();
                    let World {
                        owner,
                        text,
                        routed,
                        field_keys,
                    } = w;
                    let ((), input) =
                        DesignerDialog::new("key_owner", "key_owner", vec2(200.0, 80.0))
                            .accept_button(true)
                            .cancel_button(true)
                            .show(&ctx, |ui, _| {
                                let focused_before = ui.ctx().memory(|m| m.focused());
                                let r = ui.add(egui::TextEdit::singleline(text));
                                note_single_line(ui.ctx(), r.id);
                                if *owner {
                                    note_key_owner(ui.ctx(), r.id);
                                }
                                if r.has_focus() || r.lost_focus() || focused_before == Some(r.id) {
                                    for key in [Key::Enter, Key::Escape] {
                                        if ui.input(|i| i.key_pressed(key)) {
                                            field_keys.push(key);
                                        }
                                    }
                                }
                            });
                    if input != DialogInput::default() {
                        routed.push(input);
                    }
                },
                world,
            );
        for _ in 0..4 {
            h.step();
        }
        h
    }

    fn tap(h: &mut Harness<'static, World>, key: Key) {
        for pressed in [true, false] {
            h.input_mut().events.push(Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: Modifiers::NONE,
            });
            h.step();
        }
        for _ in 0..4 {
            h.step();
        }
    }

    fn focus_field(h: &mut Harness<'static, World>) {
        h.get_by_role(egui::accesskit::Role::TextInput).focus();
        for _ in 0..4 {
            h.step();
        }
        assert!(
            h.ctx.memory(|m| m.focused()).is_some(),
            "the field has focus"
        );
    }

    /// A focused key owner keeps Escape: the dialog gets nothing, the field sees the key.
    #[test]
    fn key_owner_keeps_escape() {
        let mut h = harness(true);
        focus_field(&mut h);
        tap(&mut h, Key::Escape);
        assert!(h.state().routed.is_empty(), "{:?}", h.state().routed);
        assert_eq!(h.state().field_keys, [Key::Escape]);
    }

    /// A focused key owner keeps Enter: the dialog gets nothing, the field sees the key.
    #[test]
    fn key_owner_keeps_enter() {
        let mut h = harness(true);
        focus_field(&mut h);
        tap(&mut h, Key::Enter);
        assert!(h.state().routed.is_empty(), "{:?}", h.state().routed);
        assert_eq!(h.state().field_keys, [Key::Enter]);
    }

    /// Without focus the owner takes nothing: Escape is the dialog's again.
    #[test]
    fn key_owner_without_focus_routes_escape() {
        let mut h = harness(true);
        tap(&mut h, Key::Escape);
        assert_eq!(
            h.state().routed,
            [DialogInput {
                escape: true,
                ..DialogInput::default()
            }]
        );
    }

    /// *(preservation)* A plain single-line field routes Enter to the dialog.
    #[test]
    fn single_line_field_routes_enter() {
        let mut h = harness(false);
        focus_field(&mut h);
        tap(&mut h, Key::Enter);
        assert_eq!(
            h.state().routed,
            [DialogInput {
                enter: true,
                ..DialogInput::default()
            }]
        );
    }
}
