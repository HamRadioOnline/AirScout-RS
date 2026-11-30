//! Info tab (`tab_Options_Info`): every Designer label at its rect with the text the C# shows
//! at runtime (`tab_Options_Info_Enter`, `OptionsDlg.cs:3089-3118`), the link labels with their
//! C# character ranges and the license button. `lbl_Options_Map` credits walkers instead of
//! GMap.NET (Decision 13, D-041). The Rust-only port block (name, license, port credit and the
//! NOTICE text, then the AirScout-RS terms and privacy addendum) follows the license button
//! (D-042). The Rust-only donation links sit in the free space at the top right (D-064).

use super::fields::fitted_button;
use crate::ui::dialogs::wizard::port_terms_text;
use crate::ui::forms::geometry::designer_rect;
use crate::ui::forms::trace::{self, Kind};
use crate::ui::forms::widgets;
use eframe::egui::{
    self, pos2, text::CCursor, text::LayoutJob, vec2, Color32, FontId, Rect, ScrollArea, Sense,
    TextFormat, Ui,
};

const NOTICE: &str = include_str!("../../../../../NOTICE");
/// The license text (`LicenseDlg`).
pub const LICENSE: &str = include_str!("../../../../../LICENSE");

/// `lbl_Options_Map.Text`: walkers draws the maps (Decision 13).
const MAP_TEXT: &str = "walkers - slippy map widget for egui (MIT License)";

/// A link on a label: the C# `Links.Add(start, length, url)` (UTF-16 indices; the texts are
/// ASCII). The third field is the hover text: the URL for the Designer links.
type Link = (usize, usize, &'static str);

/// The donation link of the port (D-064).
pub const PORT_DONATE_URL: &str = "https://ko-fi.com/praktimarc";

/// What the user clicked on the page, besides the Designer links (which open their URL).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InfoAction {
    /// `btn_Options_License`: open the license window.
    License,
    /// `lbl_Options_Info_DonateDL2ALF`: open `Donate_URL`, as `pb_Donate` on the Misc. page.
    Donate,
    /// `lbl_Options_Info_DonateHRO`: open [`PORT_DONATE_URL`].
    DonatePort,
}

/// The hover text of the donation links, as on `pb_Donate`.
const DONATE_HOVER: &str = "Click here to open a browser window with link.";

/// One Designer label of the page: name, text, Designer location and size, the x where the
/// next control on its row starts and the y where the next control below it starts (both in
/// page coordinates), and its links.
struct InfoLabel {
    name: &'static str,
    text: String,
    location: [i32; 2],
    size: [i32; 2],
    right: i32,
    bottom: i32,
    links: &'static [Link],
}

/// Right edge of the page's text area (`tab_Options_Info` is 671 wide).
const PAGE_RIGHT: i32 = 671;

/// The Designer labels with their runtime texts and links.
fn labels() -> Vec<InfoLabel> {
    let l = |name, text: &str, location, size, right, bottom, links| InfoLabel {
        name,
        text: text.to_string(),
        location,
        size,
        right,
        bottom,
        links,
    };
    vec![
        l(
            "label19",
            "AirScout",
            [269, 7],
            [125, 31],
            PAGE_RIGHT,
            51,
            &[],
        ),
        l(
            "label20",
            "Aircraft scatter prediction (c) 2014 - 2020 DL2ALF",
            [164, 51],
            [361, 20],
            PAGE_RIGHT,
            79,
            &[],
        ),
        l(
            "lbl_Options_Version",
            &format!("Version: {}", env!("CARGO_PKG_VERSION")),
            [270, 79],
            [111, 20],
            PAGE_RIGHT,
            109,
            &[],
        ),
        l(
            "label23",
            "Free for personal ham radio related use.",
            [180, 109],
            [291, 20],
            PAGE_RIGHT,
            145,
            &[],
        ),
        l("label26", "Idea:", [168, 145], [31, 13], 243, 162, &[]),
        l(
            "label24",
            "DL2ALF",
            [243, 145],
            [46, 13],
            PAGE_RIGHT,
            162,
            &[],
        ),
        l("label51", "Spherical:", [165, 162], [54, 13], 241, 181, &[]),
        l(
            "lbl_Options_Spherical",
            "http://www.movable-type.co.uk/scripts/latlong.html",
            [241, 162],
            [251, 13],
            PAGE_RIGHT,
            181,
            // `Links.Add(0, Text.Length - 1, ...)`: the last character is not linked.
            &[(0, 49, "http://www.movable-type.co.uk/scripts/latlong.html")],
        ),
        l(
            "label27",
            "Maps library:",
            [165, 181],
            [66, 13],
            238,
            211,
            &[],
        ),
        l(
            "lbl_Options_Map",
            MAP_TEXT,
            [238, 181],
            [228, 13],
            PAGE_RIGHT,
            211,
            &[(0, 7, "https://github.com/podusowski/walkers")],
        ),
        l(
            "lbl_Options_Elevation_GLOBE",
            "1km based Elevation Data from GLOBE - Project",
            [164, 211],
            [339, 16],
            PAGE_RIGHT,
            250,
            &[(30, 5, "http://www.ngdc.noaa.gov/mgg/topo/globe.html")],
        ),
        l(
            "lbl_Options_Elevation_SRTM3",
            "3arsec (90m x 90m) Elevation Data from  SRTM - Project",
            [89, 250],
            [477, 16],
            PAGE_RIGHT,
            269,
            &[(40, 14, "http://srtm.usgs.gov/")],
        ),
        l(
            "label17",
            "USGS-authored or produced data and information are in the public domain",
            [137, 269],
            [356, 13],
            PAGE_RIGHT,
            282,
            &[],
        ),
        l(
            "label105",
            "ASTER GDEM is a product of METI and NASA",
            [181, 282],
            [230, 13],
            PAGE_RIGHT,
            314,
            &[],
        ),
        l(
            "lbl_Options_Elevation_SRTM1",
            "1arsec (30m x 30m) Elevation Data from  SRTM - Project and ASTER",
            [89, 314],
            [477, 16],
            PAGE_RIGHT,
            333,
            &[
                (40, 14, "http://srtm.usgs.gov"),
                (58, 6, "http://asterweb.jpl.nasa.gov/index.asp"),
            ],
        ),
        l(
            "label45",
            "USGS-authored or produced data and information are in the public domain",
            [133, 333],
            [356, 13],
            PAGE_RIGHT,
            349,
            &[],
        ),
        l(
            "label30",
            "ASTER GDEM is a product of METI and NASA",
            [181, 349],
            [230, 13],
            PAGE_RIGHT,
            391,
            &[],
        ),
        l(
            "label25",
            "special tnx to DF9IC and DL8AAU for extensive discussions and testing",
            [105, 391],
            [494, 16],
            PAGE_RIGHT,
            419,
            &[],
        ),
    ]
}

/// Gap between the license button and the port block, and between the block's lines.
const BLOCK_GAP: f32 = 8.0;
/// Height of the NOTICE text area and of the addendum's text area.
const NOTICE_HEIGHT: f32 = 200.0;

/// The Rust-only donation links (D-064) in the free space right of `label19`, above
/// `label20`, with the action of each.
fn donate_labels() -> [(InfoLabel, InfoAction); 2] {
    const DL2ALF: &str = "Donate to DL2ALF (AirScout)";
    const HRO: &str = "Donate to HamRadioOnline (AirScout-RS)";
    const DL2ALF_LINKS: &[Link] = &[(0, DL2ALF.len(), DONATE_HOVER)];
    const HRO_LINKS: &[Link] = &[(0, HRO.len(), DONATE_HOVER)];
    [
        (
            InfoLabel {
                name: "lbl_Options_Info_DonateDL2ALF",
                text: DL2ALF.to_string(),
                location: [405, 7],
                size: [260, 17],
                right: PAGE_RIGHT,
                bottom: 26,
                links: DL2ALF_LINKS,
            },
            InfoAction::Donate,
        ),
        (
            InfoLabel {
                name: "lbl_Options_Info_DonateHRO",
                text: HRO.to_string(),
                location: [405, 26],
                size: [260, 17],
                right: PAGE_RIGHT,
                bottom: 45,
                links: HRO_LINKS,
            },
            InfoAction::DonatePort,
        ),
    ]
}

/// Draw the page. A Designer link opens its URL; the license button and the donation links
/// return their action.
pub fn show(ui: &mut Ui) -> Option<InfoAction> {
    let body = ui.max_rect();
    let mut action = None;
    for label in labels() {
        if let Some(i) = link_label(ui, body, &label) {
            ui.ctx().open_url(egui::OpenUrl::new_tab(label.links[i].2));
        }
    }
    for (label, on_click) in donate_labels() {
        if link_label(ui, body, &label).is_some() {
            action = Some(on_click);
        }
    }
    let button = designer_rect(body, [15, 419], [640, 53]);
    let license = fitted_button(
        ui,
        "btn_Options_License",
        "Click here to see the complete license information.",
        button,
        body.right(),
    )
    .clicked();
    if license {
        action = Some(InfoAction::License);
    }
    let block = port_block(ui, button);
    ui.advance_cursor_after_rect(designer_rect(body, [0, 0], [PAGE_RIGHT, 480]).union(block));
    action
}

/// A label at its Designer rect in one galley, its link ranges in the link colour. The body
/// font is used if the text ends before the next control on its row and above the next row,
/// else the small font. Each link is its own clickable `Link` node over its characters with
/// its hover text. Returns the index of the clicked link, if any.
fn link_label(ui: &mut Ui, body: Rect, label: &InfoLabel) -> Option<usize> {
    let rect = designer_rect(body, label.location, label.size);
    trace::record(ui, label.name, Kind::Text, &label.text, rect);
    let max = vec2(
        (body.left() + label.right as f32) - rect.left() - 2.0,
        (body.top() + label.bottom as f32) - rect.top(),
    );
    let body_font = egui::TextStyle::Body.resolve(ui.style());
    let font = if fits(ui, &label.text, body_font.clone(), max) {
        body_font
    } else {
        egui::TextStyle::Small.resolve(ui.style())
    };
    let text_color = ui.visuals().text_color();
    let link_color = ui.visuals().hyperlink_color;
    let galley = ui.painter().layout_job(layout(
        &label.text,
        label.links,
        &font,
        text_color,
        link_color,
    ));
    let shown = widgets::put_left(ui, rect, egui::Label::new(galley.clone()).selectable(false));
    let origin = shown.rect.min;
    let mut clicked = None;
    for (i, &(start, len, hover)) in label.links.iter().enumerate() {
        let x0 = galley.pos_from_cursor(CCursor::new(start)).min.x;
        let x1 = galley.pos_from_cursor(CCursor::new(start + len)).min.x;
        let hot = Rect::from_min_max(
            pos2(origin.x + x0, origin.y),
            pos2(origin.x + x1, shown.rect.bottom()),
        );
        let link = ui.interact(hot, ui.make_persistent_id((label.name, i)), Sense::click());
        let linked = label.text[start..start + len].to_string();
        link.widget_info(|| {
            egui::WidgetInfo::labeled(egui::accesskit::Role::Link, ui.is_enabled(), &linked)
        });
        if link.hovered() || link.has_focus() {
            ui.painter().hline(
                hot.x_range(),
                hot.bottom() - 1.0,
                egui::Stroke::new(1.0, link_color),
            );
            ui.set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if link.on_hover_text(hover).clicked() {
            clicked = Some(i);
        }
    }
    clicked
}

/// Whether `text` in `font` fits `max` on one line.
fn fits(ui: &Ui, text: &str, font: FontId, max: egui::Vec2) -> bool {
    let size = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font, Color32::WHITE)
        .size();
    size.x <= max.x && size.y <= max.y
}

/// `text` as one line, the `links` character ranges in `link_color`.
fn layout(
    text: &str,
    links: &[Link],
    font: &FontId,
    text_color: Color32,
    link_color: Color32,
) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.wrap.max_width = f32::INFINITY;
    let mut at = 0;
    let mut sorted: Vec<&Link> = links.iter().collect();
    sorted.sort_by_key(|l| l.0);
    let format = |color| TextFormat::simple(font.clone(), color);
    for &&(start, len, _) in &sorted {
        if start > at {
            job.append(&text[at..start], 0.0, format(text_color));
        }
        job.append(&text[start..start + len], 0.0, format(link_color));
        at = start + len;
    }
    if at < text.len() {
        job.append(&text[at..], 0.0, format(text_color));
    }
    job
}

/// The Rust-only lines below the license button (D-042): name, license, port credit, the
/// NOTICE text and the AirScout-RS terms and privacy addendum, each text in its own read-only
/// scroll area. Returns the rect they cover.
fn port_block(ui: &mut Ui, button: Rect) -> Rect {
    let width = button.width();
    let mut top = button.bottom() + BLOCK_GAP;
    let mut covered = Rect::from_min_size(button.left_bottom(), vec2(width, 0.0));
    let lines = [
        ("lbl_Options_Info_PortName", "AirScout-RS"),
        ("lbl_Options_Info_PortLicense", "License: GPL-3.0-only"),
        (
            "lbl_Options_Info_PortCredit",
            "Port of AirScout by DL2ALF (https://github.com/dl2alf/AirScout).",
        ),
    ];
    for (name, text) in lines {
        let height = ui
            .painter()
            .layout(
                text.to_owned(),
                egui::TextStyle::Body.resolve(ui.style()),
                Color32::WHITE,
                width,
            )
            .size()
            .y;
        let rect = Rect::from_min_size(pos2(button.left(), top), vec2(width, height));
        trace::record(ui, name, Kind::Text, text, rect);
        let drawn = widgets::put_left(ui, rect, egui::Label::new(text).wrap());
        covered = covered.union(rect.union(drawn.rect));
        top = covered.bottom() + BLOCK_GAP;
    }
    let notice = Rect::from_min_size(pos2(button.left(), top), vec2(width, NOTICE_HEIGHT));
    trace::record(ui, "tb_Options_Info_Notice", Kind::Text, "", notice);
    text_area(ui, "opt_notice", NOTICE, notice);
    let terms = Rect::from_min_size(
        pos2(button.left(), notice.bottom() + BLOCK_GAP),
        vec2(width, NOTICE_HEIGHT),
    );
    let addendum = port_terms_text();
    trace::record(ui, "tb_Options_Info_PortTerms", Kind::Text, addendum, terms);
    text_area(ui, "opt_port_terms", addendum, terms);
    covered.union(terms)
}

/// `text` in a read-only vertical scroll area filling `rect`.
fn text_area(ui: &mut Ui, id: &str, text: &str, rect: Rect) {
    ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
        ScrollArea::vertical()
            .id_salt(id)
            .max_height(rect.height())
            .auto_shrink(false)
            .show(ui, |ui| {
                ui.label(text);
            });
    });
}
