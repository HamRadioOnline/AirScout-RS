//! CAT tab (`tab_Options_CAT`, `OptionsDlg.cs:2744-3080`): the `Activate CAT Interface` group
//! with the refresh rate, the rig list, the serial port settings with the poll interval and the
//! timeout, and the operating instructions, all at their Designer rects. Every group follows the
//! activation and the port group is disabled for OmniRig (`:2867-2909`); the serial fields and
//! the poll interval are consumed by the native Hamlib engine only (capability guard). The
//! Rust-only rigctld and Hamlib rows follow in `gb_Options_CAT_Rust` (D-037).

use super::fields::{
    fitted_checkbox, fitted_label, fitted_wrapped_label, text_field, whole_number,
    whole_number_step,
};
use crate::ui::forms::geometry::designer_rect;
use crate::ui::forms::trace::{self, Kind};
use crate::ui::forms::widgets;
use as_cat::{hamlib_available, omnirig_available};
use as_settings::{Cat, CatEngine, FlowControl, Parity, Settings, StopBits};
use eframe::egui::{self, vec2, Color32, ComboBox, Rect, Ui};

/// `cb_Options_CAT_Baudrate` items (`OptionsDlg.cs:2793`).
const BAUDRATES: [u32; 15] = [
    110, 300, 600, 1200, 2400, 4800, 9600, 14400, 19200, 38400, 56000, 57600, 115200, 128000,
    256000,
];
/// `cb_Options_CAT_DataBits` items (`:2802`).
const DATA_BITS: [u8; 4] = [5, 6, 7, 8];
/// `cb_Options_CAT_Parity` items (`PARITY`, `:2811`).
const PARITIES: [(Parity, &str); 5] = [
    (Parity::None, "None"),
    (Parity::Odd, "Odd"),
    (Parity::Even, "Even"),
    (Parity::Mark, "Mark"),
    (Parity::Space, "Space"),
];
/// `cb_Options_CAT_StopBits` items (`STOPBITS`, `:2820`).
const STOP_BITS: [(StopBits, &str); 3] = [
    (StopBits::One, "1"),
    (StopBits::One5, "1,5"),
    (StopBits::Two, "2"),
];
/// `cb_Options_CAT_RTS` and `cb_Options_CAT_DTR` items (`FLOWCONTROL`, `:2829`, `:2838`).
const FLOW: [(FlowControl, &str); 3] = [
    (FlowControl::Low, "Low"),
    (FlowControl::High, "High"),
    (FlowControl::Handshake, "Handshake"),
];

/// `ud_Options_CAT_Update`, `ud_Options_CAT_Poll` and `ud_Options_CAT_Timeout`: 100 ... 10 000 ms
/// in steps of 100 (`OptionsDlg.Designer.cs`).
const MS_RANGE: std::ops::RangeInclusive<u64> = 100..=10_000;
const MS_STEP: f64 = 100.0;

/// The rigctld row of `cb_Options_CAT_Rig`.
const RIGCTLD: &str = "[rigctld] Hamlib rigctld (TCP)";
/// The native Hamlib row of `cb_Options_CAT_Rig`.
const HAMLIB: &str = "[Hamlib] native library";

/// The gap between the Operating Instructions and the Rust-only group, and around its rows.
const GAP: f32 = 6.0;

/// The rows of `cb_Options_CAT_Rig` (Decision 11): `[None]`, the four OmniRig rigs where OmniRig
/// exists, rigctld and the native library where it is compiled in. A row is the engine, the
/// OmniRig rig it picks (if any) and its text.
pub fn rig_rows() -> Vec<(CatEngine, Option<u8>, String)> {
    let mut v = vec![(CatEngine::None, None, "[None]".to_string())];
    if omnirig_available() {
        for n in 1..=4u8 {
            v.push((CatEngine::OmniRig, Some(n), omnirig_rig_text(n)));
        }
    }
    v.push((CatEngine::Rigctld, None, RIGCTLD.to_string()));
    if hamlib_available() {
        v.push((CatEngine::Hamlib, None, HAMLIB.to_string()));
    }
    v
}

/// What `cb_Options_CAT_Rig` shows for the stored engine.
fn rig_text(c: &Cat) -> String {
    match c.engine {
        CatEngine::None => "[None]".to_string(),
        CatEngine::Rigctld => RIGCTLD.to_string(),
        CatEngine::OmniRig if omnirig_available() => omnirig_rig_text(c.omnirig_rig),
        CatEngine::OmniRig => "[OmniRig] not available on this system".to_string(),
        CatEngine::Hamlib if hamlib_available() => HAMLIB.to_string(),
        CatEngine::Hamlib => "[Hamlib] not available in this build".to_string(),
    }
}

/// The text of OmniRig rig `rig`, clamped to 1..=4 as `cat_config` does, so a hand-edited
/// setting shows the rig the CAT worker uses.
pub fn omnirig_rig_text(rig: u8) -> String {
    format!("[OmniRig] Rig {}", rig.clamp(1, 4))
}

/// The engine descriptions of `richTextBox3` and `richTextBox5`, numbered (Decision 11).
fn engine_descriptions() -> Vec<String> {
    let mut v = Vec::new();
    if omnirig_available() {
        v.push(
            "OmniRig V1.19 or V2.x via ActiveX (Windows only)\n(multiple access to rig from \
             different applications possible)",
        );
    }
    v.push(
        "Hamlib rigctld via TCP (all systems)\n(rigctld must be running; several programs can \
         share the rig through it)",
    );
    if hamlib_available() {
        v.push("Hamlib native library (needs libhamlib, exclusive access to the rig)");
    }
    v.iter()
        .enumerate()
        .map(|(i, t)| format!("{}. {t}", i + 1))
        .collect()
}

/// The serial ports of this computer, read on page entry (`GetPortNames`, `OptionsDlg.cs:2784`).
pub fn port_names() -> Vec<String> {
    serial2::SerialPort::available_ports()
        .map(|ports| {
            ports
                .iter()
                .map(|p| p.to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default()
}

/// Reasons the CAT tab cannot be applied. Only an active rigctld engine has fields to check.
pub fn validate(s: &Settings) -> Vec<String> {
    let mut e = Vec::new();
    let c = &s.cat;
    if c.activate && c.engine == CatEngine::Rigctld {
        if c.rigctld_host.trim().is_empty() {
            e.push("CAT: the rigctld host must not be empty.".to_string());
        }
        if c.rigctld_port == 0 {
            e.push("CAT: the rigctld port must be between 1 and 65535.".to_string());
        }
    }
    e
}

/// The CAT page; `ports` are the serial ports read on entering it.
pub fn show(ui: &mut Ui, s: &mut Settings, ports: &[String]) {
    let body = ui.max_rect();
    let c = &mut s.cat;
    let activate = designer_rect(body, [20, 12], [634, 49]);
    activate_group(ui, c, activate);
    let active = c.activate;

    let rig = designer_rect(body, [21, 67], [396, 277]);
    enabled_scope(ui, active, rig, |ui| rig_group(ui, c, rig));

    // `cb_Options_CAT_Activate_CheckedChanged` (`:2867-2895`): the port group is disabled for
    // OmniRig. Its serial fields and the poll interval are read by the native Hamlib engine
    // only; the timeout also by rigctld.
    let port = designer_rect(body, [423, 67], [231, 277]);
    let serial = c.engine == CatEngine::Hamlib && hamlib_available();
    enabled_scope(ui, active && c.engine != CatEngine::OmniRig, port, |ui| {
        port_group(ui, c, ports, serial, port)
    });

    let instructions = designer_rect(body, [21, 350], [633, 121]);
    enabled_scope(ui, active, instructions, |ui| {
        instructions_group(ui, instructions)
    });

    let mut covered = activate.union(instructions);
    if let Some(group) = rust_group_rect(ui, c, instructions) {
        enabled_scope(ui, active, group, |ui| rust_group(ui, c, group));
        covered = covered.union(group);
    }
    ui.advance_cursor_after_rect(covered);
}

/// Runs `f` in a child `Ui` scoped to `rect`, enabled or not.
fn enabled_scope(ui: &mut Ui, enabled: bool, rect: Rect, f: impl FnOnce(&mut Ui)) {
    widgets::scoped(ui, rect, |ui| {
        ui.add_enabled_ui(enabled, f);
    });
}

/// `groupBox57` "Activate CAT Interface".
fn activate_group(ui: &mut Ui, c: &mut Cat, group: Rect) {
    widgets::group_box(ui, "groupBox57", "Activate CAT Interface", group, |ui| {
        fitted_checkbox(
            ui,
            "cb_Options_CAT_Activate",
            "Activate CAT Interface",
            &mut c.activate,
            designer_rect(group, [19, 19], [134, 17]),
            // ends before `label189`
            designer_rect(group, [0, 0], [433, 49]),
        );
        let field = designer_rect(group, [549, 18], [69, 20]);
        let caption = fitted_label(
            ui,
            "label189",
            "CAT Refresh [ms]:",
            designer_rect(group, [433, 20], [93, 13]),
            field.left(),
        );
        // `ud_Options_CAT_Update.Enabled` follows the activation (`:2889`, `:2903`).
        let active = c.activate;
        ui.add_enabled_ui(active, |ui| {
            whole_number_step(
                ui,
                "ud_Options_CAT_Update",
                &mut c.update_ms,
                MS_RANGE,
                MS_STEP,
                field,
            )
            .labelled_by(caption.id);
        });
    });
}

/// `gb_Options_CAT_RigType`: the rig list and the engine descriptions.
fn rig_group(ui: &mut Ui, c: &mut Cat, group: Rect) {
    widgets::group_box(ui, "gb_Options_CAT_RigType", "Rig Type", group, |ui| {
        let combo = designer_rect(group, [194, 19], [170, 21]);
        // `UseMnemonic = false` (`Designer.cs:5683`): the ampersand is literal text.
        let caption = fitted_label(
            ui,
            "label199",
            "Select CAT-Engine & Rig-Type:",
            designer_rect(group, [27, 22], [155, 13]),
            combo.left(),
        );
        trace::record(ui, "cb_Options_CAT_Rig", Kind::Text, "", combo);
        widgets::scoped(ui, combo, |ui| {
            ComboBox::from_id_salt("cb_Options_CAT_Rig")
                .width(combo.width())
                .truncate()
                .selected_text(rig_text(c))
                .show_ui(ui, |ui| {
                    for (engine, rig, text) in rig_rows() {
                        let selected = c.engine == engine
                            && rig.is_none_or(|n| c.omnirig_rig.clamp(1, 4) == n);
                        if ui.selectable_label(selected, text).clicked() {
                            c.engine = engine;
                            if let Some(n) = rig {
                                c.omnirig_rig = n;
                            }
                        }
                    }
                })
                .response
                .labelled_by(caption.id);
        });

        let engines = engine_descriptions();
        let boxes = [
            (
                "richTextBox2",
                "AirScout supports the following CAT-Engines:".to_string(),
                [18, 49],
                [372, 18],
            ),
            ("richTextBox3", engines[0].clone(), [18, 77], [372, 43]),
            (
                "richTextBox5",
                engines.get(1).cloned().unwrap_or_default(),
                [18, 121],
                [372, 32],
            ),
            (
                "richTextBox4",
                "Rig must support a minimum of CAT control capabilities:\n- set frequency of VFO \
                 A and VFO B\n- set/reset Split Mode"
                    .to_string(),
                [18, 170],
                [372, 96],
            ),
        ];
        for (name, text, at, size) in boxes {
            fitted_wrapped_label(ui, name, &text, designer_rect(group, at, size));
        }
    });
}

/// A drop-down list at its Designer `rect`, named by `caption`, showing `shown` and offering
/// `items`; a click on an item stores it in `value`.
fn pick<T: PartialEq + Copy>(
    ui: &mut Ui,
    name: &str,
    caption: egui::Id,
    value: &mut T,
    shown: String,
    items: &[(T, String)],
    rect: Rect,
) {
    trace::record(ui, name, Kind::Text, "", rect);
    widgets::scoped(ui, rect, |ui| {
        ComboBox::from_id_salt(name)
            .width(rect.width())
            .truncate()
            .selected_text(shown)
            .show_ui(ui, |ui| {
                for (v, text) in items {
                    ui.selectable_value(value, *v, text);
                }
            })
            .response
            .labelled_by(caption);
    });
}

fn named<T: Copy>(items: &[(T, &str)]) -> Vec<(T, String)> {
    items.iter().map(|(v, n)| (*v, n.to_string())).collect()
}

fn text_of<T: PartialEq>(items: &[(T, &str)], value: &T) -> String {
    items
        .iter()
        .find(|(v, _)| v == value)
        .map_or_else(String::new, |(_, n)| n.to_string())
}

/// The width of the drop-down button of the PortName box.
const ARROW_WIDTH: f32 = 22.0;

/// `cb_Options_CAT_PortName`: an editable box (a port that is not plugged in can be typed) with
/// a drop-down of the ports of this computer and the stored name.
fn port_name(ui: &mut Ui, caption: egui::Id, value: &mut String, ports: &[String], rect: Rect) {
    trace::record(ui, "cb_Options_CAT_PortName", Kind::Text, "", rect);
    let text = Rect::from_min_size(rect.min, vec2(rect.width() - ARROW_WIDTH, rect.height()));
    let arrow = Rect::from_min_max(egui::pos2(text.right(), rect.top()), rect.max);
    ui.put(
        text,
        egui::TextEdit::singleline(value)
            .desired_width(text.width())
            .min_size(text.size()),
    )
    .labelled_by(caption);
    let mut items: Vec<String> = ports.to_vec();
    if !value.is_empty() && !items.contains(value) {
        items.push(value.clone());
    }
    widgets::scoped(ui, arrow, |ui| {
        ComboBox::from_id_salt("cb_Options_CAT_PortName")
            .width(0.0)
            .selected_text("")
            .show_ui(ui, |ui| {
                ui.set_min_width(rect.width());
                for p in &items {
                    if ui.selectable_label(p == value, p).clicked() {
                        *value = p.clone();
                    }
                }
            })
            .response
            .labelled_by(caption);
    });
}

/// `gb_Options_CAT_PortSettings`. `serial`: the serial fields and the poll interval are enabled.
fn port_group(ui: &mut Ui, c: &mut Cat, ports: &[String], serial: bool, group: Rect) {
    widgets::group_box(
        ui,
        "gb_Options_CAT_PortSettings",
        "Serial Port Settings",
        group,
        |ui| {
            // A label and its control: the label at x 30, the combo boxes at x 108.
            let row = |ui: &mut Ui, name: &str, text: &str, y: i32, size: [i32; 2], x: i32| {
                let field = designer_rect(group, [x, y - 3], [107, 21]);
                fitted_label(
                    ui,
                    name,
                    text,
                    designer_rect(group, [30, y], size),
                    field.left(),
                )
            };
            ui.add_enabled_ui(serial, |ui| {
                let caption = row(ui, "label197", "PortName:", 22, [57, 13], 108);
                port_name(
                    ui,
                    caption.id,
                    &mut c.port_name,
                    ports,
                    designer_rect(group, [108, 19], [107, 21]),
                );
                let caption = row(ui, "label196", "Baudrate:", 49, [53, 13], 108);
                let bauds: Vec<_> = BAUDRATES.iter().map(|b| (*b, b.to_string())).collect();
                let shown = c.baudrate.to_string();
                pick(
                    ui,
                    "cb_Options_CAT_Baudrate",
                    caption.id,
                    &mut c.baudrate,
                    shown,
                    &bauds,
                    designer_rect(group, [108, 46], [107, 21]),
                );
                let caption = row(ui, "label195", "Databits:", 76, [49, 13], 108);
                let bits: Vec<_> = DATA_BITS.iter().map(|b| (*b, b.to_string())).collect();
                let shown = c.data_bits.to_string();
                pick(
                    ui,
                    "cb_Options_CAT_DataBits",
                    caption.id,
                    &mut c.data_bits,
                    shown,
                    &bits,
                    designer_rect(group, [108, 73], [107, 21]),
                );
                let caption = row(ui, "label194", "Parity:", 103, [36, 13], 108);
                let shown = text_of(&PARITIES, &c.parity);
                pick(
                    ui,
                    "cb_Options_CAT_Parity",
                    caption.id,
                    &mut c.parity,
                    shown,
                    &named(&PARITIES),
                    designer_rect(group, [108, 100], [107, 21]),
                );
                let caption = row(ui, "label193", "Stopbits:", 130, [48, 13], 108);
                let shown = text_of(&STOP_BITS, &c.stop_bits);
                pick(
                    ui,
                    "cb_Options_CAT_StopBits",
                    caption.id,
                    &mut c.stop_bits,
                    shown,
                    &named(&STOP_BITS),
                    designer_rect(group, [108, 127], [107, 21]),
                );
                let caption = row(ui, "label192", "RTS:", 157, [32, 13], 108);
                let shown = text_of(&FLOW, &c.rts);
                pick(
                    ui,
                    "cb_Options_CAT_RTS",
                    caption.id,
                    &mut c.rts,
                    shown,
                    &named(&FLOW),
                    designer_rect(group, [108, 154], [107, 21]),
                );
                let caption = row(ui, "label191", "DTR:", 184, [33, 13], 108);
                let shown = text_of(&FLOW, &c.dtr);
                pick(
                    ui,
                    "cb_Options_CAT_DTR",
                    caption.id,
                    &mut c.dtr,
                    shown,
                    &named(&FLOW),
                    designer_rect(group, [108, 181], [107, 21]),
                );
                let field = designer_rect(group, [146, 209], [69, 20]);
                let caption = fitted_label(
                    ui,
                    "label190",
                    "Poll Int [ms]:",
                    designer_rect(group, [30, 211], [64, 13]),
                    field.left(),
                );
                whole_number_step(
                    ui,
                    "ud_Options_CAT_Poll",
                    &mut c.poll_ms,
                    MS_RANGE,
                    MS_STEP,
                    field,
                )
                .labelled_by(caption.id);
            });
            // rigctld reads the timeout too (`cat_config`), so it follows the group only.
            let field = designer_rect(group, [146, 235], [69, 20]);
            let caption = fitted_label(
                ui,
                "label149",
                "Timeout [ms]:",
                designer_rect(group, [30, 237], [70, 13]),
                field.left(),
            );
            whole_number_step(
                ui,
                "ud_Options_CAT_Timeout",
                &mut c.timeout_ms,
                MS_RANGE,
                MS_STEP,
                field,
            )
            .labelled_by(caption.id);
        },
    );
}

/// `gb_Options_CAT_OperatingInstructions` with `richTextBox1`.
fn instructions_group(ui: &mut Ui, group: Rect) {
    let mut text = String::from(
        "CAT control is introduced for Doppler shift compensation (see \"Track\" tab for \
         details). \nAirScout is calculating tracking and Doppler shifts once per second by \
         default. Each communication with rig must be completed within this period.",
    );
    if omnirig_available() {
        text.push_str(
            "  The  recommended settings for OmniRig are:\n\n- Polling interval:               \
             100ms ...500ms\n- Timeout:                           500ms .. 1sec (essential for \
             OmniRig)\nRig 3 and Rig 4 need OmniRig V2.x.",
        );
    }
    widgets::group_box(
        ui,
        "gb_Options_CAT_OperatingInstructions",
        "Operating Instructions",
        group,
        |ui| {
            fitted_wrapped_label(
                ui,
                "richTextBox1",
                &text,
                designer_rect(group, [18, 19], [609, 109]),
            );
        },
    );
}

/// The rigctld safety note of `gb_Options_CAT_Rust`.
const RIGCTLD_SECURITY: &str = "rigctld is reached over plain TCP without authentication; keep \
it on this computer or a trusted network.";

/// The width of the rows of `gb_Options_CAT_Rust` (the group less its 18 pt margins).
fn note_width(instructions: Rect) -> f32 {
    instructions.width() - 36.0
}

/// The rect of `gb_Options_CAT_Rust` below the Operating Instructions, or `None` when the chosen
/// engine has no Rust-only rows (rigctld: host and port; native Hamlib: the rig model).
fn rust_group_rect(ui: &Ui, c: &Cat, instructions: Rect) -> Option<Rect> {
    let height = match c.engine {
        CatEngine::Rigctld => {
            let note = ui
                .painter()
                .layout(
                    RIGCTLD_SECURITY.to_string(),
                    egui::TextStyle::Body.resolve(ui.style()),
                    Color32::WHITE,
                    note_width(instructions),
                )
                .size()
                .y;
            50.0 + note.ceil() + GAP
        }
        CatEngine::Hamlib if hamlib_available() => 50.0 + GAP,
        _ => return None,
    };
    Some(Rect::from_min_size(
        egui::pos2(instructions.left(), instructions.bottom() + GAP),
        vec2(instructions.width(), height),
    ))
}

/// `gb_Options_CAT_Rust` (D-037): the settings of the Rust engines, after the original controls.
fn rust_group(ui: &mut Ui, c: &mut Cat, group: Rect) {
    widgets::group_box(
        ui,
        "gb_Options_CAT_Rust",
        "Engine Settings",
        group,
        |ui| match c.engine {
            CatEngine::Rigctld => {
                let host = designer_rect(group, [130, 22], [200, 22]);
                let caption = fitted_label(
                    ui,
                    "lbl_Options_CAT_RigctldHost",
                    "Host:",
                    designer_rect(group, [18, 26], [40, 13]),
                    host.left(),
                );
                text_field(ui, "tb_Options_CAT_RigctldHost", &mut c.rigctld_host, host)
                    .labelled_by(caption.id);
                let port = designer_rect(group, [400, 22], [69, 22]);
                let caption = fitted_label(
                    ui,
                    "lbl_Options_CAT_RigctldPort",
                    "Port:",
                    designer_rect(group, [350, 26], [40, 13]),
                    port.left(),
                );
                whole_number(
                    ui,
                    "tb_Options_CAT_RigctldPort",
                    &mut c.rigctld_port,
                    0..=u16::MAX,
                    port,
                )
                .labelled_by(caption.id);
                let note = Rect::from_min_size(
                    egui::pos2(group.left() + 18.0, group.top() + 50.0),
                    vec2(note_width(group), group.height() - 50.0 - GAP),
                );
                fitted_wrapped_label(
                    ui,
                    "lbl_Options_CAT_RigctldSecurity",
                    RIGCTLD_SECURITY,
                    note,
                );
            }
            CatEngine::Hamlib => {
                let model = designer_rect(group, [130, 22], [80, 22]);
                let caption = fitted_label(
                    ui,
                    "lbl_Options_CAT_HamlibModel",
                    "Hamlib Rig Model:",
                    designer_rect(group, [18, 26], [100, 13]),
                    model.left(),
                );
                whole_number(
                    ui,
                    "tb_Options_CAT_HamlibModel",
                    &mut c.hamlib_model,
                    0..=u32::MAX,
                    model,
                )
                .labelled_by(caption.id);
            }
            _ => {}
        },
    );
}
