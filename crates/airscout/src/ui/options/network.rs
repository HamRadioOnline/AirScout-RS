//! Network tab (`tab_Options_Network`): the `Activate Server`, `UDP Server Settings` and
//! `HTTP Server Settings` groups and the `label86` caution, all at their Designer rects. The
//! Rust-only security texts, the localhost address and the HTTP server state follow `label86`
//! as one block (D-035).

use super::fields::{
    fitted_checkbox, fitted_label, fitted_wrapped, fitted_wrapped_label, text_field, whole_number,
};
use crate::ui::forms::geometry::designer_rect;
use crate::ui::forms::trace::{self, Kind};
use crate::ui::forms::widgets;
use crate::web_service::WebState;
use as_settings::{Settings, TrackUdp};
use eframe::egui::{self, vec2, Color32, Rect, RichText, Ui};

/// `label3.Text` (`OptionsDlg.resx`).
const LABEL3: &str = "AirScout can work as a server in a network. \n\nUDP Server: \nYou can ask \
for a path calculation between two stations and AirScout will return the planes near path and \
their portential for a reflection. \n\nHTTP Server: \nYou can ask for latest plane positions via \
simple http-request (e.g. from a web browser. The result is delivered as a JSON file which can \
used to run own services and calculations.\n\nSee documentation for further details.";

/// `label86.Text` (`OptionsDlg.resx`).
const LABEL86: &str = "CAUTION: Running a web service is a potential security hole! You should \
activate this function only inside a private network.\n\nDepending on your user profile you will \
prompted several times by the Operating System on first run. Please accept all security queries \
with \"Yes\" or \"Accept\". \nOtherwise the web service will not run properly.";

/// `label86`: `Color.LightSalmon` background, `Color.White` text.
const LIGHT_SALMON: Color32 = Color32::from_rgb(255, 160, 122);

/// Gap between `label86` and the Rust-only block, and between the block's lines.
const BLOCK_GAP: f32 = 8.0;

pub fn show(ui: &mut Ui, s: &mut Settings, web: &WebState) {
    let body = ui.max_rect();

    let activate = designer_rect(body, [12, 12], [647, 227]);
    widgets::group_box(ui, "groupBox31", "Activate Server", activate, |ui| {
        fitted_checkbox(
            ui,
            "cb_Options_Server_Activate",
            "Activate Network Server",
            &mut s.server.activate,
            designer_rect(activate, [13, 23], [142, 17]),
            activate,
        )
        .on_hover_text("Starts the Win-Test UDP server and the HTTP server.");
        fitted_wrapped_label(
            ui,
            "label3",
            LABEL3,
            designer_rect(activate, [10, 49], [631, 176]),
        );
    });

    let udp = designer_rect(body, [12, 245], [307, 91]);
    widgets::group_box(ui, "groupBox24", "UDP Server Settings", udp, |ui| {
        let name = designer_rect(udp, [153, 30], [57, 20]);
        let caption = fitted_label(
            ui,
            "label4",
            "AirScout UDP Server Name:",
            designer_rect(udp, [6, 33], [141, 13]),
            name.left(),
        );
        text_field(ui, "tb_Options_Server_Name", &mut s.server.name, name).labelled_by(caption.id);
        let port = designer_rect(udp, [153, 56], [57, 22]);
        let caption = fitted_label(
            ui,
            "label6",
            "AirScout UDP Server Port:",
            designer_rect(udp, [6, 60], [132, 13]),
            port.left(),
        );
        whole_number(
            ui,
            "tb_Options_Server_Port",
            &mut s.server.port,
            0..=65535,
            port,
        )
        .labelled_by(caption.id);
    });

    let http = designer_rect(body, [325, 245], [334, 91]);
    widgets::group_box(ui, "groupBox32", "HTTP Server Settings", http, |ui| {
        let port = designer_rect(http, [150, 28], [57, 22]);
        let caption = fitted_label(
            ui,
            "label85",
            "AirScout HTTP Server Port:",
            designer_rect(http, [6, 33], [138, 13]),
            port.left(),
        );
        whole_number(
            ui,
            "tb_Options_Webserver_Port",
            &mut s.web.port,
            0..=65535,
            port,
        )
        .labelled_by(caption.id);
    });

    let caution = designer_rect(body, [12, 339], [647, 116]);
    trace::record(ui, "label86", Kind::Text, LABEL86, caution);
    ui.painter().rect_filled(caution, 0.0, LIGHT_SALMON);
    let text = fitted_wrapped(ui, LABEL86, caution).color(Color32::WHITE);
    widgets::put_left(ui, caution, egui::Label::new(text).wrap());

    let block = rust_only_block(ui, s, web, caution);
    ui.advance_cursor_after_rect(activate.union(block));
}

/// The Rust-only lines below `label86` (D-035), each wrapped at the width of `label86`. Returns
/// the rect they cover.
fn rust_only_block(ui: &mut Ui, s: &Settings, web: &WebState, caution: Rect) -> Rect {
    let lines = [
        (
            "lbl_Options_Network_UdpSecurity",
            "The UDP server listens on all network interfaces (0.0.0.0) without authentication. \
             Win-Test and wtKST send to it."
                .to_string(),
        ),
        (
            "lbl_Options_Network_HttpSecurity",
            "The HTTP server listens on all network interfaces (0.0.0.0) without authentication \
             or encryption. Anyone on your network can open it and read your call, position, DX \
             station and watchlist."
                .to_string(),
        ),
        (
            "lbl_Options_Network_UrlCredentials",
            "The served plane feed URL and KST websocket URL have their username, password and \
             query string removed. A credential placed in the URL path is served as configured \
             and still reaches the network: do not put a token in the path."
                .to_string(),
        ),
        (
            "lbl_Options_Network_Localhost",
            format!(
                "Open http://localhost:{}/ in a browser on this computer.",
                s.web.port
            ),
        ),
        ("lbl_Options_Network_HttpState", web_state_text(web)),
    ];
    let mut top = caution.bottom() + BLOCK_GAP;
    let mut covered = Rect::from_min_size(caution.left_bottom(), vec2(caution.width(), 0.0));
    for (name, text) in lines {
        let width = caution.width();
        let height = ui
            .painter()
            .layout(
                text.clone(),
                egui::TextStyle::Body.resolve(ui.style()),
                Color32::WHITE,
                width,
            )
            .size()
            .y;
        let rect = Rect::from_min_size(egui::pos2(caution.left(), top), vec2(width, height));
        trace::record(ui, name, Kind::Text, &text, rect);
        let drawn = widgets::put_left(ui, rect, egui::Label::new(RichText::new(text)).wrap());
        covered = covered.union(rect.union(drawn.rect));
        top = covered.bottom() + BLOCK_GAP;
    }
    covered
}

/// What the HTTP server does now, in plain words. The error is the bind error only.
fn web_state_text(web: &WebState) -> String {
    match web {
        WebState::Off => "HTTP server: off".to_string(),
        WebState::Starting => "HTTP server: starting...".to_string(),
        WebState::Listening(port) => format!("HTTP server: listening on port {port}"),
        WebState::NotListening(e) => {
            // the server's error texts start with its own name
            let e = e.strip_prefix("Web server: ").unwrap_or(e);
            format!("HTTP server: not listening: {e}")
        }
    }
}

/// Errors that block OK: the UDP and the HTTP server need different ports.
pub fn validate(s: &Settings) -> Vec<String> {
    let mut e = Vec::new();
    if s.server.port == s.web.port {
        e.push("UDP Server and HTTP Server must have different port numbers.".to_string());
    }
    e
}

/// Warnings for two enabled sockets on one port. They do not block OK.
pub fn port_warnings(s: &Settings) -> Vec<String> {
    let mut w = Vec::new();
    if s.server.activate && s.track.activate {
        let (port, name) = match s.track.udp {
            TrackUdp::None => return w,
            TrackUdp::WinTest => (s.track.udp_wintest_port, "Win-Test"),
            TrackUdp::AirScout => (s.track.udp_airscout_port, "AirScout"),
        };
        if port == s.server.port {
            w.push(format!(
                "Network: port {port} is used by the UDP server and by the tracking output ({name})."
            ));
        }
    }
    w
}
