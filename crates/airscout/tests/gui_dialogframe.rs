//! The shared dialog frame and the stack-wide Escape/Enter router (`ui::forms::dialog`),
//! on synthetic dialog stacks drawn through `egui_kittest` (no production dialog).
//!
//! Each test drives the passes one by one: the events of a pass go straight into the harness
//! input, so a key press and a click can land in the same pass.

use airscout::ui::forms::dialog::{self, DesignerDialog, MsgAnswer, MsgButtons};
use airscout::ui::forms::widgets;
use eframe::egui::{self, pos2, vec2, Event, Key, Modifiers, PointerButton, Pos2, Rect, Vec2};
use egui::accesskit::Role;
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;

/// What a dialog got from the frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Got {
    Escape,
    Enter,
    Close,
}

/// What a button in a dialog body does when clicked.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Act {
    /// Open the dialog in the same pass (drawn after the clicked one).
    Open(Spec),
    /// Queue the dialog; it is first drawn in the next pass.
    Queue(Spec),
    /// Close the dialog the button is in.
    CloseSelf,
    /// Close the dialog and open a new one under the same id (drawn from the next pass on).
    Reopen,
    /// Only count the click.
    Count,
}

/// A synthetic dialog.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Spec {
    name: &'static str,
    accept: bool,
    cancel: bool,
    outside: bool,
    live: bool,
    size: Vec2,
}

const SIZE: Vec2 = vec2(320.0, 240.0);

/// The label of the focusable widget that senses no click.
const FOCUS_ONLY: &str = "focus only";

fn spec(name: &'static str) -> Spec {
    Spec {
        name,
        accept: false,
        cancel: false,
        outside: false,
        live: false,
        size: SIZE,
    }
}

fn cancel(name: &'static str) -> Spec {
    Spec {
        cancel: true,
        ..spec(name)
    }
}

fn accept(name: &'static str) -> Spec {
    Spec {
        accept: true,
        ..spec(name)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Open {
    spec: Spec,
    generation: u32,
}

#[derive(Default)]
struct World {
    pass: u64,
    stack: Vec<Open>,
    queued: Vec<Open>,
    /// The buttons of each dialog, by dialog name.
    buttons: Vec<(&'static str, &'static str, Act)>,
    /// The dialog that has a combo box.
    combo: Option<&'static str>,
    combo_value: u32,
    /// The dialog with a multi-line editor, and its text.
    multiline: Option<&'static str>,
    multiline_text: String,
    /// The dialog with a forms single-line field, and its text.
    single: Option<&'static str>,
    single_text: String,
    /// The dialog with a focusable widget that senses no click.
    focus_only: Option<&'static str>,
    /// A widget label to give keyboard focus in the next pass.
    focus: Option<&'static str>,
    /// A plain `egui::Modal` drawn over the stack.
    plain: bool,
    plain_closed: Vec<u64>,
    /// A YesNo message box drawn over the stack.
    msgbox: bool,
    answers: Vec<(u64, MsgAnswer)>,
    log: Vec<(u64, &'static str, u32, Got)>,
    clicks: Vec<(u64, &'static str)>,
}

impl World {
    fn with(stack: &[Spec]) -> Self {
        Self {
            stack: stack
                .iter()
                .map(|&spec| Open {
                    spec,
                    generation: 0,
                })
                .collect(),
            ..Self::default()
        }
    }

    fn button(mut self, dialog: &'static str, label: &'static str, act: Act) -> Self {
        self.buttons.push((dialog, label, act));
        self
    }

    fn is_open(&self, name: &str) -> bool {
        self.stack.iter().any(|o| o.spec.name == name)
    }
}

fn app(ui: &mut egui::Ui, w: &mut World) {
    w.pass += 1;
    let pass = w.pass;
    let ctx = ui.ctx().clone();
    let queued = std::mem::take(&mut w.queued);
    w.stack.extend(queued);
    let focus = w.focus.take();
    let mut i = 0;
    while i < w.stack.len() {
        let open = w.stack[i];
        let name = open.spec.name;
        let buttons: Vec<(&'static str, Act)> = w
            .buttons
            .iter()
            .filter(|(d, _, _)| *d == name)
            .map(|&(_, l, a)| (l, a))
            .collect();
        let mut acts = Vec::new();
        let combo = w.combo == Some(name);
        let multiline = w.multiline == Some(name);
        let single = w.single == Some(name);
        let focus_only = w.focus_only == Some(name);
        let World {
            combo_value,
            multiline_text,
            single_text,
            clicks,
            ..
        } = w;
        let ((), input) = DesignerDialog::new(name, name, open.spec.size)
            .accept_button(open.spec.accept)
            .cancel_button(open.spec.cancel)
            .close_on_click_outside(open.spec.outside)
            .live_client(open.spec.live)
            .show(&ctx, |ui, client| {
                let mut y = client.rect.min.y + 12.0;
                let mut row = || {
                    let r =
                        Rect::from_min_size(pos2(client.rect.min.x + 12.0, y), vec2(160.0, 23.0));
                    y += 30.0;
                    r
                };
                for (label, act) in buttons {
                    let response = ui.put(row(), egui::Button::new(label));
                    if focus == Some(label) {
                        response.request_focus();
                    }
                    if response.clicked() {
                        clicks.push((pass, label));
                        acts.push(act);
                    }
                }
                if combo {
                    ui.scope_builder(egui::UiBuilder::new().max_rect(row()), |ui| {
                        egui::ComboBox::from_id_salt("combo")
                            .selected_text(format!("Item {combo_value}"))
                            .show_ui(ui, |ui| {
                                ui.selectable_value(combo_value, 1, "Item one");
                                ui.selectable_value(combo_value, 2, "Item two");
                            });
                    });
                }
                if multiline {
                    let r = row();
                    let r = Rect::from_min_size(r.min, vec2(200.0, 60.0));
                    ui.put(r, egui::TextEdit::multiline(multiline_text));
                }
                if single {
                    widgets::text_box(ui, "tb_Single", single_text, row());
                }
                if focus_only {
                    let response = ui.interact(
                        row(),
                        egui::Id::unique(FOCUS_ONLY),
                        egui::Sense::focusable_noninteractive(),
                    );
                    if focus == Some(FOCUS_ONLY) {
                        response.request_focus();
                    }
                }
            });
        let mut close = false;
        for (got, yes) in [
            (Got::Escape, input.escape),
            (Got::Enter, input.enter),
            (Got::Close, input.close),
        ] {
            if yes {
                w.log.push((pass, name, open.generation, got));
                close = true;
            }
        }
        let mut removed = false;
        for act in acts {
            match act {
                Act::Open(s) => w.stack.push(Open {
                    spec: s,
                    generation: 0,
                }),
                Act::Queue(s) => w.queued.push(Open {
                    spec: s,
                    generation: 0,
                }),
                Act::CloseSelf => close = true,
                Act::Reopen => {
                    // The new dialog is first drawn in the next pass: two areas with one id
                    // cannot share a pass.
                    w.stack.remove(i);
                    w.queued.push(Open {
                        spec: open.spec,
                        generation: open.generation + 1,
                    });
                    removed = true;
                }
                Act::Count => {}
            }
        }
        if close && !removed {
            w.stack.remove(i);
            removed = true;
        }
        if !removed {
            i += 1;
        }
    }
    if w.plain {
        let response = egui::Modal::new(egui::Id::unique("plain_modal")).show(&ctx, |ui| {
            ui.label("A plain modal");
        });
        if response.should_close() {
            w.plain = false;
            w.plain_closed.push(pass);
        }
    }
    if w.msgbox {
        if let Some(answer) = dialog::message_box(
            &ctx,
            "msgbox",
            "Delete All Entries",
            "Are you sure to delete all entries?",
            MsgButtons::YesNo,
        ) {
            w.answers.push((pass, answer));
            w.msgbox = false;
        }
    }
}

fn harness(world: World) -> Harness<'static, World> {
    harness_sized(world, vec2(1200.0, 900.0))
}

fn harness_sized(world: World, size: Vec2) -> Harness<'static, World> {
    // The synthetic editors and the drop-down carry no accessible name.
    let mut h = Harness::builder()
        .with_size(size)
        .with_accessibility_check(false)
        .build_ui_state(app, world);
    steps(&mut h, 4);
    h
}

fn steps(h: &mut Harness<'_, World>, n: usize) {
    for _ in 0..n {
        h.step();
    }
}

fn push(h: &mut Harness<'_, World>, event: Event) {
    h.input_mut().events.push(event);
}

fn key(h: &mut Harness<'_, World>, key: Key, pressed: bool) {
    push(
        h,
        Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: Modifiers::NONE,
        },
    );
}

fn pointer(h: &mut Harness<'_, World>, pos: Pos2, pressed: bool) {
    push(h, Event::PointerMoved(pos));
    push(
        h,
        Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        },
    );
}

/// Press `k` in one pass and release it in the next; the pass of the press.
fn tap(h: &mut Harness<'_, World>, k: Key) -> u64 {
    key(h, k, true);
    h.step();
    let pressed = h.state().pass;
    key(h, k, false);
    h.step();
    pressed
}

fn center(h: &Harness<'_, World>, label: &str) -> Pos2 {
    h.get_by_label(label).rect().center()
}

/// Click at `pos`: press in one pass, release in the next.
fn click_at(h: &mut Harness<'_, World>, pos: Pos2) {
    pointer(h, pos, true);
    h.step();
    pointer(h, pos, false);
    h.step();
}

/// Press at `pos` in one pass; in the next pass release it together with a press of `k`. The
/// pass of the key press (and the click).
fn click_with_key(h: &mut Harness<'_, World>, pos: Pos2, k: Key) -> u64 {
    pointer(h, pos, true);
    h.step();
    pointer(h, pos, false);
    key(h, k, true);
    h.step();
    let pressed = h.state().pass;
    key(h, k, false);
    h.step();
    pressed
}

/// Give keyboard focus to the widget labelled `label`.
fn focus(h: &mut Harness<'_, World>, label: &'static str) {
    h.state_mut().focus = Some(label);
    steps(h, 3);
    assert!(
        h.ctx.memory(|m| m.focused()).is_some(),
        "{label} has keyboard focus"
    );
}

fn log(h: &Harness<'_, World>) -> Vec<(u64, &'static str, u32, Got)> {
    h.state().log.clone()
}

#[test]
fn escape_goes_only_to_the_top_dialog() {
    let mut h = harness(World::with(&[cancel("A"), cancel("B")]));
    let pressed = tap(&mut h, Key::Escape);
    steps(&mut h, 4);
    assert_eq!(log(&h), vec![(pressed + 2, "B", 0, Got::Escape)]);
    assert!(h.state().is_open("A"));
}

#[test]
fn key_in_an_idle_app_is_decided() {
    let mut h = harness(World::with(&[cancel("A"), cancel("B")]));
    h.run();
    key(&mut h, Key::Escape, true);
    h.step();
    let pressed = h.state().pass;
    assert!(h.ctx.has_requested_repaint(), "the capture asks for a pass");
    h.step();
    assert!(log(&h).is_empty());
    assert!(
        h.ctx.has_requested_repaint(),
        "the undecided key asks for a pass"
    );
    h.run();
    assert_eq!(log(&h), vec![(pressed + 2, "B", 0, Got::Escape)]);
}

#[test]
fn key_in_the_opening_pass_is_dropped() {
    let world = World::with(&[cancel("A")]).button("A", "A: Open B", Act::Open(cancel("B")));
    let mut h = harness(world);
    let pos = center(&h, "A: Open B");
    click_with_key(&mut h, pos, Key::Escape);
    assert!(h.state().is_open("B"));
    steps(&mut h, 3);
    assert!(log(&h).is_empty(), "{:?}", log(&h));
    let pressed = tap(&mut h, Key::Escape);
    steps(&mut h, 3);
    assert_eq!(log(&h), vec![(pressed + 2, "B", 0, Got::Escape)]);
}

#[test]
fn key_with_a_deferred_opener_is_dropped() {
    let world = World::with(&[cancel("A")]).button("A", "A: Queue B", Act::Queue(cancel("B")));
    let mut h = harness(world);
    let pos = center(&h, "A: Queue B");
    let pressed = click_with_key(&mut h, pos, Key::Escape);
    assert!(h.state().is_open("B"));
    steps(&mut h, 3);
    assert!(h.state().pass >= pressed + 3);
    assert!(log(&h).is_empty(), "{:?}", log(&h));
}

#[test]
fn key_in_the_closing_pass_is_dropped() {
    let world = World::with(&[cancel("A"), cancel("B")]).button("B", "B: Close", Act::CloseSelf);
    let mut h = harness(world);
    let pos = center(&h, "B: Close");
    click_with_key(&mut h, pos, Key::Escape);
    assert!(!h.state().is_open("B"));
    steps(&mut h, 3);
    assert!(log(&h).is_empty(), "{:?}", log(&h));
    assert!(h.state().is_open("A"));
}

#[test]
fn key_while_the_same_layer_reopens_is_dropped() {
    let world = World::with(&[cancel("A"), cancel("B")]).button("B", "B: Reopen", Act::Reopen);
    let mut h = harness(world);
    let pos = center(&h, "B: Reopen");
    click_with_key(&mut h, pos, Key::Escape);
    assert_eq!(h.state().stack.last().map(|o| o.generation), Some(1));
    steps(&mut h, 3);
    assert!(log(&h).is_empty(), "{:?}", log(&h));
    let pressed = tap(&mut h, Key::Escape);
    steps(&mut h, 3);
    assert_eq!(log(&h), vec![(pressed + 2, "B", 1, Got::Escape)]);
}

#[test]
fn key_while_a_keyboard_click_reopens_the_same_layer_is_dropped() {
    let world = World::with(&[cancel("A"), cancel("B")]).button("B", "B: Reopen", Act::Reopen);
    let mut h = harness(world);
    assert!(h.ctx.memory(|m| m.focused()).is_none());
    // Escape with nothing focused; in the next pass Tab gives "B: Reopen" focus while it is
    // drawn and Space clicks it in the same pass.
    key(&mut h, Key::Escape, true);
    h.step();
    let pressed = h.state().pass;
    key(&mut h, Key::Escape, false);
    key(&mut h, Key::Tab, true);
    key(&mut h, Key::Space, true);
    h.step();
    key(&mut h, Key::Tab, false);
    key(&mut h, Key::Space, false);
    h.step();
    assert_eq!(h.state().clicks, vec![(pressed + 1, "B: Reopen")]);
    steps(&mut h, 3);
    assert!(log(&h).is_empty(), "{:?}", log(&h));
    assert_eq!(h.state().stack.last().map(|o| o.generation), Some(1));
    let pressed = tap(&mut h, Key::Escape);
    steps(&mut h, 3);
    assert_eq!(log(&h), vec![(pressed + 2, "B", 1, Got::Escape)]);
}

#[test]
fn space_on_a_focused_widget_that_cannot_click_keeps_the_key() {
    let mut world = World::with(&[accept("A")]);
    world.focus_only = Some("A");
    let mut h = harness(world);
    assert!(h.ctx.memory(|m| m.focused()).is_none());
    // Enter with nothing focused; the widget that senses no click takes focus in that pass, and
    // Space on it in the next pass clicks nothing.
    key(&mut h, Key::Enter, true);
    h.state_mut().focus = Some(FOCUS_ONLY);
    h.step();
    let pressed = h.state().pass;
    assert!(h.ctx.memory(|m| m.focused()).is_some());
    key(&mut h, Key::Enter, false);
    key(&mut h, Key::Space, true);
    h.step();
    key(&mut h, Key::Space, false);
    h.step();
    steps(&mut h, 3);
    assert_eq!(log(&h), vec![(pressed + 2, "A", 0, Got::Enter)]);
}

#[test]
fn key_needs_the_cancel_button_at_the_press() {
    let mut h = harness(World::with(&[spec("A")]));
    key(&mut h, Key::Escape, true);
    h.step();
    // A gains its CancelButton only after the press.
    h.state_mut().stack[0].spec.cancel = true;
    key(&mut h, Key::Escape, false);
    h.step();
    steps(&mut h, 4);
    assert!(log(&h).is_empty(), "{:?}", log(&h));
    let pressed = tap(&mut h, Key::Escape);
    steps(&mut h, 3);
    assert_eq!(log(&h), vec![(pressed + 2, "A", 0, Got::Escape)]);
}

#[test]
fn key_while_an_event_opens_a_dialog_is_dropped() {
    let mut h = harness(World::with(&[cancel("A")]));
    key(&mut h, Key::Escape, true);
    h.step();
    // The next pass has no input; a job event opens B in it.
    h.state_mut().stack.push(Open {
        spec: cancel("B"),
        generation: 0,
    });
    key(&mut h, Key::Escape, false);
    h.step();
    steps(&mut h, 4);
    assert!(log(&h).is_empty(), "{:?}", log(&h));
    assert!(h.state().is_open("A") && h.state().is_open("B"));
}

#[test]
fn double_escape_acts_once() {
    let mut h = harness(World::with(&[cancel("A"), cancel("B")]));
    key(&mut h, Key::Escape, true);
    h.step();
    let pressed = h.state().pass;
    key(&mut h, Key::Escape, false);
    key(&mut h, Key::Escape, true);
    h.step();
    key(&mut h, Key::Escape, false);
    h.step();
    steps(&mut h, 4);
    assert_eq!(log(&h), vec![(pressed + 2, "B", 0, Got::Escape)]);
}

#[test]
fn enter_on_focused_button_in_the_opening_pass() {
    let world = World::with(&[accept("A")]).button("A", "A: Open B", Act::Open(accept("B")));
    let mut h = harness(world);
    focus(&mut h, "A: Open B");
    tap(&mut h, Key::Enter);
    steps(&mut h, 4);
    let clicks: Vec<_> = h.state().clicks.iter().map(|c| c.1).collect();
    assert_eq!(clicks, vec!["A: Open B"]);
    assert!(h.state().is_open("B"));
    assert!(log(&h).is_empty(), "{:?}", log(&h));
}

#[test]
fn enter_on_focused_button_in_the_closing_pass() {
    let world = World::with(&[accept("A"), accept("B")]).button("B", "B: Close", Act::CloseSelf);
    let mut h = harness(world);
    focus(&mut h, "B: Close");
    tap(&mut h, Key::Enter);
    steps(&mut h, 4);
    let clicks: Vec<_> = h.state().clicks.iter().map(|c| c.1).collect();
    assert_eq!(clicks, vec!["B: Close"]);
    assert!(!h.state().is_open("B"));
    assert!(log(&h).is_empty(), "{:?}", log(&h));
}

#[test]
fn enter_with_nothing_focused_in_the_closing_pass_is_dropped() {
    let world = World::with(&[accept("A"), accept("B")]).button("B", "B: Close", Act::CloseSelf);
    let mut h = harness(world);
    assert!(h.ctx.memory(|m| m.focused()).is_none());
    let pos = center(&h, "B: Close");
    click_with_key(&mut h, pos, Key::Enter);
    assert!(!h.state().is_open("B"));
    steps(&mut h, 4);
    assert!(
        !log(&h).iter().any(|e| e.1 == "A"),
        "A got a key: {:?}",
        log(&h)
    );
    assert!(h.state().is_open("A"));
}

#[test]
fn foreign_modal_on_top_blocks_routing() {
    let mut world = World::with(&[Spec {
        accept: true,
        ..cancel("A")
    }]);
    world.plain = true;
    let mut h = harness(world);
    let pressed = tap(&mut h, Key::Escape);
    assert_eq!(
        h.state().plain_closed,
        vec![pressed],
        "the plain modal saw the Escape"
    );
    steps(&mut h, 4);
    assert!(log(&h).is_empty(), "{:?}", log(&h));

    h.state_mut().plain = true;
    steps(&mut h, 3);
    tap(&mut h, Key::Enter);
    steps(&mut h, 4);
    assert!(log(&h).is_empty(), "{:?}", log(&h));
    assert!(h.state().plain);
}

#[test]
fn escape_with_open_popup_closes_only_the_popup() {
    let mut world = World::with(&[cancel("A")]);
    world.combo = Some("A");
    world.combo_value = 1;
    let mut h = harness(world);
    let pos = h.get_by_role(Role::ComboBox).rect().center();
    click_at(&mut h, pos);
    steps(&mut h, 2);
    assert!(egui::Popup::is_any_open(&h.ctx), "the drop-down is open");
    tap(&mut h, Key::Escape);
    steps(&mut h, 4);
    assert!(
        !egui::Popup::is_any_open(&h.ctx),
        "Escape closed the drop-down"
    );
    assert!(log(&h).is_empty(), "{:?}", log(&h));
    assert!(h.state().is_open("A"));
}

#[test]
fn enter_while_a_popup_closes_is_not_routed() {
    let mut world = World::with(&[accept("A")]);
    world.combo = Some("A");
    world.combo_value = 1;
    let mut h = harness(world);
    let pos = h.get_by_role(Role::ComboBox).rect().center();
    click_at(&mut h, pos);
    steps(&mut h, 2);
    assert!(egui::Popup::is_any_open(&h.ctx));
    assert!(h.ctx.memory(|m| m.focused()).is_none());
    let pos = center(&h, "Item two");
    click_with_key(&mut h, pos, Key::Enter);
    steps(&mut h, 3);
    assert!(
        !egui::Popup::is_any_open(&h.ctx),
        "the click closed the drop-down"
    );
    assert_eq!(h.state().combo_value, 2);
    assert!(log(&h).is_empty(), "{:?}", log(&h));
}

#[test]
fn enter_on_focused_button_presses_only_that_button() {
    let world = World::with(&[accept("A")])
        .button("A", "A: First", Act::Count)
        .button("A", "A: Second", Act::Count);
    let mut h = harness(world);
    focus(&mut h, "A: Second");
    tap(&mut h, Key::Enter);
    steps(&mut h, 4);
    let clicks: Vec<_> = h.state().clicks.iter().map(|c| c.1).collect();
    assert_eq!(clicks, vec!["A: Second"]);
    assert!(log(&h).is_empty(), "{:?}", log(&h));
}

#[test]
fn enter_in_multiline_editor_is_a_newline() {
    let mut world = World::with(&[accept("A")]);
    world.multiline = Some("A");
    world.multiline_text = "TE1ST".to_owned();
    let mut h = harness(world);
    let pos = h.get_by_role(Role::MultilineTextInput).rect().center();
    click_at(&mut h, pos);
    steps(&mut h, 3);
    tap(&mut h, Key::Enter);
    steps(&mut h, 4);
    assert!(
        h.state().multiline_text.contains('\n'),
        "{:?}",
        h.state().multiline_text
    );
    assert!(log(&h).is_empty(), "{:?}", log(&h));
}

#[test]
fn enter_in_single_line_field_is_accept() {
    let mut world = World::with(&[accept("A")]);
    world.single = Some("A");
    world.single_text = "JO50AA".to_owned();
    let mut h = harness(world);
    let pos = h.get_by_role(Role::TextInput).rect().center();
    click_at(&mut h, pos);
    steps(&mut h, 3);
    assert!(h.ctx.memory(|m| m.focused()).is_some());
    let pressed = tap(&mut h, Key::Enter);
    steps(&mut h, 4);
    assert_eq!(log(&h), vec![(pressed + 2, "A", 0, Got::Enter)]);
    assert_eq!(h.state().single_text, "JO50AA");
}

#[test]
fn backdrop_click_closes_nothing_unless_enabled() {
    let mut h = harness(World::with(&[cancel("A")]));
    click_at(&mut h, pos2(5.0, 5.0));
    steps(&mut h, 4);
    assert!(log(&h).is_empty(), "{:?}", log(&h));
    assert!(h.state().is_open("A"));

    let mut h = harness(World::with(&[Spec {
        outside: true,
        ..spec("C")
    }]));
    click_at(&mut h, pos2(5.0, 5.0));
    steps(&mut h, 2);
    assert_eq!(
        log(&h).iter().map(|e| (e.1, e.3)).collect::<Vec<_>>(),
        vec![("C", Got::Close)]
    );
}

#[test]
fn close_button_gives_close() {
    let mut h = harness(World::with(&[spec("D")]));
    let pos = center(&h, "×");
    click_at(&mut h, pos);
    steps(&mut h, 2);
    assert_eq!(
        log(&h).iter().map(|e| (e.1, e.3)).collect::<Vec<_>>(),
        vec![("D", Got::Close)]
    );
}

#[test]
fn message_box_ignores_escape_enter_and_backdrop() {
    let mut world = World::with(&[Spec {
        accept: true,
        ..cancel("A")
    }]);
    world.msgbox = true;
    let mut h = harness(world);
    tap(&mut h, Key::Escape);
    steps(&mut h, 3);
    tap(&mut h, Key::Enter);
    steps(&mut h, 3);
    click_at(&mut h, pos2(5.0, 5.0));
    steps(&mut h, 3);
    assert!(h.state().msgbox, "the message box is still open");
    assert!(h.state().answers.is_empty(), "{:?}", h.state().answers);
    assert!(log(&h).is_empty(), "{:?}", log(&h));

    let pos = center(&h, "No");
    click_at(&mut h, pos);
    steps(&mut h, 3);
    assert_eq!(
        h.state().answers.iter().map(|a| a.1).collect::<Vec<_>>(),
        vec![MsgAnswer::No]
    );
    assert!(log(&h).is_empty(), "{:?}", log(&h));
}

/// Drag the Resize corner of dialog `name` by `delta`; the client before and after.
fn drag_corner(h: &mut Harness<'_, World>, name: &str, delta: Vec2) -> (Rect, Rect) {
    let before = dialog::last_frame(&h.ctx, name).expect("frame info").client;
    // The centre of the Resize corner (`resize_corner_size` 12 at the client's corner), so the
    // press itself requests no size change.
    let start = before.max - vec2(6.0, 6.0);
    push(h, Event::PointerMoved(start));
    h.step();
    pointer(h, start, true);
    h.step();
    for i in 1..=10 {
        push(h, Event::PointerMoved(start + delta * (i as f32 / 10.0)));
        h.step();
    }
    pointer(h, start + delta, false);
    h.step();
    steps(h, 3);
    let after = dialog::last_frame(&h.ctx, name).expect("frame info").client;
    (before, after)
}

#[test]
fn live_client_follows_the_resize_handle() {
    let mut h = harness(World::with(&[Spec {
        live: true,
        ..spec("E")
    }]));
    let (before, after) = drag_corner(&mut h, "E", vec2(100.0, 80.0));
    assert_eq!(before.size(), SIZE);
    let grown = after.size() - before.size();
    assert!(
        (grown - vec2(100.0, 80.0)).length() < 1.5,
        "the live client grew by {grown:?}"
    );

    let mut h = harness(World::with(&[spec("F")]));
    let (before, after) = drag_corner(&mut h, "F", vec2(100.0, 80.0));
    assert_eq!(before.size(), SIZE);
    assert_eq!(after.size(), SIZE, "the Designer client stays");
}

/// D-051: a dialog keeps its top-left corner while its Resize handle is dragged, also when the
/// drag would take its frame past the bottom of a 768-high window: the frame stops at the
/// window edge and the client scrolls.
#[test]
fn resize_drag_keeps_the_top_left_corner() {
    let mut h = harness_sized(
        World::with(&[Spec {
            live: true,
            size: vec2(600.0, 500.0),
            ..spec("H")
        }]),
        vec2(1366.0, 768.0),
    );
    steps(&mut h, 2);
    let start = dialog::last_frame(&h.ctx, "H").expect("frame info");
    let (_, after) = drag_corner(&mut h, "H", vec2(120.0, 260.0));
    let end = dialog::last_frame(&h.ctx, "H").expect("frame info");
    assert!(after.height() > 500.0, "{after:?}");
    assert!(
        (end.outer.min - start.outer.min).length() < 0.5,
        "moved from {:?} to {:?}",
        start.outer.min,
        end.outer.min
    );
    assert!(
        end.viewport.expand(0.5).contains_rect(end.outer),
        "{:?} inside {:?}",
        end.outer,
        end.viewport
    );
}

#[test]
fn frame_fits_the_viewport() {
    let mut h = harness_sized(
        World::with(&[Spec {
            size: vec2(1008.0, 729.0),
            ..spec("G")
        }]),
        vec2(900.0, 600.0),
    );
    steps(&mut h, 2);
    let info = dialog::last_frame(&h.ctx, "G").expect("frame info");
    assert_eq!(info.viewport.size(), vec2(900.0, 600.0));
    assert!(
        info.viewport.expand(0.5).contains_rect(info.outer),
        "{:?} inside {:?}",
        info.outer,
        info.viewport
    );
    assert_eq!(info.client.size(), vec2(1008.0, 729.0));
    assert!(info.scroll_viewport.width() < info.client.width());
    assert!(info.scroll_viewport.height() < info.client.height());
}
