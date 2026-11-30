//! `wp_UserDetails`: the call sign, locator and position of My station and the `gm_Callsign`
//! map with the locator square and the needle (`FirstRunWizard.cs:1127-1394`). The map is the
//! shared [`StationMap`](crate::ui::station_map::StationMap), which draws only locally cached
//! tiles (plan Decision 2, D-046).
//!
//! The fields edit the wizard draft through [`WizardState`]'s user methods, which run the C#
//! `ValidateMyDetails` after each edit; a call that passes the check asks the app for its stored
//! position ([`WizardState::take_call_lookup`]). A click on `btn_QRZ` asks the app for the QRZ
//! lookup ([`WizardState::take_qrz_request`]); nothing else starts it.

use super::WizardState;
use crate::tiles;
use crate::ui::control::FLORAL_WHITE;
use crate::ui::forms::geometry::designer_rect;
use crate::ui::forms::trace::{self, Kind};
use crate::ui::forms::widgets;
use crate::ui::options::stations::{loc_is_valid, station_coordinate, station_text};
use crate::ui::options::{fitted_label, fitted_wrapped_label};
use as_geo::latlon::GPoint;
use as_geo::maidenhead::{self, PositionInRectangle};
use as_maps::TileStore;
use as_stations::callsign;
use eframe::egui::{self, Color32, Rect, TextEdit, Ui};
use std::sync::Arc;

/// `label19` (`FirstRunWizard.resx`, `\r\n` normalised).
const INTRO: &str = "Update your user details here. Exact lat/long values are essential for calculation of the radio horizon.\nStart with entering a valid callsign into the callsign box.\nUse the lat/lon textboxes for numeric input or enter a valid Maidenhead Locator.\nDrag the needle on the map for exact location. Use mouse wheel to zoom in and out.";

/// What the user asked for on the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum UserAction {
    None,
}

/// The recentre of `ValidateMyDetails` (`FirstRunWizard.cs:1180-1197`), once after it asked
/// for one: the centre of the position's locator (auto length) and zoom 12, 15 or 17 for a 6, 8
/// or 10 character locator; other lengths keep the zoom.
fn apply_recentre(st: &mut WizardState) {
    if !std::mem::take(&mut st.user_recentre) {
        return;
    }
    let s = &st.draft;
    let (lat, lon) = (s.my_lat, s.my_lon);
    if !maidenhead::check_lat_lon(lat, lon) {
        return;
    }
    let gui = &s.gui;
    let Some(loc) = maidenhead::loc_from_lat_lon(
        lat,
        lon,
        gui.locator_small_letters_for_subsquares,
        gui.locator_max_length.clamp(6, 14) / 2,
        true,
    )
    .ok()
    .flatten() else {
        return;
    };
    let Ok((mlat, mlon)) = maidenhead::lat_lon_from_loc(&loc, PositionInRectangle::MiddleMiddle)
    else {
        return;
    };
    let zoom = match loc.len() {
        6 => 12.0,
        8 => 15.0,
        10 => 17.0,
        _ => st.user_map.zoom(),
    };
    st.user_map.recentre(GPoint::new(mlat, mlon), zoom);
}

/// Draw the page in `page`, in Designer TabIndex order: `gm_Callsign` (0), `tb_Callsign` (1),
/// `tb_Latitude` (2), `tb_Longitude` (3), `tb_Locator` (4), `btn_QRZ` (17), then `btn_Zoom_In`
/// (24), `btn_Zoom_Out` (25) and `tb_Zoom` (26); the labels before the fields they caption.
/// `store` is the local tile store of the map.
pub(super) fn show(
    ui: &mut Ui,
    page: Rect,
    st: &mut WizardState,
    store: Option<&Arc<TileStore>>,
) -> UserAction {
    apply_recentre(st);

    // `gm_Callsign`: the needle drag's start, tooltip and stop are kept by the map.
    let provider = tiles::provider_by_name(
        &st.draft.gui.map_provider,
        &st.draft.gui.thunderforest_api_key,
    );
    let drag = st.user_map.show(
        ui,
        "gm_Callsign",
        designer_rect(page, [0, 84], [320, 311]),
        &provider,
        store,
        &st.draft.my_call,
        st.draft.gui.map_opacity,
    );
    if let Some(p) = drag.to {
        st.drag_needle(p);
    }

    fitted_wrapped_label(ui, "label19", INTRO, designer_rect(page, [9, 6], [531, 60]));
    let field_x = designer_rect(page, [458, 0], [0, 0]).left();
    let caption = |ui: &mut Ui, name: &str, text: &str, at: [i32; 2], size: [i32; 2]| {
        fitted_label(ui, name, text, designer_rect(page, at, size), field_x)
    };
    let call_caption = caption(ui, "label8", "Callsign:", [344, 93], [52, 15]);
    let loc_caption = caption(ui, "label11", "Locator:", [344, 120], [50, 15]);
    let lat_caption = caption(ui, "label9", "Latitude:", [344, 148], [53, 15]);
    let lon_caption = caption(ui, "label10", "Longitude:", [344, 177], [64, 15]);
    let field = |y| designer_rect(page, [458, y], [107, 21]);

    // `CharacterCasing.Upper`: what is typed is upper-cased.
    let mut call = st.draft.my_call.clone();
    let valid_call = callsign::check(&call);
    if station_text(
        ui,
        "tb_Callsign",
        &mut call,
        valid_call,
        field(90),
        call_caption,
        None,
    )
    .changed()
    {
        st.edit_call(call.to_uppercase());
        ui.ctx().request_repaint();
    }

    // `FormatSpecifier = "F8"`; a stored value outside the range is kept until the user types.
    let (mut lat, mut lon) = (st.draft.my_lat, st.draft.my_lon);
    let lat_changed =
        station_coordinate(ui, "tb_Latitude", &mut lat, 90.0, field(144), lat_caption);
    let lon_changed =
        station_coordinate(ui, "tb_Longitude", &mut lon, 180.0, field(174), lon_caption);
    if lat_changed || lon_changed {
        st.edit_position(GPoint::new(lat, lon));
        ui.ctx().request_repaint();
    }

    let fill = st.locator_fill();
    let mut loc = st.user.my.loc.clone();
    let response = station_text(
        ui,
        "tb_Locator",
        &mut loc,
        loc_is_valid(&st.user.my.loc),
        field(117),
        loc_caption,
        Some(fill),
    );
    st.locator_focused = response.has_focus();
    if response.changed() {
        st.edit_locator(&loc);
        ui.ctx().request_repaint();
    }

    // `btn_QRZ` (TabIndex 17): the one owner-approved network call of the page, only on this
    // click. Enabled with a valid call while no lookup waits for its reply.
    let qrz = egui::UiBuilder::new();
    let qrz = if st.qrz_enabled() {
        qrz
    } else {
        qrz.disabled()
    };
    ui.scope_builder(qrz, |ui| {
        let rect = designer_rect(page, [458, 216], [107, 26]);
        if widgets::button(ui, "btn_QRZ", "QRZ lookup", rect).clicked() {
            st.qrz_request = true;
        }
    });

    let zoom_in = designer_rect(page, [456, 360], [30, 25]);
    let zoom_caption = fitted_label(
        ui,
        "label18",
        "Map Zoom:",
        designer_rect(page, [342, 365], [69, 15]),
        zoom_in.left(),
    );
    if widgets::button(ui, "btn_Zoom_In", "+", zoom_in).clicked() {
        st.user_map.zoom_in();
    }
    if widgets::button(
        ui,
        "btn_Zoom_Out",
        "-",
        designer_rect(page, [533, 360], [30, 25]),
    )
    .clicked()
    {
        st.user_map.zoom_out();
    }
    // `gm_Callsign_OnMapZoomChanged`: `Zoom.ToString()`. The map zooms in whole steps only.
    let rect = designer_rect(page, [495, 361], [30, 23]);
    let text = format!("{}", st.user_map.zoom());
    trace::record(ui, "tb_Zoom", Kind::Text, &text, rect);
    let mut shown = text.as_str();
    ui.put(
        rect,
        TextEdit::singleline(&mut shown)
            .id_salt("tb_Zoom")
            .background_color(FLORAL_WHITE)
            .text_color(Color32::BLACK)
            .desired_width(rect.width())
            .min_size(rect.size()),
    )
    .labelled_by(zoom_caption.id);
    UserAction::None
}
