//! Fidelity comparer: checks a drawn window's trace against a synthetic
//! reference, with the allowlist and deviations log.
//!
//! The `Window`s and traces here are built in code (no upstream text), so the
//! tests exercise the comparer rules in isolation: existence, text, container
//! path, order, extras, split ratios, dock sides, visibility, and text
//! normalisation.

mod gui_ref;

use airscout::ui::forms::trace::{Entry, Fit, Kind};
use eframe::egui::{self, pos2, vec2, Rect};
use egui_kittest::kittest::Queryable;
use gui_ref::dialog::{dialog_harness, fit_failures, inside, rect_of, settled};
use gui_ref::fidelity::{
    assert_designer_rects, assert_runtime_rect, assert_subtree, assert_window,
    assert_window_in_state, compare, trace_from_reference, Allow, Mismatch,
};
use gui_ref::model::{Control, Window};
use gui_ref::shell::{root_outcome, root_shell, shell, tile_server, CountingServices};

fn rect(min_x: f32, min_y: f32, w: f32, h: f32) -> Rect {
    Rect::from_min_size(pos2(min_x, min_y), vec2(w, h))
}

fn entry(path: &[&str], name: &str, kind: Kind, text: &str, rect: Rect) -> Entry {
    Entry {
        path: path.iter().map(|s| s.to_string()).collect(),
        name: name.to_string(),
        kind,
        text: text.to_string(),
        rect,
    }
}

fn control(
    name: &str,
    kind: &str,
    parent: &str,
    index: usize,
    text: Option<&str>,
    loc: [i32; 2],
    size: [i32; 2],
) -> Control {
    Control {
        name: name.to_string(),
        kind: kind.to_string(),
        parent: parent.to_string(),
        index,
        text: text.map(str::to_string),
        location: Some(loc),
        size: Some(size),
        dock: None,
        anchor: None,
        tab_index: None,
        visible: true,
        enabled: true,
        splitter_distance: None,
        orientation: None,
        items: vec![],
        events: vec![],
    }
}

fn docked(mut c: Control, dock: &str) -> Control {
    c.dock = Some(dock.to_string());
    c
}

/// A `ToolStripStatusLabel`/`ColumnHeader`-style flow item: no designer
/// `Location` (WinForms lays these out left-to-right in `index` order).
fn flow_item(
    name: &str,
    kind: &str,
    parent: &str,
    index: usize,
    text: &str,
    width: i32,
) -> Control {
    let mut c = control(name, kind, parent, index, Some(text), [0, 0], [width, 17]);
    c.location = None;
    c
}

/// The synthetic reference window used across most tests: a group box `gb`
/// (labels `l1` at y 10, `l2` at y 30), a vertical split `sc` (distance 600 in
/// 1000 width), and a top-docked label `ld`.
fn reference() -> Window {
    let mut w = Window::new("Test");
    w.client_size = Some([1000, 730]);
    w.controls = vec![
        control(
            "gb",
            "GroupBox",
            "$this",
            0,
            Some("Group"),
            [0, 30],
            [200, 100],
        ),
        control("l1", "Label", "gb", 0, Some("A"), [10, 10], [50, 20]),
        control("l2", "Label", "gb", 1, Some("B"), [10, 30], [50, 20]),
        {
            let mut c = control(
                "sc",
                "SplitContainer",
                "$this",
                1,
                None,
                [0, 130],
                [1000, 600],
            );
            c.splitter_distance = Some(600);
            c.orientation = Some("Vertical".to_string());
            c
        },
        docked(
            control("ld", "Label", "$this", 2, Some("D"), [0, 0], [100, 20]),
            "Top",
        ),
    ];
    w
}

/// The trace that matches [`reference`] exactly.
fn exact_trace() -> Vec<Entry> {
    vec![
        entry(
            &[],
            "gb",
            Kind::Container,
            "Group",
            rect(0.0, 30.0, 200.0, 100.0),
        ),
        entry(&["gb"], "l1", Kind::Text, "A", rect(10.0, 40.0, 50.0, 20.0)),
        entry(&["gb"], "l2", Kind::Text, "B", rect(10.0, 60.0, 50.0, 20.0)),
        entry(
            &[],
            "sc",
            Kind::Container,
            "",
            rect(0.0, 130.0, 1000.0, 600.0),
        ),
        entry(
            &["sc"],
            "sc.Panel1",
            Kind::Container,
            "",
            rect(0.0, 130.0, 600.0, 600.0),
        ),
        entry(
            &["sc"],
            "sc.Panel2",
            Kind::Container,
            "",
            rect(604.0, 130.0, 396.0, 600.0),
        ),
        entry(&[], "ld", Kind::Text, "D", rect(0.0, 0.0, 100.0, 20.0)),
    ]
}

#[test]
fn exact_trace_has_no_mismatch() {
    assert_eq!(compare(&reference(), &exact_trace(), &[], ""), vec![]);
}

#[test]
fn missing_and_wrong_text() {
    let mut t = exact_trace();
    t.retain(|e| e.name != "l2");
    t.iter_mut().find(|e| e.name == "l1").unwrap().text = "a".to_string();

    let got = compare(&reference(), &t, &[], "");
    assert_eq!(
        got,
        vec![
            Mismatch::WrongText {
                name: "l1".to_string(),
                expected: "A".to_string(),
                got: "a".to_string(),
            },
            Mismatch::Missing {
                name: "l2".to_string(),
                text: "B".to_string(),
            },
        ]
    );
}

#[test]
fn wrong_container_and_order() {
    // l2 recorded under the wrong container (top-level instead of inside gb).
    let mut t = exact_trace();
    t.iter_mut().find(|e| e.name == "l2").unwrap().path = vec![];
    assert_eq!(
        compare(&reference(), &t, &[], ""),
        vec![Mismatch::WrongContainer {
            name: "l2".to_string(),
            expected: vec!["gb".to_string()],
            got: vec![],
        }]
    );

    // l2 drawn above l1: the two labels are in the wrong order inside gb.
    let mut t = exact_trace();
    t.iter_mut().find(|e| e.name == "l2").unwrap().rect = rect(10.0, 5.0, 50.0, 20.0);
    assert_eq!(
        compare(&reference(), &t, &[], ""),
        vec![Mismatch::WrongOrder {
            container: "gb".to_string(),
            expected: vec!["l1".to_string(), "l2".to_string()],
            got: vec!["l2".to_string(), "l1".to_string()],
        }]
    );
}

#[test]
fn extra_needs_allowlist_and_known_deviation() {
    let allow = vec![Allow {
        name: "x_feed2".to_string(),
        what: "extra".to_string(),
        reason: "Rust-only third feed slot".to_string(),
        deviation: "D-001".to_string(),
    }];
    let dev = "## D-001 Three feed slots\n";

    // Extra after l2, no allowlist: reported.
    let mut t = exact_trace();
    t.push(entry(
        &["gb"],
        "x_feed2",
        Kind::Text,
        "Feed 2",
        rect(10.0, 80.0, 100.0, 20.0),
    ));
    assert_eq!(
        compare(&reference(), &t, &[], ""),
        vec![Mismatch::Extra {
            name: "x_feed2".to_string(),
            container: "gb".to_string(),
        }]
    );

    // Allowlisted with a known deviation: suppressed.
    assert_eq!(compare(&reference(), &t, &allow, dev), vec![]);

    // Allowlisted but the deviation is not in the log: unknown.
    assert_eq!(
        compare(&reference(), &t, &allow, ""),
        vec![Mismatch::UnknownDeviation {
            name: "x_feed2".to_string(),
            deviation: "D-001".to_string(),
        }]
    );

    // Extra placed before the original controls: order mismatch (allowlist only
    // covers the extra, not the position).
    let mut t = exact_trace();
    t.push(entry(
        &["gb"],
        "x_feed2",
        Kind::Text,
        "Feed 2",
        rect(10.0, 5.0, 100.0, 20.0),
    ));
    assert_eq!(
        compare(&reference(), &t, &allow, dev),
        vec![Mismatch::WrongOrder {
            container: "gb".to_string(),
            expected: vec!["l1".to_string(), "l2".to_string()],
            got: vec!["x_feed2".to_string(), "l1".to_string(), "l2".to_string()],
        }]
    );
}

#[test]
fn duplicate_extra_emitted_once() {
    // The same Rust-only control recorded twice (e.g. once per merged frame)
    // must be reported as a single `Extra`, not one per duplicate entry.
    let mut t = exact_trace();
    t.push(entry(
        &["gb"],
        "x_dup",
        Kind::Text,
        "X",
        rect(10.0, 80.0, 80.0, 20.0),
    ));
    t.push(entry(
        &["gb"],
        "x_dup",
        Kind::Text,
        "X",
        rect(10.0, 80.0, 80.0, 20.0),
    ));
    assert_eq!(
        compare(&reference(), &t, &[], ""),
        vec![Mismatch::Extra {
            name: "x_dup".to_string(),
            container: "gb".to_string(),
        }]
    );
}

#[test]
fn known_deviations_only_accept_d_heading() {
    // Only `## D-NNN` headings are deviations; an ordinary `## Notes` heading
    // must not be accepted as a deviation id.
    let mut t = exact_trace();
    t.push(entry(
        &["gb"],
        "x",
        Kind::Text,
        "x",
        rect(10.0, 80.0, 80.0, 20.0),
    ));
    let dev = "## Notes\n## D-001 real\n";

    let allow_d = vec![Allow {
        name: "x".to_string(),
        what: "extra".to_string(),
        reason: "r".to_string(),
        deviation: "D-001".to_string(),
    }];
    assert_eq!(compare(&reference(), &t, &allow_d, dev), vec![]);

    let allow_notes = vec![Allow {
        name: "x".to_string(),
        what: "extra".to_string(),
        reason: "r".to_string(),
        deviation: "Notes".to_string(),
    }];
    assert_eq!(
        compare(&reference(), &t, &allow_notes, dev),
        vec![Mismatch::UnknownDeviation {
            name: "x".to_string(),
            deviation: "Notes".to_string(),
        }]
    );
}

#[test]
fn split_and_dock_checks() {
    // Split ratio 0.5 instead of the reference 0.6.
    let mut t = exact_trace();
    t.iter_mut().find(|e| e.name == "sc.Panel1").unwrap().rect = rect(0.0, 130.0, 500.0, 600.0);
    t.iter_mut().find(|e| e.name == "sc.Panel2").unwrap().rect = rect(504.0, 130.0, 496.0, 600.0);
    assert_eq!(
        compare(&reference(), &t, &[], ""),
        vec![Mismatch::WrongSplit {
            name: "sc".to_string(),
            expected: 0.6,
            got: 0.5,
        }]
    );

    // Top-docked label 4 pt below the top edge.
    let mut t = exact_trace();
    t.iter_mut().find(|e| e.name == "ld").unwrap().rect = rect(0.0, 4.0, 100.0, 20.0);
    assert_eq!(
        compare(&reference(), &t, &[], ""),
        vec![Mismatch::WrongDockSide {
            name: "ld".to_string(),
            dock: "Top".to_string(),
        }]
    );
}

#[test]
fn invisible_controls_are_ignored() {
    let mut r = reference();
    let mut hidden = control("l3", "Label", "gb", 2, Some("Hidden"), [10, 50], [50, 20]);
    hidden.visible = false;
    r.controls.push(hidden);

    assert_eq!(compare(&r, &exact_trace(), &[], ""), vec![]);
}

#[test]
fn mnemonic_and_newlines_normalised() {
    let mut w = Window::new("Test");
    w.controls = vec![
        control("s", "Button", "$this", 0, Some("&Save"), [0, 0], [80, 24]),
        control("m", "Label", "$this", 1, Some("a\r\nb"), [0, 30], [80, 40]),
        control(
            "amp",
            "Label",
            "$this",
            2,
            Some("Save && Exit"),
            [0, 60],
            [80, 20],
        ),
        control(
            "pad",
            "Label",
            "$this",
            3,
            Some("   padded   "),
            [0, 80],
            [80, 20],
        ),
    ];
    let t = vec![
        entry(&[], "s", Kind::Text, "Save", rect(0.0, 0.0, 80.0, 24.0)),
        entry(&[], "m", Kind::Text, "a\nb", rect(0.0, 30.0, 80.0, 40.0)),
        entry(
            &[],
            "amp",
            Kind::Text,
            "Save & Exit",
            rect(0.0, 60.0, 80.0, 20.0),
        ),
        entry(
            &[],
            "pad",
            Kind::Text,
            "padded",
            rect(0.0, 80.0, 80.0, 20.0),
        ),
    ];
    assert_eq!(compare(&w, &t, &[], ""), vec![]);
}

#[test]
fn split_orientation_defaults_to_vertical_and_zero_extent_fails() {
    // A SplitContainer with `orientation: None` (WinForms default `Vertical`)
    // must be checked along its width, not silently skipped.
    let mut r = Window::new("Split");
    r.controls = vec![{
        let mut c = control(
            "sc",
            "SplitContainer",
            "$this",
            0,
            None,
            [0, 0],
            [1000, 600],
        );
        c.splitter_distance = Some(600);
        c // orientation stays None
    }];

    // Panel1 half the width: ratio 0.5 instead of 0.6 → WrongSplit.
    let t = vec![
        entry(
            &[],
            "sc",
            Kind::Container,
            "",
            rect(0.0, 0.0, 1000.0, 600.0),
        ),
        entry(
            &["sc"],
            "sc.Panel1",
            Kind::Container,
            "",
            rect(0.0, 0.0, 500.0, 600.0),
        ),
        entry(
            &["sc"],
            "sc.Panel2",
            Kind::Container,
            "",
            rect(504.0, 0.0, 496.0, 600.0),
        ),
    ];
    assert_eq!(
        compare(&r, &t, &[], ""),
        vec![Mismatch::WrongSplit {
            name: "sc".to_string(),
            expected: 0.6,
            got: 0.5,
        }]
    );

    // A zero-width container has no ratio: report WrongSplit rather than let a
    // NaN/Inf ratio silently pass.
    let t = vec![
        entry(&[], "sc", Kind::Container, "", rect(0.0, 0.0, 0.0, 600.0)),
        entry(
            &["sc"],
            "sc.Panel1",
            Kind::Container,
            "",
            rect(0.0, 0.0, 0.0, 600.0),
        ),
        entry(
            &["sc"],
            "sc.Panel2",
            Kind::Container,
            "",
            rect(0.0, 0.0, 0.0, 600.0),
        ),
    ];
    let got = compare(&r, &t, &[], "");
    assert_eq!(
        got,
        vec![Mismatch::WrongSplit {
            name: "sc".to_string(),
            expected: 0.6,
            got: 0.0,
        }]
    );
}

#[test]
fn nan_split_extent_reports_wrong_split_with_zero_got() {
    // A NaN container extent must not silently pass the split check: it is
    // reported as WrongSplit with `got = 0.0` (never NaN).
    let mut r = Window::new("NaN");
    r.controls = vec![{
        let mut c = control(
            "sc",
            "SplitContainer",
            "$this",
            0,
            None,
            [0, 0],
            [1000, 600],
        );
        c.splitter_distance = Some(600);
        c
    }];

    let t = vec![
        entry(
            &[],
            "sc",
            Kind::Container,
            "",
            rect(f32::NAN, 0.0, 0.0, 600.0),
        ),
        entry(
            &["sc"],
            "sc.Panel1",
            Kind::Container,
            "",
            rect(f32::NAN, 0.0, 0.0, 600.0),
        ),
        entry(
            &["sc"],
            "sc.Panel2",
            Kind::Container,
            "",
            rect(f32::NAN, 0.0, 0.0, 600.0),
        ),
    ];
    assert_eq!(
        compare(&r, &t, &[], ""),
        vec![Mismatch::WrongSplit {
            name: "sc".to_string(),
            expected: 0.6,
            got: 0.0,
        }]
    );
}

#[test]
fn non_finite_panel_or_extent_reports_wrong_split_with_zero_got() {
    // A NaN/Inf Panel1 extent, or an infinite container extent, must yield
    // WrongSplit with `got = 0.0`, never a NaN or Inf ratio.
    let mut r = Window::new("NonFinite");
    r.controls = vec![{
        let mut c = control(
            "sc",
            "SplitContainer",
            "$this",
            0,
            None,
            [0, 0],
            [1000, 600],
        );
        c.splitter_distance = Some(600);
        c
    }];
    let cases = [
        (1000.0, f32::NAN),
        (1000.0, f32::INFINITY),
        (f32::INFINITY, 600.0),
    ];
    for (sc_w, p1_w) in cases {
        let t = vec![
            entry(&[], "sc", Kind::Container, "", rect(0.0, 0.0, sc_w, 600.0)),
            entry(
                &["sc"],
                "sc.Panel1",
                Kind::Container,
                "",
                rect(0.0, 0.0, p1_w, 600.0),
            ),
            entry(
                &["sc"],
                "sc.Panel2",
                Kind::Container,
                "",
                rect(604.0, 0.0, 396.0, 600.0),
            ),
        ];
        assert_eq!(
            compare(&r, &t, &[], ""),
            vec![Mismatch::WrongSplit {
                name: "sc".to_string(),
                expected: 0.6,
                got: 0.0,
            }],
            "sc width {sc_w}, Panel1 width {p1_w}"
        );
    }
}

#[test]
fn committed_windows_skip_allowlist_files() {
    // `*.allow.json` allowlists live next to the references; they are not
    // windows and must not be loaded as one.
    assert!(committed_windows().iter().all(|n| !n.ends_with(".allow")));
    assert!(!is_window_reference(std::path::Path::new(
        "docs/gui-reference/MapDlg.allow.json"
    )));
    assert!(is_window_reference(std::path::Path::new(
        "docs/gui-reference/MapDlg.json"
    )));
}

#[test]
fn tab_pages_ordered_by_index_with_header_and_body() {
    // TabPages share location [4,22] and are declared in a different order than
    // their index; both the tab-header `Text` entry and the page-body
    // `Container` entry are present, and a control docked inside a page is
    // checked against the page body.
    let mut w = Window::new("Tabs");
    w.client_size = Some([300, 200]);
    w.controls = vec![
        control("tc", "TabControl", "$this", 0, None, [0, 0], [300, 200]),
        // Declared out of index order: tp_b (index 1) first, tp_a (index 0) next.
        control("tp_b", "TabPage", "tc", 1, Some("B"), [4, 22], [292, 174]),
        control("tp_a", "TabPage", "tc", 0, Some("A"), [4, 22], [292, 174]),
        docked(
            control("btn", "Button", "tp_a", 0, Some("Go"), [0, 151], [80, 23]),
            "Bottom",
        ),
    ];

    let t = vec![
        entry(&[], "tc", Kind::Container, "", rect(0.0, 0.0, 300.0, 200.0)),
        entry(&["tc"], "tp_a", Kind::Text, "A", rect(0.0, 0.0, 80.0, 24.0)),
        entry(
            &["tc"],
            "tp_b",
            Kind::Text,
            "B",
            rect(80.0, 0.0, 80.0, 24.0),
        ),
        entry(
            &["tc"],
            "tp_a",
            Kind::Container,
            "",
            rect(0.0, 24.0, 300.0, 176.0),
        ),
        entry(
            &["tc"],
            "tp_b",
            Kind::Container,
            "",
            rect(0.0, 24.0, 300.0, 176.0),
        ),
        entry(
            &["tc", "tp_a"],
            "btn",
            Kind::Text,
            "Go",
            rect(0.0, 177.0, 300.0, 23.0),
        ),
    ];
    assert_eq!(compare(&w, &t, &[], ""), vec![]);
}

#[test]
fn status_labels_ordered_by_index_without_location() {
    // ToolStripStatusLabels have no location; declared out of index order, the
    // comparer must order them by index.
    let mut w = Window::new("Status");
    w.controls = vec![
        control("ss", "StatusStrip", "$this", 0, None, [0, 0], [400, 24]),
        control(
            "tsl_2",
            "ToolStripStatusLabel",
            "ss",
            2,
            Some("Third"),
            [0, 0],
            [80, 20],
        ),
        control(
            "tsl_0",
            "ToolStripStatusLabel",
            "ss",
            0,
            Some("First"),
            [0, 0],
            [80, 20],
        ),
        control(
            "tsl_1",
            "ToolStripStatusLabel",
            "ss",
            1,
            Some("Second"),
            [0, 0],
            [80, 20],
        ),
    ];

    let t = vec![
        entry(&[], "ss", Kind::Container, "", rect(0.0, 0.0, 400.0, 24.0)),
        entry(
            &["ss"],
            "tsl_0",
            Kind::Text,
            "First",
            rect(0.0, 0.0, 80.0, 20.0),
        ),
        entry(
            &["ss"],
            "tsl_1",
            Kind::Text,
            "Second",
            rect(80.0, 0.0, 80.0, 20.0),
        ),
        entry(
            &["ss"],
            "tsl_2",
            Kind::Text,
            "Third",
            rect(160.0, 0.0, 80.0, 20.0),
        ),
    ];
    assert_eq!(compare(&w, &t, &[], ""), vec![]);
}

#[test]
fn stacked_bottom_docked_controls() {
    // Two controls docked Bottom in the same parent stack in reverse index
    // order (b2 at the very bottom, b1 above it); a faithful trace passes and a
    // wrongly placed one fails.
    let mut w = Window::new("Dock");
    w.client_size = Some([200, 200]);
    w.controls = vec![
        control("p", "Panel", "$this", 0, None, [0, 0], [200, 200]),
        docked(
            control("b1", "Panel", "p", 0, None, [0, 160], [200, 20]),
            "Bottom",
        ),
        docked(
            control("b2", "Panel", "p", 1, None, [0, 180], [200, 20]),
            "Bottom",
        ),
    ];

    // Correct stacking: b2 (index 1) at the bottom, b1 (index 0) above it.
    let t = vec![
        entry(&[], "p", Kind::Container, "", rect(0.0, 0.0, 200.0, 200.0)),
        entry(
            &["p"],
            "b2",
            Kind::Container,
            "",
            rect(0.0, 180.0, 200.0, 20.0),
        ),
        entry(
            &["p"],
            "b1",
            Kind::Container,
            "",
            rect(0.0, 160.0, 200.0, 20.0),
        ),
    ];
    assert_eq!(compare(&w, &t, &[], ""), vec![]);

    // b1 placed 60 pt away from where the stack expects it.
    let t = vec![
        entry(&[], "p", Kind::Container, "", rect(0.0, 0.0, 200.0, 200.0)),
        entry(
            &["p"],
            "b2",
            Kind::Container,
            "",
            rect(0.0, 180.0, 200.0, 20.0),
        ),
        entry(
            &["p"],
            "b1",
            Kind::Container,
            "",
            rect(0.0, 100.0, 200.0, 20.0),
        ),
    ];
    assert_eq!(
        compare(&w, &t, &[], ""),
        vec![Mismatch::WrongDockSide {
            name: "b1".to_string(),
            dock: "Bottom".to_string(),
        }]
    );
}

#[test]
fn extras_in_empty_and_rust_only_containers() {
    // An extra inside a reference container with no reference children, and one
    // inside a Rust-only container, are both reported unless allowlisted.
    let mut w = Window::new("Extras");
    w.client_size = Some([300, 200]);
    w.controls = vec![
        control("tc", "TabControl", "$this", 0, None, [0, 0], [300, 200]),
        // tp has no children: an empty reference container.
        control("tp", "TabPage", "tc", 0, Some("Page"), [4, 22], [292, 174]),
    ];

    let t = vec![
        entry(&[], "tc", Kind::Container, "", rect(0.0, 0.0, 300.0, 200.0)),
        entry(
            &["tc"],
            "tp",
            Kind::Text,
            "Page",
            rect(0.0, 0.0, 80.0, 24.0),
        ),
        // Extra inside the empty reference container.
        entry(
            &["tc", "tp"],
            "x_in_tab",
            Kind::Text,
            "x",
            rect(0.0, 24.0, 80.0, 20.0),
        ),
        // Rust-only menu strip (not in the reference) and an item inside it.
        entry(
            &[],
            "menu",
            Kind::Container,
            "",
            rect(0.0, 0.0, 300.0, 20.0),
        ),
        entry(
            &["menu"],
            "x_menu_item",
            Kind::Text,
            "Download",
            rect(0.0, 0.0, 80.0, 20.0),
        ),
    ];

    let mut got = compare(&w, &t, &[], "");
    // The comparer reports extras per reference container (sorted) first, then
    // Rust-only containers, so sort before asserting.
    got.sort_by(|a, b| format!("{a:?}").cmp(&format!("{b:?}")));
    assert_eq!(
        got,
        vec![
            Mismatch::Extra {
                name: "menu".to_string(),
                container: "$this".to_string(),
            },
            Mismatch::Extra {
                name: "x_in_tab".to_string(),
                container: "tp".to_string(),
            },
            Mismatch::Extra {
                name: "x_menu_item".to_string(),
                container: "menu".to_string(),
            },
        ]
    );

    // Allowlisted: the empty-container and Rust-only extras are suppressed.
    let allow = vec![
        Allow {
            name: "x_in_tab".to_string(),
            what: "extra".to_string(),
            reason: "test".to_string(),
            deviation: "D-001".to_string(),
        },
        Allow {
            name: "menu".to_string(),
            what: "extra".to_string(),
            reason: "test".to_string(),
            deviation: "D-002".to_string(),
        },
        Allow {
            name: "x_menu_item".to_string(),
            what: "extra".to_string(),
            reason: "test".to_string(),
            deviation: "D-002".to_string(),
        },
    ];
    let dev = "## D-001 a\n## D-002 b\n";
    assert_eq!(compare(&w, &t, &allow, dev), vec![]);
}

#[test]
fn moved_allowlisted_control_still_checks_text() {
    // A control moved to another container (and allowlisted as `moved`) must
    // still have its text verified.
    let mut t = exact_trace();
    let l1 = t.iter_mut().find(|e| e.name == "l1").unwrap();
    l1.path = vec![]; // moved out of `gb`
    l1.text = "a".to_string(); // and the wrong text

    let allow = vec![Allow {
        name: "l1".to_string(),
        what: "moved".to_string(),
        reason: "moved for testing".to_string(),
        deviation: "D-001".to_string(),
    }];
    let dev = "## D-001 moved\n";
    assert_eq!(
        compare(&reference(), &t, &allow, dev),
        vec![Mismatch::WrongText {
            name: "l1".to_string(),
            expected: "A".to_string(),
            got: "a".to_string(),
        }]
    );
}

/// Whether `p` is a window reference (`<Window>.json`), not an allowlist
/// (`<Window>.allow.json`).
fn is_window_reference(p: &std::path::Path) -> bool {
    p.extension().and_then(|s| s.to_str()) == Some("json")
        && !p
            .file_name()
            .and_then(|s| s.to_str())
            .is_some_and(|n| n.ends_with(".allow.json"))
}

/// The names of every committed window reference under `docs/gui-reference/`.
fn committed_windows() -> Vec<String> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/gui-reference");
    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("gui-reference dir not readable: {e}"))
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| is_window_reference(p))
        .filter_map(|p| p.file_stem().and_then(|s| s.to_str()).map(str::to_string))
        .collect();
    names.sort();
    names
}

#[test]
fn smoke_committed_references_render_without_mismatch() {
    // A trace built from each committed reference (containers as Container
    // entries, checked controls as Text entries, split panels from
    // geometry::split, docked children from geometry::dock_layout) must be
    // accepted as a faithful rendering of that window.
    let windows = committed_windows();
    assert!(!windows.is_empty(), "no window references found");
    for window in &windows {
        let reference = gui_ref::load(window);
        let trace = trace_from_reference(&reference);
        let mismatches = compare(&reference, &trace, &[], "");
        assert!(
            mismatches.is_empty(),
            "{window} reference rendered {} mismatch(es): {mismatches:#?}",
            mismatches.len()
        );
    }
}

#[test]
fn assert_window_passes_on_faithful_trace() {
    // `assert_window` loads the reference, allowlist and deviations log and
    // must accept a faithful trace without panicking.
    let reference = gui_ref::load("MapDlg");
    let trace = trace_from_reference(&reference);
    assert_window("MapDlg", &trace);
}

#[test]
#[should_panic(expected = "wrong text on")]
fn assert_window_panics_on_mismatch() {
    // A drawn trace with a wrong label text must panic and name the mismatch.
    let reference = gui_ref::load("MapDlg");
    let mut trace = trace_from_reference(&reference);
    let label = trace
        .iter_mut()
        .find(|e| e.kind == Kind::Text)
        .expect("MapDlg has text controls");
    label.text.push('!');
    assert_window("MapDlg", &trace);
}

#[test]
fn statusstrip_default_bottom_dock_shrinks_parent() {
    // WinForms docks a StatusStrip Bottom by default, so the Designer omits
    // `Dock` and the reference records `"dock": null`. A Bottom-docked panel
    // stacked above the strip must not false-fail, and a panel that overlaps the
    // strip must be reported as `WrongDockSide`.
    let mut w = Window::new("StatusDock");
    w.client_size = Some([400, 200]);
    w.controls = vec![
        // The strip sits at the very bottom (highest index, as in
        // CrossingHistoryDlg / DatabaseEditDlg / HorizonDlg).
        control("ss", "StatusStrip", "$this", 2, None, [0, 178], [400, 22]),
        docked(
            control("panel", "Panel", "$this", 1, None, [0, 158], [400, 20]),
            "Bottom",
        ),
    ];

    // Correct stacking: strip at the bottom, panel above it.
    let t = vec![
        entry(
            &[],
            "ss",
            Kind::Container,
            "",
            rect(0.0, 178.0, 400.0, 22.0),
        ),
        entry(
            &[],
            "panel",
            Kind::Container,
            "",
            rect(0.0, 158.0, 400.0, 20.0),
        ),
    ];
    assert_eq!(compare(&w, &t, &[], ""), vec![]);

    // The panel overlaps the strip: after the strip has been stacked the panel
    // no longer touches the Bottom side of the remaining rect.
    let t = vec![
        entry(
            &[],
            "ss",
            Kind::Container,
            "",
            rect(0.0, 178.0, 400.0, 22.0),
        ),
        entry(
            &[],
            "panel",
            Kind::Container,
            "",
            rect(0.0, 168.0, 400.0, 30.0),
        ),
    ];
    assert_eq!(
        compare(&w, &t, &[], ""),
        vec![Mismatch::WrongDockSide {
            name: "panel".to_string(),
            dock: "Bottom".to_string(),
        }]
    );
}

#[test]
fn top_level_dock_measured_from_recorded_window_rect() {
    // A window drawn below a 24 pt menu bar (offset from (0,0)) records its
    // client rect as `"$this"`. A top-docked control must be measured against
    // that recorded rect, not the reference's assumed (0,0)+client_size.
    let mut w = Window::new("Offset");
    w.client_size = Some([300, 200]);
    w.controls = vec![docked(
        control("ld", "Label", "$this", 0, Some("D"), [0, 0], [300, 20]),
        "Top",
    )];

    let t = vec![
        entry(
            &[],
            "$this",
            Kind::Container,
            "",
            rect(0.0, 24.0, 300.0, 200.0),
        ),
        entry(&[], "ld", Kind::Text, "D", rect(0.0, 24.0, 300.0, 20.0)),
    ];
    assert_eq!(compare(&w, &t, &[], ""), vec![]);

    // A label 4 pt below the recorded window top still fails the dock check.
    let t = vec![
        entry(
            &[],
            "$this",
            Kind::Container,
            "",
            rect(0.0, 24.0, 300.0, 200.0),
        ),
        entry(&[], "ld", Kind::Text, "D", rect(0.0, 28.0, 300.0, 20.0)),
    ];
    assert_eq!(
        compare(&w, &t, &[], ""),
        vec![Mismatch::WrongDockSide {
            name: "ld".to_string(),
            dock: "Top".to_string(),
        }]
    );
}

#[test]
fn independent_hand_built_trace_checks() {
    // An independent sanity check that does NOT use `trace_from_reference`: a
    // hand-built trace whose rects are computed by hand must pass, and each of
    // four deliberate mutations (wrong split ratio, swapped tab order, swapped
    // status labels, swapped stacked docks) must yield its expected mismatch.
    let mut w = Window::new("Hand");
    w.client_size = Some([400, 300]);
    w.controls = vec![
        {
            // Vertical SplitContainer (orientation None → Vertical), dock Fill.
            let mut c = control("sc", "SplitContainer", "$this", 0, None, [0, 0], [400, 238]);
            c.splitter_distance = Some(120);
            c.dock = Some("Fill".to_string());
            c
        },
        control("tc", "TabControl", "sc.Panel2", 0, None, [0, 0], [276, 238]),
        control(
            "tp_a",
            "TabPage",
            "tc",
            0,
            Some("Alpha"),
            [4, 22],
            [268, 212],
        ),
        control(
            "tp_b",
            "TabPage",
            "tc",
            1,
            Some("Beta"),
            [4, 22],
            [268, 212],
        ),
        // Two stacked Bottom docks (b1 above b2) plus the StatusStrip at the
        // very bottom (highest index → docks first).
        docked(
            control("b1", "Panel", "$this", 1, None, [0, 238], [400, 20]),
            "Bottom",
        ),
        docked(
            control("b2", "Panel", "$this", 2, None, [0, 258], [400, 20]),
            "Bottom",
        ),
        control("ss", "StatusStrip", "$this", 3, None, [0, 278], [400, 22]),
        flow_item("tsl_0", "ToolStripStatusLabel", "ss", 0, "One", 40),
        flow_item("tsl_1", "ToolStripStatusLabel", "ss", 1, "Two", 40),
        flow_item("tsl_2", "ToolStripStatusLabel", "ss", 2, "Three", 40),
    ];

    // Hand-computed rects: sc fills 0..238; the two panels and the strip stack
    // up from the bottom (b1 238..258, b2 258..278, ss 278..300); sc splits
    // vertically at 120 (Panel1 0..120, Panel2 124..400); the tab headers sit
    // 80 pt apart above the shared page body; the status labels flow left to
    // right inside the strip.
    let correct = vec![
        entry(&[], "sc", Kind::Container, "", rect(0.0, 0.0, 400.0, 238.0)),
        entry(
            &["sc"],
            "sc.Panel1",
            Kind::Container,
            "",
            rect(0.0, 0.0, 120.0, 238.0),
        ),
        entry(
            &["sc"],
            "sc.Panel2",
            Kind::Container,
            "",
            rect(124.0, 0.0, 276.0, 238.0),
        ),
        entry(
            &["sc", "sc.Panel2"],
            "tc",
            Kind::Container,
            "",
            rect(124.0, 0.0, 276.0, 238.0),
        ),
        entry(
            &["sc", "sc.Panel2", "tc"],
            "tp_a",
            Kind::Text,
            "Alpha",
            rect(124.0, 0.0, 80.0, 24.0),
        ),
        entry(
            &["sc", "sc.Panel2", "tc"],
            "tp_b",
            Kind::Text,
            "Beta",
            rect(204.0, 0.0, 80.0, 24.0),
        ),
        entry(
            &["sc", "sc.Panel2", "tc"],
            "tp_a",
            Kind::Container,
            "",
            rect(124.0, 24.0, 276.0, 214.0),
        ),
        entry(
            &["sc", "sc.Panel2", "tc"],
            "tp_b",
            Kind::Container,
            "",
            rect(124.0, 24.0, 276.0, 214.0),
        ),
        entry(
            &[],
            "b1",
            Kind::Container,
            "",
            rect(0.0, 238.0, 400.0, 20.0),
        ),
        entry(
            &[],
            "b2",
            Kind::Container,
            "",
            rect(0.0, 258.0, 400.0, 20.0),
        ),
        entry(
            &[],
            "ss",
            Kind::Container,
            "",
            rect(0.0, 278.0, 400.0, 22.0),
        ),
        entry(
            &["ss"],
            "tsl_0",
            Kind::Text,
            "One",
            rect(0.0, 278.0, 40.0, 17.0),
        ),
        entry(
            &["ss"],
            "tsl_1",
            Kind::Text,
            "Two",
            rect(40.0, 278.0, 40.0, 17.0),
        ),
        entry(
            &["ss"],
            "tsl_2",
            Kind::Text,
            "Three",
            rect(80.0, 278.0, 40.0, 17.0),
        ),
    ];
    assert_eq!(compare(&w, &correct, &[], ""), vec![]);

    // Wrong split ratio: Panel1 200 wide instead of 120 → 0.5 vs 0.3.
    let mut t = correct.clone();
    t.iter_mut().find(|e| e.name == "sc.Panel1").unwrap().rect = rect(0.0, 0.0, 200.0, 238.0);
    t.iter_mut().find(|e| e.name == "sc.Panel2").unwrap().rect = rect(204.0, 0.0, 196.0, 238.0);
    assert_eq!(
        compare(&w, &t, &[], ""),
        vec![Mismatch::WrongSplit {
            name: "sc".to_string(),
            expected: 0.3,
            got: 0.5,
        }]
    );

    // Swapped tab order: the two headers exchange x positions.
    let mut t = correct.clone();
    t.iter_mut()
        .find(|e| e.name == "tp_a" && e.kind == Kind::Text)
        .unwrap()
        .rect = rect(204.0, 0.0, 80.0, 24.0);
    t.iter_mut()
        .find(|e| e.name == "tp_b" && e.kind == Kind::Text)
        .unwrap()
        .rect = rect(124.0, 0.0, 80.0, 24.0);
    assert_eq!(
        compare(&w, &t, &[], ""),
        vec![Mismatch::WrongOrder {
            container: "tc".to_string(),
            expected: vec!["tp_a".to_string(), "tp_b".to_string()],
            got: vec!["tp_b".to_string(), "tp_a".to_string()],
        }]
    );

    // Swapped status labels: the first two labels exchange x positions.
    let mut t = correct.clone();
    t.iter_mut().find(|e| e.name == "tsl_0").unwrap().rect = rect(40.0, 278.0, 40.0, 17.0);
    t.iter_mut().find(|e| e.name == "tsl_1").unwrap().rect = rect(0.0, 278.0, 40.0, 17.0);
    assert_eq!(
        compare(&w, &t, &[], ""),
        vec![Mismatch::WrongOrder {
            container: "ss".to_string(),
            expected: vec![
                "tsl_0".to_string(),
                "tsl_1".to_string(),
                "tsl_2".to_string()
            ],
            got: vec![
                "tsl_1".to_string(),
                "tsl_0".to_string(),
                "tsl_2".to_string()
            ],
        }]
    );

    // Swapped stacked docks: the two Bottom panels exchange y positions, so
    // neither touches the Bottom side of the (shrunk) remaining rect.
    let mut t = correct.clone();
    t.iter_mut().find(|e| e.name == "b1").unwrap().rect = rect(0.0, 258.0, 400.0, 20.0);
    t.iter_mut().find(|e| e.name == "b2").unwrap().rect = rect(0.0, 238.0, 400.0, 20.0);
    assert_eq!(
        compare(&w, &t, &[], ""),
        vec![
            Mismatch::WrongDockSide {
                name: "b2".to_string(),
                dock: "Bottom".to_string(),
            },
            Mismatch::WrongDockSide {
                name: "b1".to_string(),
                dock: "Bottom".to_string(),
            },
        ]
    );
}

#[test]
#[should_panic(expected = "MapDlg reference has no control `gb_NonExistent`")]
fn assert_subtree_rejects_unknown_root() {
    assert_subtree("MapDlg", "gb_NonExistent", None, &[]);
}

#[test]
fn assert_subtree_ignores_entries_outside_root() {
    // A mismatch outside the `sc_Map` subtree (the `ss_Main` status label) must
    // not fail `assert_subtree("sc_Map")`, while the full compare still sees it.
    let reference = gui_ref::load("MapDlg");
    let mut trace = trace_from_reference(&reference);
    trace
        .iter_mut()
        .find(|e| e.name == "tsl_Status")
        .expect("MapDlg has tsl_Status")
        .text = "corrupted".to_string();

    // The corruption is real: the full comparison reports it.
    let mismatches = compare(&reference, &trace, &[], "");
    assert!(
        mismatches.iter().any(|m| matches!(
            m,
            Mismatch::WrongText { name, .. } if name == "tsl_Status"
        )),
        "tsl_Status corruption must be visible to the full compare: {mismatches:?}"
    );

    // But it is outside sc_Map, so the subtree comparison ignores it.
    assert_subtree("MapDlg", "sc_Map", None, &trace);
}

#[test]
#[should_panic(expected = "missing `tp_Map`")]
fn assert_subtree_detects_missing_descendant() {
    // Removing a checked descendant of `sc_Map` (the `tp_Map` tab) must fail the
    // subtree comparison.
    let reference = gui_ref::load("MapDlg");
    let trace: Vec<Entry> = trace_from_reference(&reference)
        .into_iter()
        .filter(|e| e.name != "tp_Map")
        .collect();
    assert_subtree("MapDlg", "sc_Map", None, &trace);
}

#[test]
fn assert_subtree_respects_depth() {
    // `gb_Spectrum_NearestInfo` is a GroupBox at depth 3 under `sc_Map`. A wrong
    // text on it must be ignored at depth 2 (which stops at the tab pages) but
    // reported at depth 3.
    let reference = gui_ref::load("MapDlg");
    let mut trace = trace_from_reference(&reference);
    trace
        .iter_mut()
        .find(|e| e.name == "gb_Spectrum_NearestInfo")
        .expect("MapDlg has gb_Spectrum_NearestInfo")
        .text = "corrupted".to_string();

    assert_subtree("MapDlg", "sc_Map", Some(2), &trace);

    let panic = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        assert_subtree("MapDlg", "sc_Map", Some(3), &trace);
    }));
    let msg = panic
        .expect_err("depth 3 must reach the corrupted GroupBox")
        .downcast_ref::<String>()
        .cloned()
        .unwrap_or_else(|| "non-string panic".to_string());
    assert!(msg.contains("gb_Spectrum_NearestInfo"), "panic: {msg}");
}

#[test]
#[should_panic(expected = "wrong split on `sc_Main`")]
fn assert_subtree_checks_split_ratio_at_depth_zero() {
    let reference = gui_ref::load("MapDlg");
    let mut trace = trace_from_reference(&reference);
    let panel = trace
        .iter_mut()
        .find(|e| e.name == "sc_Main.Panel1")
        .expect("MapDlg has sc_Main.Panel1");
    panel.rect.max.x = panel.rect.min.x + 10.0;

    assert_subtree("MapDlg", "sc_Main", Some(0), &trace);
}

#[test]
#[should_panic(expected = "missing `sc_Main.Panel1`")]
fn assert_subtree_requires_split_panel_at_depth_zero() {
    let reference = gui_ref::load("MapDlg");
    let trace: Vec<_> = trace_from_reference(&reference)
        .into_iter()
        .filter(|e| e.name != "sc_Main.Panel1")
        .collect();

    assert_subtree("MapDlg", "sc_Main", Some(0), &trace);
}

#[test]
fn assert_subtree_accepts_standalone_trace() {
    let reference = gui_ref::load("MapDlg");
    let trace: Vec<_> = trace_from_reference(&reference)
        .into_iter()
        .filter_map(|mut e| {
            if e.name == "sc_Map" {
                e.path.clear();
            } else {
                let root = e.path.iter().position(|name| name == "sc_Map")?;
                e.path.drain(..root);
            }
            Some(e)
        })
        .collect();

    assert_subtree("MapDlg", "sc_Map", Some(2), &trace);
}

// ---- Task 2 (phase 5): fidelity adapters ----

/// The panic text of `f`, which must panic.
fn panic_text(f: impl FnOnce() + std::panic::UnwindSafe) -> String {
    let err = std::panic::catch_unwind(f).expect_err("expected a panic");
    err.downcast_ref::<String>()
        .cloned()
        .or_else(|| err.downcast_ref::<&str>().map(|s| s.to_string()))
        .unwrap_or_default()
}

/// A `PlaneFeedSettingsDlg` trace with the window at (10, 20): `gb_Properties` and `gb_Info` at
/// the root, `pg_Main` docked Fill in `gb_Properties`, `lbl_Info` in `gb_Info`.
fn feed_settings_trace(root_path: &[&str]) -> Vec<Entry> {
    let window = rect(10.0, 20.0, 784.0, 441.0);
    let props = rect(22.0, 29.0, 413.0, 420.0);
    let info = rect(441.0, 29.0, 341.0, 350.0);
    vec![
        entry(&[], "$this", Kind::Container, "", window),
        entry(
            root_path,
            "gb_Properties",
            Kind::Container,
            "Settings",
            props,
        ),
        entry(
            &["gb_Properties"],
            "pg_Main",
            Kind::Container,
            "",
            rect(25.0, 45.0, 407.0, 401.0),
        ),
        entry(root_path, "gb_Info", Kind::Container, "Info", info),
        entry(
            &["gb_Info"],
            "lbl_Info",
            Kind::Text,
            "PlaneFeed Info",
            rect(444.0, 45.0, 335.0, 331.0),
        ),
    ]
}

#[test]
fn designer_rects_accept_root_child_and_docked() {
    let trace = feed_settings_trace(&[]);
    assert_designer_rects(
        "PlaneFeedSettingsDlg",
        &trace,
        &["gb_Properties", "pg_Main", "gb_Info", "lbl_Info"],
    );
}

#[test]
#[should_panic(expected = "gb_Properties")]
fn designer_rects_reject_wrong_root_path() {
    let trace = feed_settings_trace(&["$this"]);
    assert_designer_rects("PlaneFeedSettingsDlg", &trace, &["gb_Properties"]);
}

/// A `WatchlistDlg` status strip at (0, 440) with `tsl_Watchlist_Main` at its left end.
fn watchlist_status_trace() -> Vec<Entry> {
    vec![
        entry(
            &[],
            "$this",
            Kind::Container,
            "",
            rect(0.0, 0.0, 484.0, 457.0),
        ),
        entry(
            &[],
            "ss_Watchlist_Main",
            Kind::Container,
            "",
            rect(0.0, 435.0, 484.0, 22.0),
        ),
        entry(
            &["ss_Watchlist_Main"],
            "tsl_Watchlist_Main",
            Kind::Text,
            "Ready.",
            rect(2.0, 437.0, 51.0, 17.0),
        ),
    ]
}

#[test]
fn null_location_points_to_runtime_rect() {
    let trace = watchlist_status_trace();
    let text = panic_text(|| {
        assert_designer_rects("WatchlistDlg", &trace, &["tsl_Watchlist_Main"]);
    });
    assert!(
        text.contains("`tsl_Watchlist_Main` has no Designer rect; use assert_runtime_rect"),
        "{text}"
    );
    assert_runtime_rect(
        &trace,
        "tsl_Watchlist_Main",
        &["ss_Watchlist_Main"],
        rect(2.0, 437.0, 51.0, 17.0),
    );
    // within half a point
    assert_runtime_rect(
        &trace,
        "tsl_Watchlist_Main",
        &["ss_Watchlist_Main"],
        rect(2.4, 436.6, 51.0, 17.4),
    );
}

#[test]
fn runtime_rect_rejects_rect_path_and_count() {
    let trace = watchlist_status_trace();
    let expected = rect(2.0, 437.0, 51.0, 17.0);
    let path = ["ss_Watchlist_Main"];
    let moved = panic_text(|| {
        assert_runtime_rect(
            &trace,
            "tsl_Watchlist_Main",
            &path,
            rect(3.0, 437.0, 51.0, 17.0),
        );
    });
    assert!(moved.contains("tsl_Watchlist_Main"), "{moved}");
    let wrong_path = panic_text(|| {
        assert_runtime_rect(&trace, "tsl_Watchlist_Main", &[], expected);
    });
    assert!(wrong_path.contains("tsl_Watchlist_Main"), "{wrong_path}");
    let absent = panic_text(|| assert_runtime_rect(&trace, "tsl_Other", &path, expected));
    assert!(absent.contains("drawn 0 times"), "{absent}");
    let mut twice = trace.clone();
    twice.push(twice[2].clone());
    let doubled = panic_text(|| {
        assert_runtime_rect(&twice, "tsl_Watchlist_Main", &path, expected);
    });
    assert!(doubled.contains("drawn 2 times"), "{doubled}");
}

/// The faithful `HorizonDlg` trace without the entries named in `drop`.
fn horizon_without(drop: &[&str]) -> Vec<Entry> {
    let reference = gui_ref::load("HorizonDlg");
    trace_from_reference(&reference)
        .into_iter()
        .filter(|e| {
            !drop.contains(&e.name.as_str()) && !e.path.iter().any(|p| drop.contains(&p.as_str()))
        })
        .collect()
}

#[test]
fn window_in_state_expects_only_the_hidden_controls() {
    let hidden = ["gb_Elevation", "gb_Distance"];
    assert_window_in_state("HorizonDlg", &horizon_without(&hidden), &hidden);

    let also_parameter = horizon_without(&["gb_Elevation", "gb_Distance", "gb_Parameter"]);
    let text = panic_text(|| assert_window_in_state("HorizonDlg", &also_parameter, &hidden));
    assert!(text.contains("missing `gb_Parameter`"), "{text}");
    assert!(!text.contains("missing `gb_Elevation`"), "{text}");

    // a control named hidden must be absent
    let drawn = horizon_without(&["gb_Distance"]);
    let text = panic_text(|| assert_window_in_state("HorizonDlg", &drawn, &hidden));
    assert!(text.contains("gb_Elevation"), "{text}");
}

/// The faithful `HorizonDlg` trace of its parameter, options and button groups (the three
/// alternative plot groups overlap by design and are left out).
fn horizon_fit_trace() -> Vec<Entry> {
    horizon_without(&["gb_Map", "gb_Elevation", "gb_Distance"])
}

fn fit(name: &str, painted: Rect, rows: usize, elided: bool, hover: Option<&str>) -> Fit {
    Fit {
        name: name.into(),
        painted,
        rows,
        elided,
        hover: hover.map(str::to_owned),
        wraps: false,
    }
}

/// A fit of a label that wraps by design ([`Fit::wraps`]), `rows` rows, not elided.
fn wrapped_fit(name: &str, painted: Rect, rows: usize) -> Fit {
    Fit {
        wraps: true,
        ..fit(name, painted, rows, false, None)
    }
}

#[test]
fn fit_failures_allow_rows_only_by_wrap_intent_or_designer_height() {
    let mut trace = horizon_fit_trace();
    // the 13 pt Designer label `label1` (6,16 48x13), its allocation grown to two rows; it
    // ends above `label2` at y 42
    let label1 = trace.iter_mut().find(|e| e.name == "label1").unwrap();
    label1.rect = Rect::from_min_size(label1.rect.min, vec2(48.0, 24.0));
    let grown = label1.rect;
    let two_rows = Rect::from_min_size(grown.min, vec2(40.0, 22.0));
    // a Rust-only control, tall, alone in its container
    let rust_only = rect(500.0, 300.0, 100.0, 40.0);
    trace.push(entry(
        &["pnl_RustOnly"],
        "lbl_RustOnly",
        Kind::Text,
        "Rust-only",
        rust_only,
    ));
    let rust_rows = Rect::from_min_size(rust_only.min, vec2(80.0, 30.0));
    let rows_of = |fits: &[Fit]| -> Vec<String> {
        fit_failures("HorizonDlg", &trace, fits, &[])
            .into_iter()
            .filter(|f| f.contains("rows"))
            .collect()
    };

    // a wrapped Designer label under 26 pt passes with its wrap intent
    assert_eq!(
        rows_of(&[wrapped_fit("label1", two_rows, 2)]),
        Vec::<String>::new()
    );
    // the same two rows without it fail
    let failures = rows_of(&[fit("label1", two_rows, 2, false, None)]);
    assert!(
        failures.len() == 1 && failures[0].contains("label1"),
        "{failures:#?}"
    );
    // a tall Rust-only allocation is no permission to wrap
    let failures = rows_of(&[fit("lbl_RustOnly", rust_rows, 2, false, None)]);
    assert!(
        failures.len() == 1 && failures[0].contains("lbl_RustOnly"),
        "{failures:#?}"
    );
    assert_eq!(
        rows_of(&[wrapped_fit("lbl_RustOnly", rust_rows, 2)]),
        Vec::<String>::new()
    );
    // a Designer control at least two lines high keeps its allowance
    let group = rect_of(&trace, "gb_Parameter");
    let title = Rect::from_min_size(group.min, vec2(60.0, 28.0));
    assert_eq!(
        rows_of(&[fit("gb_Parameter", title, 2, false, None)]),
        Vec::<String>::new()
    );
}

#[test]
fn fit_failures_report_wrap_elide_and_overlap() {
    let mut trace = horizon_fit_trace();
    let label1 = rect_of(&trace, "label1");
    let label2 = rect_of(&trace, "label2");
    let label3 = rect_of(&trace, "label3");
    let fits = vec![
        // wrapped onto two rows in a 13 pt Designer label
        fit(
            "label1",
            Rect::from_min_size(label1.min, vec2(40.0, 12.0)),
            2,
            false,
            None,
        ),
        // elided without its full text on hover
        fit(
            "label2",
            Rect::from_min_size(label2.min, vec2(50.0, 12.0)),
            1,
            true,
            None,
        ),
        // elided with its full text on hover
        fit(
            "label3",
            Rect::from_min_size(label3.min, vec2(50.0, 12.0)),
            1,
            true,
            Some("Elevation:"),
        ),
    ];
    assert!(fit_failures("HorizonDlg", &trace, &fits, &[]).len() == 2);
    // Export grown right into Cancel
    let export = trace
        .iter_mut()
        .find(|e| e.name == "btn_Horizon_Export")
        .unwrap();
    export.rect = export.rect.translate(vec2(20.0, 0.0));
    let failures = fit_failures("HorizonDlg", &trace, &fits, &[]);
    assert_eq!(failures.len(), 3, "{failures:#?}");
    assert!(failures
        .iter()
        .any(|f| f.contains("label1") && f.contains("2 rows")));
    assert!(failures
        .iter()
        .any(|f| f.contains("label2") && f.contains("hover")));
    assert!(failures
        .iter()
        .any(|f| f.contains("btn_Horizon_Export") && f.contains("btn_Horizon_Cancel")));
    // an approved overlap is not reported
    let excepted = fit_failures(
        "HorizonDlg",
        &trace,
        &fits,
        &[("btn_Horizon_Cancel", "btn_Horizon_Export")],
    );
    assert_eq!(excepted.len(), 2, "{excepted:#?}");

    // an elided label with its full hover, inside its rect, gives none
    let clean = horizon_fit_trace();
    assert_eq!(
        fit_failures("HorizonDlg", &clean, &fits[2..], &[]),
        Vec::<String>::new()
    );
    // painted text past its rect fails
    let wide = [fit(
        "label3",
        Rect::from_min_size(label3.min, vec2(80.0, 12.0)),
        1,
        false,
        None,
    )];
    let failures = fit_failures("HorizonDlg", &clean, &wide, &[]);
    assert!(
        failures.len() == 1 && failures[0].contains("outside"),
        "{failures:#?}"
    );
}

#[test]
fn widgets_record_painted_text() {
    use airscout::ui::forms::widgets;
    let at = |x: f32, y: f32, w: f32, h: f32| rect(x, y, w, h);
    let mut h = dialog_harness(false, vec2(600.0, 400.0), 1.0, move |ctx, on: &mut bool| {
        test_area(ctx, |ui| {
            widgets::label(ui, "lbl_Short", "Short", at(10.0, 10.0, 200.0, 20.0));
            widgets::label_truncated(
                ui,
                "lbl_Long",
                "A label text that is far too long for its rect",
                at(10.0, 40.0, 60.0, 20.0),
            );
            widgets::button(ui, "btn_Ok", "OK", at(10.0, 70.0, 75.0, 23.0));
            widgets::checkbox(ui, "cb_On", "On", on, at(10.0, 100.0, 100.0, 20.0));
            widgets::radio(ui, "rb_One", "One", true, at(10.0, 130.0, 100.0, 20.0));
            widgets::group_box(
                ui,
                "gb_Group",
                "Group",
                at(300.0, 10.0, 200.0, 100.0),
                |_| {},
            );
        });
    });
    let (trace, fits) = settled(&mut h);
    let fit_of = |name: &str| {
        let found: Vec<&Fit> = fits.iter().filter(|f| f.name == name).collect();
        assert_eq!(found.len(), 1, "{name}: {fits:#?}");
        found[0].clone()
    };
    for name in ["lbl_Short", "btn_Ok", "cb_On", "rb_One", "gb_Group"] {
        let f = fit_of(name);
        assert_eq!(f.rows, 1, "{name}");
        assert!(!f.wraps, "{name} is a one-line widget");
        assert!(!f.elided && f.hover.is_none(), "{name}");
        assert!(inside(f.painted, rect_of(&trace, name)), "{name} {f:?}");
        assert!(
            f.painted.width() > 0.0 && f.painted.height() > 0.0,
            "{name}"
        );
    }
    // a label's galley starts at its rect; the trace rect stays the requested one
    assert_eq!(fit_of("lbl_Short").painted.min, pos2(10.0, 10.0));
    assert_eq!(rect_of(&trace, "lbl_Short"), at(10.0, 10.0, 200.0, 20.0));
    let long = fit_of("lbl_Long");
    assert!(long.elided && long.rows == 1, "{long:?}");
    assert_eq!(
        long.hover.as_deref(),
        Some("A label text that is far too long for its rect")
    );
    assert!(long.painted.max.x <= 70.5, "{long:?}");
    // nothing is recorded while the trace is off
    let mut off = egui_kittest::Harness::new_ui(|ui| {
        widgets::label(ui, "lbl_Short", "Short", rect(10.0, 10.0, 200.0, 20.0));
    });
    off.step();
    assert!(airscout::ui::forms::trace::take_fits(&off.ctx).is_empty());
}

/// Draw `f` into an area that covers the window.
fn test_area(ctx: &egui::Context, f: impl FnOnce(&mut egui::Ui)) {
    let size = ctx.content_rect().size();
    egui::Area::new(egui::Id::unique("gui_fidelity.test_area"))
        .fixed_pos(pos2(0.0, 0.0))
        .show(ctx, |ui| {
            ui.set_min_size(size);
            ui.set_max_size(size);
            f(ui);
        });
}

/// Settings with the synthetic stations TE1ST at JO50AA and TE2ST at JO60AA.
fn synthetic() -> as_settings::Settings {
    as_settings::Settings {
        my_call: "TE1ST".into(),
        my_lat: 50.020833,
        my_lon: 10.041667,
        dx_call: "TE2ST".into(),
        dx_lat: 50.020833,
        dx_lon: 12.041667,
        first_run: false,
        ..Default::default()
    }
}

#[test]
fn settled_keeps_only_the_final_pass_after_a_discard() {
    use airscout::ui::forms::widgets;
    let provider = tile_server().provider();
    let mut h = dialog_harness(
        provider,
        vec2(400.0, 300.0),
        1.0,
        |ctx, p: &mut airscout::tiles::TileProvider| {
            test_area(ctx, |ui| {
                if ui.ctx().current_pass_index() == 0 {
                    widgets::label(
                        ui,
                        "lbl_Discarded",
                        "Discarded",
                        rect(10.0, 10.0, 100.0, 20.0),
                    );
                    airscout::tiles::record_map_probe(ctx, "gm_Discarded", p, true);
                    ui.ctx().request_discard("gui_fidelity: a discarded pass");
                } else {
                    widgets::label(ui, "lbl_Final", "Final", rect(10.0, 40.0, 100.0, 20.0));
                    airscout::tiles::record_map_probe(ctx, "gm_Final", p, true);
                }
            });
        },
    );
    let (trace, fits) = settled(&mut h);
    let names: Vec<&str> = trace.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(names, ["lbl_Final"], "{trace:#?}");
    let names: Vec<&str> = fits.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names, ["lbl_Final"], "{fits:#?}");
    let probes: Vec<String> = airscout::tiles::take_map_probes(&h.ctx)
        .into_iter()
        .map(|p| p.name)
        .collect();
    assert_eq!(probes, ["gm_Final"]);
}

#[test]
fn shell_trace_holds_only_the_last_pass() {
    use airscout::ui::options::OptionsTab;
    let mut sh = shell(synthetic(), vec2(1366.0, 768.0));
    sh.open_options(OptionsTab::General);
    sh.harness.step();
    sh.harness.step();
    let trace = airscout::ui::forms::trace::take(&sh.harness.ctx);
    let fits = airscout::ui::forms::trace::take_fits(&sh.harness.ctx);
    assert!(!trace.is_empty() && !fits.is_empty(), "Options is traced");
    for (i, a) in trace.iter().enumerate() {
        assert!(
            !trace[i + 1..].contains(a),
            "`{}` at {:?} recorded twice",
            a.name,
            a.path
        );
    }
    for (i, a) in fits.iter().enumerate() {
        assert!(
            !fits[i + 1..].contains(a),
            "`{}` fit recorded twice",
            a.name
        );
    }
}

#[test]
fn tile_server_counts_connections() {
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();
    let server = tile_server();
    let cache = tempfile::tempdir().unwrap();
    struct MapState {
        provider: airscout::tiles::TileProvider,
        cache: std::path::PathBuf,
        tiles: Option<walkers::StyledSources>,
        memory: walkers::MapMemory,
    }
    let state = MapState {
        provider: server.provider(),
        cache: cache.path().to_path_buf(),
        tiles: None,
        memory: walkers::MapMemory::default(),
    };
    let mut h = dialog_harness(state, vec2(400.0, 300.0), 1.0, |ctx, s: &mut MapState| {
        test_area(ctx, |ui| {
            let MapState {
                provider,
                cache,
                tiles,
                memory,
            } = s;
            let layer = tiles
                .get_or_insert_with(|| airscout::tiles::tile_layer(provider, None, cache, ctx));
            walkers::Map::new(None, memory, walkers::lon_lat(10.0, 50.0))
                .with_layer(layer, 1.0)
                .show(ui, |_, _, _, _| {});
        });
    });
    let start = std::time::Instant::now();
    while server.hits() == 0 && start.elapsed() < std::time::Duration::from_secs(2) {
        h.step();
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(server.hits() > 0, "the tile layer never reached the server");
}

#[test]
fn map_probe_names_the_provider() {
    let server = tile_server();
    struct ProbeState {
        provider: airscout::tiles::TileProvider,
        memory: walkers::MapMemory,
    }
    let state = ProbeState {
        provider: server.provider(),
        memory: walkers::MapMemory::default(),
    };
    let mut h = dialog_harness(state, vec2(400.0, 300.0), 1.0, |ctx, s: &mut ProbeState| {
        test_area(ctx, |ui| {
            airscout::tiles::record_map_probe(ctx, "gm_Test", &s.provider, true);
            walkers::Map::new(None, &mut s.memory, walkers::lon_lat(10.0, 50.0))
                .show(ui, |_, _, _, _| {});
        });
    });
    airscout::tiles::take_map_probes(&h.ctx);
    h.step();
    let probes = airscout::tiles::take_map_probes(&h.ctx);
    assert_eq!(
        probes,
        vec![airscout::tiles::MapProbe {
            name: "gm_Test".into(),
            url: server.url.clone(),
            cached_only: true,
            darkened: false,
            cached_dark: false,
        }]
    );
    assert!(airscout::tiles::take_map_probes(&h.ctx).is_empty());
    assert_eq!(server.hits(), 0, "the probe opens no socket");
}

#[test]
fn calls_since_mark_counts_only_the_action() {
    use airscout::analysis::AnalysisJob;
    use airscout::app::Services;
    let mut services = CountingServices::default();
    let calls = services.calls.clone();
    services.load_stations(None);
    services.load_stations(None);
    calls.borrow_mut().mark();
    let now = chrono::Utc::now();
    services.run_analysis(7, AnalysisJob::PlaneLists { from: now, to: now });
    let since = calls.borrow().since_mark();
    let jobs = since.local_jobs();
    assert_eq!(jobs.len(), 1, "{jobs:#?}");
    assert_eq!((jobs[0].name, jobs[0].id), ("run_analysis", Some(7)));
    assert!(matches!(
        jobs[0].analysis(),
        Some(AnalysisJob::PlaneLists { .. })
    ));
    assert_eq!(since.network(), 0);
    services
        .start_feed(
            1,
            &synthetic(),
            std::sync::Arc::new(as_aircraft::PlaneInfoCache::new()),
        )
        .unwrap();
    assert_eq!(calls.borrow().since_mark().network(), 1);
    assert_eq!(calls.borrow().local_jobs().len(), 3);
    assert_eq!(calls.borrow().all.len(), 4);
}

#[test]
fn counting_services_record_assertable_arguments() {
    use airscout::app::Services;
    use airscout::services::{PathRequest, PathTarget};
    use as_geo::latlon::GPoint;
    use gui_ref::shell::Args;
    let te1st = GPoint {
        lat: 50.020833,
        lon: 10.041667,
    };
    let te2st = GPoint {
        lat: 50.020833,
        lon: 12.041667,
    };
    let mut services = CountingServices::default();
    let calls = services.calls.clone();
    services.request_path(PathRequest {
        id: 3,
        my: te1st,
        my_call: "TE1ST".into(),
        targets: vec![PathTarget {
            call: "TE2ST".into(),
            pos: te2st,
        }],
        settings: synthetic(),
    });
    services.resolve_watchlist(4, vec![("TE2ST".into(), "JO60AA".into(), true)]);
    let _ = services.station_position("TE2ST", "JO60AA");
    let _ = services.web_state();
    {
        let c = calls.borrow();
        let [path, watch] = &c.all[..] else {
            panic!("two work requests: {:?}", c.all);
        };
        let Args::Path(req) = &path.args else {
            panic!("the path request is kept: {path:?}");
        };
        assert_eq!((path.id, req.my_call.as_str()), (Some(3), "TE1ST"));
        assert_eq!(req.my, te1st);
        assert_eq!(req.targets.len(), 1);
        assert_eq!(
            (req.targets[0].call.as_str(), req.targets[0].pos),
            ("TE2ST", te2st)
        );
        let Args::Watchlist(items) = &watch.args else {
            panic!("the watchlist items are kept: {watch:?}");
        };
        assert_eq!(items, &[("TE2ST".to_owned(), "JO60AA".to_owned(), true)]);
        // the reads are kept apart from the work requests
        let reads: Vec<&str> = c.reads.iter().map(|r| r.name).collect();
        assert_eq!(reads, ["station_position", "web_state"]);
        assert!(matches!(
            &c.reads[0].args,
            Args::Station { call, loc } if call == "TE2ST" && loc == "JO60AA"
        ));
        assert_eq!(c.network(), 0);
        assert!(c.local_jobs().is_empty());
        // no call sign, locator or position in the diagnostics
        let debug = format!("{c:?}");
        for secret in ["TE1ST", "TE2ST", "JO60AA", "50.02", "10.04", "12.04"] {
            assert!(!debug.contains(secret), "{secret} in {debug}");
        }
    }
    calls.borrow_mut().mark();
    let _ = services.background_jobs();
    let since = calls.borrow().since_mark();
    assert!(since.all.is_empty(), "{:?}", since.all);
    assert_eq!(since.reads.len(), 1);
    assert_eq!(since.reads[0].name, "background_jobs");
}

#[test]
fn shell_draws_the_app_frame() {
    let mut sh = shell(synthetic(), vec2(1366.0, 768.0));
    for _ in 0..3 {
        sh.harness.step();
    }
    assert!(airscout::tiles::tiles_cache_dir(sh.data_dir.path()).is_dir());
    assert!(sh.state().map_store.is_some(), "a cold tile store");
}

#[test]
fn open_options_frees_the_maintenance_slot() {
    use airscout::maintenance::{DbId, MaintenanceJob};
    use airscout::ui::options::OptionsTab;
    let mut sh = shell(synthetic(), vec2(1366.0, 768.0));
    sh.open_options(OptionsTab::Database);
    assert_eq!(sh.state().maint.running, None);
    let sizes = sh
        .calls
        .borrow()
        .all
        .iter()
        .filter(|c| matches!(c.maintenance(), Some(MaintenanceJob::Sizes)))
        .count();
    assert_eq!(sizes, 1);
    sh.calls.borrow_mut().mark();
    // the Station Data row comes first
    sh.harness
        .get_all_by_label("Database Maintenance")
        .next()
        .expect("the maintenance buttons")
        .click();
    sh.settle();
    let since = sh.calls.borrow().since_mark();
    assert_eq!(since.all.len(), 1, "{:#?}", since.all);
    assert_eq!(
        since.all[0].maintenance(),
        Some(&MaintenanceJob::Tables(DbId::Stations))
    );
    assert_ne!(sh.state().status, "a maintenance job is running");

    let mut sh = shell(synthetic(), vec2(1366.0, 768.0));
    sh.open_options(OptionsTab::Stations);
    assert!(
        !sh.calls
            .borrow()
            .named("request_options_station_details")
            .is_empty(),
        "the Stations tab reads the station details on entry"
    );
    sh.calls.borrow_mut().mark();
    for _ in 0..5 {
        sh.harness.step();
    }
    // the idle passes make no work request (the cheap reads are kept apart)
    let since = sh.calls.borrow().since_mark();
    assert!(since.all.is_empty(), "{:#?}", since.all);
}

#[test]
fn options_get_the_dialog_tile_provider() {
    use airscout::ui::options::OptionsTab;
    let server = tile_server();
    let mut sh = shell(synthetic(), vec2(1366.0, 768.0));
    let gui = sh.state().settings.gui.clone();
    let configured =
        airscout::tiles::provider_by_name(&gui.map_provider, &gui.thunderforest_api_key);
    assert_eq!(sh.state().dialog_tile_provider(), configured);
    sh.state()
        .tile_policy
        .set_provider_override(Some(server.provider()));
    assert_eq!(sh.state().dialog_tile_provider(), server.provider());
    sh.open_options(OptionsTab::General);
    let dlg = sh.state().options_dlg.as_ref().expect("Options is open");
    assert_eq!(dlg.tile_provider(), Some(&server.provider()));
    assert_eq!(server.hits(), 0);
}

#[test]
fn root_shell_draws_cleanup() {
    use airscout::cleanup::CleanupOutcome;
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("data");
    std::fs::create_dir_all(&data).unwrap();
    let mut h = root_shell(dir.path().join("settings.toml"), data, vec2(900.0, 600.0));
    for _ in 0..3 {
        h.step();
        assert_eq!(root_outcome(&h), None);
    }
    // The dialog is drawn on the Designer frame with the C# caption.
    h.get_by_label("AirScout Cleanup");
    h.get_by_label_contains("Please choose which parts should be erased:");
    h.get_by_label("Cancel").click();
    h.step();
    assert_eq!(root_outcome(&h), Some(CleanupOutcome::Proceed));
}
