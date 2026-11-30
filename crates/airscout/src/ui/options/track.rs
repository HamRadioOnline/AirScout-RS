//! Track tab (`tab_Options_Track`, `OptionsDlg.cs:2617-2742`): the `Activate Tracking` group with
//! the refresh rate and the time offset, the serial (GS-232A), UDP, DDE and `azel.dat` outputs
//! of the Track worker and the Doppler group, all at their Designer rects. The output groups
//! follow tracking (`cb_Options_Track_Activate_CheckedChanged`, `:2682-2703`); the DDE group is
//! also disabled off Windows. The Doppler group needs tracking and the activated CAT interface
//! (CAT tab, `tab_Options_Track_Enter`, `:2620-2628`).

use super::fields::{
    fitted_checkbox, fitted_label, fitted_radio, fitted_wrapped_label, read_only_text, text_field,
    whole_number,
};
use crate::ui::forms::geometry::designer_rect;
use crate::ui::forms::widgets;
use as_settings::{
    Doppler, DopplerStrategy, Settings, Track, TrackDde, TrackFile, TrackSerial, TrackUdp,
};
use eframe::egui::{Rect, Ui};

/// Baudrates `tc_Track_Validating` accepts for the serial rotator (`:2670`).
pub const BAUDRATES: [u32; 14] = [
    50, 100, 110, 150, 300, 600, 1200, 2400, 4800, 9600, 19200, 38400, 57600, 115200,
];

/// The tooltip of the DDE group off Windows (capability guard: DDE is a Windows API).
pub const DDE_OFF_WINDOWS: &str = "DDE output is available on Windows only.";

/// The tooltip of `gb_Options_Track_File`: where the Rust port writes `azel.dat`.
const FILE_HINT: &str = "Writes azel.dat to the Tmp folder of the data directory.";

/// `tt_Options` text of `tb_Options_Track_DialFreq` (`OptionsDlg.Designer.cs:892-893`).
const DIAL_FREQ_TIP: &str =
    "This is the RX frequency of your rig. To change this, simply dial on your rig when not in \
     tracking mode.";

/// `label155.Text`.
const LABEL155: &str = "You can see the dial frequency from rig here and choose how to compensate \
Doppler shift on your site and on DX site.";

/// Reasons the Track tab cannot be applied (`tc_Track_Validating`, `:2663-2678`, checked always).
pub fn validate(s: &Settings) -> Vec<String> {
    let mut e = Vec::new();
    if s.track.udp_wintest_port == s.track.udp_airscout_port {
        e.push("Track: Win-Test port and AirScout port must have different values.".to_string());
    }
    if !BAUDRATES.contains(&s.track.serial_baudrate) {
        e.push(format!(
            "Track: This is not a valid baudrate: {}\nValid baudrates are:\n\n50, 100, 110, 150, \
             300, 600, 1200, 2400, 4800, 9600, 19200, 38400, 57600, 115200",
            s.track.serial_baudrate
        ));
    }
    e
}

pub fn show(ui: &mut Ui, s: &mut Settings) {
    let body = ui.max_rect();
    let activate = designer_rect(body, [16, 13], [640, 45]);
    activate_group(ui, &mut s.track, activate);

    let active = s.track.activate;
    let t = &mut s.track;
    let serial = designer_rect(body, [16, 64], [309, 90]);
    enabled_scope(ui, active, serial, |ui| serial_group(ui, t, serial));
    let udp = designer_rect(body, [331, 64], [325, 90]);
    enabled_scope(ui, active, udp, |ui| udp_group(ui, t, udp));
    let dde = designer_rect(body, [16, 160], [309, 80]);
    enabled_scope(ui, active && cfg!(windows), dde, |ui| dde_group(ui, t, dde));
    let file = designer_rect(body, [331, 160], [325, 80]);
    enabled_scope(ui, active, file, |ui| file_group(ui, t, file));

    // `tab_Options_Track_Enter` (:2621-2628) and `cb_Options_CAT_Activate_CheckedChanged`
    // (:2896-2899): the group follows both activations.
    let doppler = designer_rect(body, [16, 246], [640, 226]);
    let enabled = s.cat.activate && s.track.activate;
    enabled_scope(ui, enabled, doppler, |ui| {
        doppler_group(ui, &mut s.doppler, doppler)
    });

    ui.advance_cursor_after_rect(activate.union(doppler));
}

/// Runs `f` in a child `Ui` scoped to `rect`, enabled or not.
fn enabled_scope(ui: &mut Ui, enabled: bool, rect: Rect, f: impl FnOnce(&mut Ui)) {
    widgets::scoped(ui, rect, |ui| {
        ui.add_enabled_ui(enabled, f);
    });
}

/// `groupBox28` "Activate Tracking".
fn activate_group(ui: &mut Ui, t: &mut Track, group: Rect) {
    widgets::group_box(ui, "groupBox28", "Activate Tracking", group, |ui| {
        fitted_checkbox(
            ui,
            "cb_Options_Track_Activate",
            "Activate Tracking",
            &mut t.activate,
            designer_rect(group, [13, 15], [129, 24]),
            // ends before `label151`
            designer_rect(group, [0, 0], [205, 45]),
        );
        // `Int32TextBox` 100 ... 10 000 ms (`Designer.cs:7726-7727`), `Track_Update`.
        let field = designer_rect(group, [332, 17], [48, 22]);
        let caption = fitted_label(
            ui,
            "label151",
            "Track Refresh Rate:",
            designer_rect(group, [205, 20], [104, 13]),
            field.left(),
        );
        whole_number(ui, "int32TextBox2", &mut t.update_ms, 100..=10_000, field)
            .labelled_by(caption.id);
        widgets::label(
            ui,
            "label185",
            "ms",
            designer_rect(group, [386, 21], [20, 13]),
        );
        // `Int32TextBox` -30 ... 30 s (`Designer.cs:7710-7711`), `Track_Offset`.
        let field = designer_rect(group, [569, 17], [43, 22]);
        let caption = fitted_label(
            ui,
            "label187",
            "Tracking Time Offset:",
            designer_rect(group, [454, 20], [109, 13]),
            field.left(),
        );
        whole_number(
            ui,
            "tb_Options_Track_Offset",
            &mut t.offset_s,
            -30..=30,
            field,
        )
        .labelled_by(caption.id);
        widgets::label(
            ui,
            "label186",
            "s",
            designer_rect(group, [622, 20], [12, 13]),
        );
    });
}

/// `gb_Options_Track_Serial`: the GS-232A rotator on a serial port.
fn serial_group(ui: &mut Ui, t: &mut Track, group: Rect) {
    widgets::group_box(
        ui,
        "gb_Options_Track_Serial",
        "Rotator Control Serial Output",
        group,
        |ui| {
            let right = designer_rect(group, [128, 0], [0, 0]).left();
            let radios = [
                (
                    "rb_Options_Track_Serial_None",
                    "None",
                    TrackSerial::None,
                    [17, 19],
                    [51, 17],
                ),
                (
                    "rb_Options_Track_Serial_GS232_AZ",
                    "GS-232A Az only",
                    TrackSerial::Gs232Az,
                    [17, 42],
                    [105, 17],
                ),
                (
                    "rb_Options_Track_Serial_GS232_AZEL",
                    "GS-232A Az/El",
                    TrackSerial::Gs232AzEl,
                    [17, 65],
                    [97, 17],
                ),
            ];
            for (name, text, value, at, size) in radios {
                let rect = designer_rect(group, at, size);
                if fitted_radio(ui, name, text, t.serial == value, rect, right).clicked() {
                    t.serial = value;
                }
            }
            let port = designer_rect(group, [190, 17], [54, 22]);
            let caption = fitted_label(
                ui,
                "label87",
                "Port:",
                designer_rect(group, [134, 21], [29, 13]),
                port.left(),
            );
            text_field(ui, "tb_Options_Track_Serial_Port", &mut t.serial_port, port)
                .labelled_by(caption.id);
            // `Int32TextBox` 0 ... 115 200 (`Designer.cs:7680-7681`).
            let baudrate = designer_rect(group, [190, 40], [72, 22]);
            let caption = fitted_label(
                ui,
                "label88",
                "Baudrate:",
                designer_rect(group, [128, 44], [53, 13]),
                baudrate.left(),
            );
            whole_number(
                ui,
                "tb_Options_Track_Serial_Baudrate",
                &mut t.serial_baudrate,
                0..=115_200,
                baudrate,
            )
            .labelled_by(caption.id);
        },
    );
}

/// `gb_Options_Track_UDP`: the Win-Test or AirScout UDP broadcast.
fn udp_group(ui: &mut Ui, t: &mut Track, group: Rect) {
    widgets::group_box(
        ui,
        "gb_Options_Track_UDP",
        "Rotator Control Network Output",
        group,
        |ui| {
            let right = designer_rect(group, [219, 0], [0, 0]).left();
            let radios = [
                (
                    "rb_Options_Track_UDP_None",
                    "None",
                    TrackUdp::None,
                    [17, 19],
                    [51, 17],
                ),
                (
                    "rb_Options_Track_UDP_WinTest",
                    "UDP Broadcast (Win-Test) Az only",
                    TrackUdp::WinTest,
                    [17, 42],
                    [188, 17],
                ),
                (
                    // the Designer text ends with a space
                    "rb_Options_Track_UDP_AirScout",
                    "UDP Broadcast (AirScout) Az/El ",
                    TrackUdp::AirScout,
                    [17, 65],
                    [180, 17],
                ),
            ];
            for (name, text, value, at, size) in radios {
                let rect = designer_rect(group, at, size);
                if fitted_radio(ui, name, text, t.udp == value, rect, right).clicked() {
                    t.udp = value;
                }
            }
            // `Int32TextBox` with `MinValue = MaxValue = 0` (unbounded, `Designer.cs:7652-7667`).
            let ports = [
                (
                    "label89",
                    [219, 41],
                    "tb_Options_Track_UDP_WinTest_Port",
                    [254, 37],
                ),
                (
                    "label90",
                    [219, 64],
                    "tb_Options_Track_UDP_AirScout_Port",
                    [254, 60],
                ),
            ];
            let values = [&mut t.udp_wintest_port, &mut t.udp_airscout_port];
            for ((label, label_at, field, field_at), port) in ports.into_iter().zip(values) {
                let rect = designer_rect(group, field_at, [43, 22]);
                let caption = fitted_label(
                    ui,
                    label,
                    "Port:",
                    designer_rect(group, label_at, [29, 13]),
                    rect.left(),
                );
                whole_number(ui, field, port, 0..=u16::MAX, rect).labelled_by(caption.id);
            }
        },
    );
}

/// The radio rows of the DDE and File groups are 18 apart, the Doppler rows 19 to 22 (Designer
/// heights 17 and 13); the egui minimum widget height is 20. An 18 high radio (at least the
/// Designer height) without vertical padding keeps the rows clear of each other.
fn tight_rows(ui: &mut Ui) {
    let spacing = ui.spacing_mut();
    spacing.button_padding.y = 0.0;
    spacing.interact_size.y = 18.0;
}

/// `gb_Options_Track_DDE`: Ham Radio Deluxe over DDE (Windows only).
fn dde_group(ui: &mut Ui, t: &mut Track, group: Rect) {
    widgets::group_box(
        ui,
        "gb_Options_Track_DDE",
        "Rotator Control DDE Output",
        group,
        |ui| {
            tight_rows(ui);
            let radios = [
                (
                    "rb_Options_Track_DDE_None",
                    "None",
                    TrackDde::None,
                    [17, 19],
                    [51, 17],
                ),
                (
                    "rb_Options_Track_DDE_HRD",
                    "Ham Radio Deluxe (HRDRotator.exe)",
                    TrackDde::Hrd,
                    [17, 37],
                    [202, 17],
                ),
            ];
            for (name, text, value, at, size) in radios {
                let rect = designer_rect(group, at, size);
                let mut r = fitted_radio(ui, name, text, t.dde == value, rect, group.right());
                if !cfg!(windows) {
                    r = r.on_disabled_hover_text(DDE_OFF_WINDOWS);
                }
                if r.clicked() {
                    t.dde = value;
                }
            }
        },
    );
}

/// `gb_Options_Track_File`: `azel.dat` in the Tmp folder of the data directory.
fn file_group(ui: &mut Ui, t: &mut Track, group: Rect) {
    widgets::group_box(
        ui,
        "gb_Options_Track_File",
        "Rotator Control File Output",
        group,
        |ui| {
            tight_rows(ui);
            let radios = [
                (
                    "rb_Options_Track_File_None",
                    "None",
                    TrackFile::None,
                    [17, 19],
                    [51, 17],
                ),
                (
                    "rb_Options_Track_File_Native",
                    "Native Az/El",
                    TrackFile::Native,
                    [17, 37],
                    [85, 17],
                ),
                (
                    "rb_Options_Track_File_WSJT",
                    "WSJT Az/El",
                    TrackFile::Wsjt,
                    [17, 55],
                    [84, 17],
                ),
            ];
            for (name, text, value, at, size) in radios {
                let rect = designer_rect(group, at, size);
                let r = fitted_radio(ui, name, text, t.file == value, rect, group.right())
                    .on_hover_text(FILE_HINT)
                    .on_disabled_hover_text(FILE_HINT);
                if r.clicked() {
                    t.file = value;
                }
            }
        },
    );
}

/// A row of the Doppler table: the radio, its strategy and location, the My Station TX and RX
/// cells, the description label, the DX Station TX and RX cells. A cell is `(name, text, x, y)`.
type DopplerRow = (
    &'static str,
    DopplerStrategy,
    [i32; 2],
    [Cell; 2],
    (&'static str, &'static str, [i32; 2], [i32; 2]),
    [Cell; 2],
);
type Cell = (&'static str, &'static str, [i32; 2]);

/// The five rows of `gb_Options_Doppler` (`OptionsDlg.Designer.cs:4604-5046`).
const DOPPLER_ROWS: [DopplerRow; 5] = [
    (
        "rb_Options_Doppler_Strategy_None",
        DopplerStrategy::None,
        [16, 123],
        [
            ("label182", "no", [55, 123]),
            ("label183", "no", [102, 123]),
        ],
        ("label184", "None", [265, 123], [33, 13]),
        [
            ("label180", "no", [538, 123]),
            ("label181", "no", [585, 123]),
        ],
    ),
    (
        "rb_Options_Doppler_Strategy_A",
        DopplerStrategy::A,
        [16, 142],
        [
            ("label165", "no", [55, 142]),
            ("label160", "yes", [102, 142]),
        ],
        (
            "label156",
            "Constant TX: Both stations compensate their own RX frequency only.",
            [138, 142],
            [333, 13],
        ),
        [
            ("label172", "no", [538, 142]),
            ("label173", "yes", [585, 142]),
        ],
    ),
    (
        "rb_Options_Doppler_Strategy_B",
        DopplerStrategy::B,
        [16, 162],
        [
            ("label166", "yes", [55, 162]),
            ("label167", "no", [102, 162]),
        ],
        (
            "label157",
            "Constant RX: Both stations compensate their own TX frequency only.",
            [138, 162],
            [333, 13],
        ),
        [
            ("label174", "yes", [538, 162]),
            ("label175", "no", [585, 162]),
        ],
    ),
    (
        "rb_Options_Doppler_Strategy_C",
        DopplerStrategy::C,
        [16, 182],
        [
            ("label168", "yes", [55, 182]),
            ("label169", "yes", [102, 182]),
        ],
        (
            "label158",
            "Compensate both RX + TX at my station: DX station does nothing at all.",
            [138, 182],
            [343, 13],
        ),
        [
            ("label176", "no", [538, 182]),
            ("label177", "no", [585, 182]),
        ],
    ),
    (
        "rb_Options_Doppler_Strategy_D",
        DopplerStrategy::D,
        [16, 204],
        [
            ("label170", "yes", [55, 202]),
            ("label171", "yes", [102, 202]),
        ],
        (
            "label159",
            "Constant frequency at aircraft: Both stations have to compensate RX + TX .",
            [138, 202],
            [363, 13],
        ),
        [
            ("label178", "yes", [538, 200]),
            ("label179", "yes", [585, 200]),
        ],
    ),
];

/// The size of a `yes` cell; a `no` cell is 19 wide.
fn cell_size(text: &str) -> [i32; 2] {
    if text == "yes" {
        [23, 13]
    } else {
        [19, 13]
    }
}

/// `gb_Options_Doppler`: the dial frequency of the rig and the Doppler strategy. The dial
/// frequency is shown only: the C# box writes nothing back (`:2659-2661`).
fn doppler_group(ui: &mut Ui, d: &mut Doppler, group: Rect) {
    widgets::group_box(
        ui,
        "gb_Options_Doppler",
        "Doppler Compensation (requires activated CAT and Rig connected)",
        group,
        |ui| {
            let caption = fitted_wrapped_label(
                ui,
                "label155",
                LABEL155,
                designer_rect(group, [5, 24], [267, 60]),
            );
            read_only_text(
                ui,
                "tb_Options_Track_DialFreq",
                &d.dial_freq_hz.to_string(),
                designer_rect(group, [278, 34], [296, 31]),
            )
            .labelled_by(caption.id)
            .on_hover_text(DIAL_FREQ_TIP)
            .on_disabled_hover_text(DIAL_FREQ_TIP);
            widgets::label(
                ui,
                "label150",
                "Hz",
                designer_rect(group, [584, 41], [23, 16]),
            );

            let captions = [
                ("label152", "My Station", [51, 85], [67, 13]),
                ("label154", "Doppler Compensation", [223, 85], [134, 13]),
                ("label153", "DX Station", [538, 85], [68, 13]),
                ("label161", "TX", [51, 103], [23, 13]),
                ("label162", "RX", [94, 103], [24, 13]),
                ("label164", "TX", [538, 103], [23, 13]),
                ("label163", "RX", [581, 103], [24, 13]),
            ];
            for (name, text, at, size) in captions {
                widgets::label(ui, name, text, designer_rect(group, at, size));
            }

            // The radio rows are 19 to 22 apart.
            tight_rows(ui);
            // The descriptions end before the DX Station columns.
            let dx = designer_rect(group, [538, 0], [0, 0]).left();
            for (radio, strategy, at, mine, (name, text, text_at, size), dx_cells) in DOPPLER_ROWS {
                for (cell, text, cell_at) in mine {
                    widgets::label(
                        ui,
                        cell,
                        text,
                        designer_rect(group, cell_at, cell_size(text)),
                    );
                }
                let description =
                    fitted_label(ui, name, text, designer_rect(group, text_at, size), dx);
                for (cell, text, cell_at) in dx_cells {
                    widgets::label(
                        ui,
                        cell,
                        text,
                        designer_rect(group, cell_at, cell_size(text)),
                    );
                }
                // The radios have no text; each is named by its row description.
                let rect = designer_rect(group, at, [14, 13]);
                if widgets::radio(ui, radio, "", d.strategy == strategy, rect)
                    .labelled_by(description.id)
                    .clicked()
                {
                    d.strategy = strategy;
                }
            }
        },
    );
}
