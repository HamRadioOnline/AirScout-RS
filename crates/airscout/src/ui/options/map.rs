//! Map tab at its Designer rects: the map provider and refresh (`groupBox2`), the overlay
//! switches (`groupBox23`), the user-supplied overlay (`groupBox58`), the tracking gauges
//! (`groupBox22`), the multi-path marks (`groupBox49`), the plane icon sizes (`groupBox30`) and
//! the plane info window rows (`groupBox7`). The Rust-only preloader estimate and Thunderforest
//! key follow below them (D-026), then the "Dark map in dark mode" check box (D-068).

use super::fields::{
    fitted_checkbox, fitted_label, small_label, small_wrapped_label, whole_number,
};
use super::tmp_file::TmpFileKind;
use crate::map_preloader::PRELOAD_MIN_ZOOM;
use crate::tiles;
use crate::ui::forms::geometry::designer_rect;
use crate::ui::forms::trace::{self, Kind};
use crate::ui::forms::widgets;
use crate::ui::map_track::{known_color, KNOWN_COLORS};
use crate::ui::palette;
use as_geo::latlon::GRect;
use as_maps::preload_tile_count;
use as_settings::{Secret, Settings, MAP_PRELOADER_MAX_ZOOM};
use eframe::egui::class::{Classes, HasClasses as _};
use eframe::egui::widget_style::ButtonStyle;
use eframe::egui::{
    self, vec2, Align2, Atom, AtomExt as _, Color32, ComboBox, Rect, Sense, Shape, Stroke,
    StrokeKind, TextEdit, TextStyle, TextWrapMode, Ui, Vec2, WidgetAtom, WidgetInfo,
};
use std::ops::RangeInclusive;
use std::path::PathBuf;

/// `ud_Options_Gauges_Width` (`OptionsDlg.Designer.cs:6604-6617`).
const GAUGE_WIDTH_RANGE: std::ops::RangeInclusive<u32> = 175..=1000;

/// What `tb_Options_Map_ToolTipFont` shows: egui draws one font (Decision 9, D-004, D-024).
const TOOLTIP_FONT_TEXT: &str = "egui default";

/// Edit buffer of the API key, with the "show" toggle. Masked unless shown.
pub struct KeyEdit {
    buf: String,
    pub show: bool,
}

impl KeyEdit {
    pub fn new(key: &Secret) -> Self {
        Self {
            buf: key.expose().to_string(),
            show: false,
        }
    }
}

/// What the Map tab asks the dialog to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MapAction {
    None,
    /// `btn_Options_UserSupplied_Filename`: open the overlay file picker.
    SelectOverlay,
    /// An opening click on `cb_Options_Map_Provider` while the terms are not accepted: show
    /// `MapProviderDlg` (`cb_Options_Map_Provider_DropDown`, `OptionsDlg.cs:1244-1277`).
    ProviderTerms,
}

/// The provider of the short list: the C# lists "None" and "OpenStreetMap" until the terms are
/// accepted; the port has no "None" provider (D-053).
const SHORT_LIST_PROVIDER: &str = "OpenStreetMap";

/// The names `cb_Options_Map_Provider` lists (`tab_Options_Map_Enter`, `OptionsDlg.cs:1194-1210`):
/// every provider of `all` once the terms are `accepted`, else only "OpenStreetMap". A non-empty
/// `stored` name that is not among them follows, so it stays listed and selected; the map falls
/// back as [`tiles::provider_by_name`] does (D-053). An empty `stored` name is never listed,
/// also once the terms are accepted: it would be a blank row.
pub(crate) fn provider_choices(
    accepted: bool,
    stored: &str,
    all: &[tiles::TileProvider],
) -> Vec<String> {
    let mut names: Vec<String> = if accepted {
        all.iter().map(|p| p.name.to_string()).collect()
    } else {
        vec![SHORT_LIST_PROVIDER.to_string()]
    };
    if !stored.is_empty() && !names.iter().any(|n| n == stored) {
        names.push(stored.to_string());
    }
    names
}

/// Draw the Map tab. `provider_combo` receives the id of `cb_Options_Map_Provider`, whose
/// popup the dialog opens after the terms are answered.
pub fn show(
    ui: &mut Ui,
    s: &mut Settings,
    key: &mut KeyEdit,
    provider_combo: &mut Option<egui::Id>,
) -> MapAction {
    let body = ui.max_rect();
    let terms = map_group(ui, s, body, provider_combo);
    general_group(ui, s, body);
    let action = user_supplied_group(ui, s, body);
    gauges_group(ui, s, body);
    multi_path_group(ui, s, body);
    icon_sizes_group(ui, s, body);
    info_window_group(ui, s, body);
    rust_only_controls(ui, s, key, body);
    if terms {
        MapAction::ProviderTerms
    } else {
        action
    }
}

/// `groupBox2` "Map": the provider list, the map opacity, the preloader switch and its zoom,
/// and the screen update interval. True on an opening click of the provider list while the
/// terms are not accepted: the list stays closed and the caller shows `MapProviderDlg`.
fn map_group(
    ui: &mut Ui,
    s: &mut Settings,
    body: Rect,
    provider_combo: &mut Option<egui::Id>,
) -> bool {
    let group = designer_rect(body, [13, 10], [395, 167]);
    let g = &mut s.gui;
    // A stored provider the list would not offer is listed and kept, never reset; the map falls
    // back to OSM for it (provider_by_name).
    let accepted = g.map_provider_accepted;
    let choices = provider_choices(
        accepted,
        &g.map_provider,
        &tiles::providers(&g.thunderforest_api_key),
    );
    let mut terms = false;
    widgets::group_box(ui, "groupBox2", "Map", group, |ui| {
        // `label61` is the list's only caption, so it names the combo.
        let caption = small_wrapped_label(
            ui,
            "label61",
            "You can select different map provider from the list below. Please note that the selection of maps is taken from Great Maps regardless of their legal status. Some of them might be copyrighted or otherwise restricted in use.  \nYou were asked to agree with the terms of use first.\nOpen Street Map is recommended as a default.",
            designer_rect(group, [32, 14], [342, 64]),
        );
        let rect = designer_rect(group, [11, 81], [363, 21]);
        trace::record(ui, "cb_Options_Map_Provider", Kind::Text, "", rect);
        widgets::scoped(ui, rect, |ui| {
            // The id egui's `ComboBox` gives its button (`containers/combo_box.rs:263`).
            let button_id = ui.make_persistent_id(egui::IdSalt::new(PROVIDER_COMBO_SALT));
            // Until the terms are accepted, a closed list is the terms gate: the combo's
            // opening click shows the terms before any list is laid out. The list the
            // answer drops down is egui's own popup, which a click closes as usual.
            let gate = !accepted && !ComboBox::is_open(ui.ctx(), button_id);
            let combo = if gate {
                terms_gate(ui, button_id, &g.map_provider, rect.width())
            } else {
                ComboBox::from_id_salt(PROVIDER_COMBO_SALT)
                    .width(rect.width())
                    .truncate()
                    .selected_text(g.map_provider.clone())
                    .show_ui(ui, |ui| {
                        for name in &choices {
                            ui.selectable_value(&mut g.map_provider, name.clone(), name.as_str());
                        }
                    })
                    .response
            }
            .labelled_by(caption.id);
            debug_assert_eq!(combo.id, button_id);
            *provider_combo = Some(combo.id);
            terms = gate && combo.clicked();
        });

        let field = designer_rect(group, [124, 109], [54, 20]);
        let label = fitted_label(
            ui,
            "label148",
            "Map Opacity:",
            designer_rect(group, [12, 112], [70, 13]),
            field.left(),
        );
        widgets::percentage_field(ui, "ud_Options_Map_Opacity", &mut g.map_opacity, field)
            .labelled_by(label.id);

        // `cb_Options_Map_Preloader_Enabled` / `ud_Options_Map_Preloader_MaxZoom`
        // (OptionsDlg.Designer.cs:7069-7117, label :2321-2329)
        fitted_checkbox(
            ui,
            "cb_Options_Map_Preloader_Enabled",
            "Enable Map Preloading",
            &mut g.map_preloader_enabled,
            designer_rect(group, [230, 111], [136, 17]),
            group,
        );
        let label = small_label(
            ui,
            "label144",
            "down to \nZoom Level:",
            designer_rect(group, [233, 131], [66, 26]),
        );
        let rect = designer_rect(group, [315, 134], [54, 22]);
        let enabled = g.map_preloader_enabled;
        widgets::scoped(ui, rect, |ui| {
            ui.add_enabled_ui(enabled, |ui| {
                whole_number(
                    ui,
                    "ud_Options_Map_Preloader_MaxZoom",
                    &mut g.map_preloader_max_zoom,
                    0..=MAP_PRELOADER_MAX_ZOOM,
                    rect,
                )
                .labelled_by(label.id);
            });
        });

        let field = designer_rect(group, [124, 133], [37, 22]);
        let label = fitted_label(
            ui,
            "label29",
            "Update screen every ",
            designer_rect(group, [9, 137], [109, 13]),
            field.left(),
        );
        whole_number(
            ui,
            "tb_Options_Map_Update_Interval",
            &mut g.map_update_s,
            0..=3600,
            field,
        )
        .labelled_by(label.id);
        fitted_label(
            ui,
            "label97",
            "second(s).",
            designer_rect(group, [167, 137], [56, 13]),
            // label144 starts at x 233.
            group.left() + 233.0,
        );
    });
    ui.advance_cursor_after_rect(group);
    terms
}

/// The id salt of `cb_Options_Map_Provider`.
const PROVIDER_COMBO_SALT: &str = "cb_Options_Map_Provider";

/// `cb_Options_Map_Provider` while the terms are not accepted and its list is closed: the
/// button of egui's `ComboBox` (`containers/combo_box.rs:361-442`), with its id, style, hover
/// and focus feedback and its `ComboBox` role, but without a popup. Its click is the opening
/// click that shows the terms (`cb_Options_Map_Provider_DropDown`, `OptionsDlg.cs:1244-1277`),
/// so no list is drawn or laid out before the terms are answered.
fn terms_gate(ui: &mut Ui, button_id: egui::Id, selected: &str, width: f32) -> egui::Response {
    let classes = Classes::default().with_class(ComboBox::CLASS);
    let ButtonStyle { atom_layout } = ui.widget_style(button_id, &classes);
    // The icon visuals of the combo: the interaction state from the start of this pass.
    let visuals = ui
        .ctx()
        .read_response(button_id)
        .map_or(ui.visuals().widgets.inactive, |r| *ui.style().interact(&r));
    let icon = Atom::paint(Vec2::splat(ui.spacing().icon_width), move |ui, args| {
        let rect = args.rect.expand(visuals.expansion);
        let rect = Rect::from_center_size(
            rect.center(),
            vec2(rect.width() * 0.7, rect.height() * 0.45),
        );
        ui.painter()
            .add(Shape::rotated_triangle(rect, 0.0, visuals.fg_stroke.color));
    })
    .atom_grow(true)
    .atom_align(Align2::RIGHT_CENTER);
    let min_size = vec2(width, 0.0).max(atom_layout.min_size);
    let response = atom_layout
        .apply(
            WidgetAtom::new((selected.to_owned(), icon))
                .id(button_id)
                .sense(Sense::click())
                .fallback_font(TextStyle::Button)
                .wrap_mode(TextWrapMode::Truncate),
        )
        .min_size(min_size)
        .show(ui)
        .response;
    response.widget_info(|| {
        let mut info = WidgetInfo::new(egui::Role::ComboBox);
        info.enabled = ui.is_enabled();
        info.current_text_value = Some(selected.to_owned());
        info
    });
    response
}

/// `groupBox30` "Plane Icon Sizes per Category": the icon size per plane category
/// (`GuiSettings::planes_icon_size` is `[Light, Medium, Heavy, Superheavy]`).
fn icon_sizes_group(ui: &mut Ui, s: &mut Settings, body: Rect) {
    let group = designer_rect(body, [415, 387], [242, 87]);
    let sizes = &mut s.gui.planes_icon_size;
    widgets::group_box(
        ui,
        "groupBox30",
        "Plane Icon Sizes per Category",
        group,
        |ui| {
            for (index, label_name, text, at, size, name, field_at) in [
                (
                    0,
                    "label80",
                    "Light:",
                    [15, 21],
                    [33, 13],
                    "tb_Options_Planes_IconSize_L",
                    [63, 17],
                ),
                (
                    1,
                    "label83",
                    "Medium:",
                    [15, 47],
                    [47, 13],
                    "tb_Options_Planes_IconSize_M",
                    [63, 43],
                ),
                (
                    2,
                    "label82",
                    "Heavy:",
                    [131, 21],
                    [41, 13],
                    "tb_Options_Planes_IconSize_H",
                    [183, 15],
                ),
                (
                    3,
                    "label81",
                    "Super:",
                    [131, 47],
                    [38, 13],
                    "tb_Options_Planes_IconSize_S",
                    [183, 43],
                ),
            ] {
                let field = designer_rect(group, field_at, [37, 22]);
                let label = fitted_label(
                    ui,
                    label_name,
                    text,
                    designer_rect(group, at, size),
                    field.left(),
                );
                whole_number(ui, name, &mut sizes[index], 0..=128, field).labelled_by(label.id);
            }
            fitted_label(
                ui,
                "label84",
                "Restart of AirScout required!",
                designer_rect(group, [41, 66], [159, 15]),
                group.right(),
            );
        },
    );
    ui.advance_cursor_after_rect(group);
}

/// `groupBox7` "Info Window Elements": the units, the tooltip font and the three column boxes
/// of plane info rows, each with its visibility caption at the bottom.
fn info_window_group(ui: &mut Ui, s: &mut Settings, body: Rect) {
    let group = designer_rect(body, [14, 183], [394, 291]);
    let w = &mut s.gui.info_win;
    widgets::group_box(ui, "groupBox7", "Info Window Elements", group, |ui| {
        fitted_label(
            ui,
            "label72",
            "Units:",
            designer_rect(group, [8, 23], [34, 13]),
            group.left() + 66.0,
        );
        // `RadioButton`s: picking one clears the other; stored flags are shown as they are.
        if widgets::radio(
            ui,
            "rb_Options_InfoWin_Metric",
            "Metric",
            w.metric,
            designer_rect(group, [66, 19], [54, 17]),
        )
        .clicked()
        {
            (w.metric, w.imperial) = (true, false);
        }
        if widgets::radio(
            ui,
            "rb_Options_InfoWin_Imperial",
            "Imperial",
            w.imperial,
            designer_rect(group, [139, 19], [61, 17]),
        )
        .clicked()
        {
            (w.metric, w.imperial) = (false, true);
        }

        // Decision 9: the caption and the read-only field; no font picker (D-024).
        let field = designer_rect(group, [55, 40], [179, 20]);
        let label = fitted_label(
            ui,
            "label62",
            "Font:",
            designer_rect(group, [8, 43], [31, 13]),
            field.left(),
        );
        trace::record(ui, "tb_Options_Map_ToolTipFont", Kind::Text, "", field);
        let mut text = TOOLTIP_FONT_TEXT;
        ui.put(
            field,
            TextEdit::singleline(&mut text)
                .desired_width(field.width())
                .min_size(field.size()),
        )
        .labelled_by(label.id);

        let column = designer_rect(group, [14, 68], [127, 209]);
        widgets::group_box(ui, "groupBox29", "", column, |ui| {
            for (name, text, value, at, size) in [
                (
                    "cb_Options_InfoWin_Position",
                    "Plane Position",
                    &mut w.position,
                    [6, 18],
                    [107, 17],
                ),
                (
                    "cb_Options_InfoWin_Alt",
                    "Plane Altitude",
                    &mut w.alt,
                    [6, 37],
                    [105, 17],
                ),
                (
                    "cb_Options_InfoWin_Track",
                    "Plane Track",
                    &mut w.track,
                    [6, 56],
                    [95, 17],
                ),
                (
                    "cb_Options_InfoWin_Type",
                    "Plane Type",
                    &mut w.type_,
                    [6, 75],
                    [90, 17],
                ),
            ] {
                fitted_checkbox(
                    ui,
                    name,
                    text,
                    value,
                    designer_rect(column, at, size),
                    column,
                );
            }
            small_wrapped_label(
                ui,
                "label74",
                "Always visible",
                designer_rect(column, [7, 136], [114, 64]),
            );
        });

        let column = designer_rect(group, [147, 68], [122, 209]);
        widgets::group_box(ui, "groupBox33", "", column, |ui| {
            for (name, text, value, at, size) in [
                (
                    "cb_Options_InfoWin_Dist",
                    "Crossing Distance",
                    &mut w.dist,
                    [11, 18],
                    [111, 17],
                ),
                (
                    "cb_Options_InfoWin_Time",
                    "Crossing Time",
                    &mut w.time,
                    [11, 38],
                    [92, 17],
                ),
                (
                    "cb_Options_InfoWin_Angle",
                    "Crossing Angle",
                    &mut w.angle,
                    [11, 57],
                    [96, 17],
                ),
                (
                    "cb_Options_InfoWin_Epsilon",
                    "Elevation Angles",
                    &mut w.epsilon,
                    [11, 76],
                    [105, 17],
                ),
                (
                    "cb_Options_InfoWin_Squint",
                    "Squint Angle",
                    &mut w.squint,
                    [11, 96],
                    [86, 17],
                ),
                // The Designer puts it at [275, 310] in groupBox7, outside the group's
                // 394 x 291 rect; it is a detailed-mode row (`style.rs`), so it moves into this
                // column below Squint (D-025).
                (
                    "cb_Options_InfoWin_Speed",
                    "Plane Speed",
                    &mut w.speed,
                    [11, 115],
                    [87, 17],
                ),
            ] {
                fitted_checkbox(
                    ui,
                    name,
                    text,
                    value,
                    designer_rect(column, at, size),
                    column,
                );
            }
            small_wrapped_label(
                ui,
                "label75",
                "Visible only in detailed window when crossing",
                designer_rect(column, [11, 136], [100, 64]),
            );
        });

        let column = designer_rect(group, [275, 68], [113, 209]);
        widgets::group_box(ui, "groupBox34", "", column, |ui| {
            for (name, text, value, at, size) in [
                (
                    "cb_Options_InfoWin_MyAzimuth",
                    "My Azimuth",
                    &mut w.my_azimuth,
                    [18, 18],
                    [80, 17],
                ),
                (
                    "cb_Options_InfoWin_MyElevation",
                    "My Elevation",
                    &mut w.my_elevation,
                    [18, 38],
                    [87, 17],
                ),
                (
                    "cb_Options_InfoWin_MyDoppler",
                    "My Doppler",
                    &mut w.my_doppler,
                    [18, 57],
                    [80, 17],
                ),
                (
                    "cb_Options_InfoWin_DXAzimuth",
                    "DX Azimuth",
                    &mut w.dx_azimuth,
                    [18, 77],
                    [81, 17],
                ),
                (
                    "cb_Options_InfoWin_DXElevation",
                    "DX Elevation",
                    &mut w.dx_elevation,
                    [18, 96],
                    [88, 17],
                ),
                (
                    "cb_Options_InfoWin_DXDoppler",
                    "DX Doppler",
                    &mut w.dx_doppler,
                    [18, 115],
                    [81, 17],
                ),
            ] {
                fitted_checkbox(
                    ui,
                    name,
                    text,
                    value,
                    designer_rect(column, at, size),
                    column,
                );
            }
            small_wrapped_label(
                ui,
                "label76",
                "Visible only in detailed window and when tracking",
                designer_rect(column, [6, 136], [100, 64]),
            );
        });
    });
    ui.advance_cursor_after_rect(group);
}

/// The Rust-only Map controls (D-026), after the Designer groups: the preloader tile estimate
/// and the Thunderforest API key with its "show" toggle; then the "Dark map in dark mode"
/// check box (D-068).
fn rust_only_controls(ui: &mut Ui, s: &mut Settings, key: &mut KeyEdit, body: Rect) {
    let g = &mut s.gui;
    // O(zoom levels), no list: cheap enough for every frame
    let a = &s.area;
    let area = GRect::new(a.min_lat, a.min_lon, a.max_lat, a.max_lon);
    let n = preload_tile_count(&area, PRELOAD_MIN_ZOOM, g.map_preloader_max_zoom);
    let text = format!(
        "Preloads about {n} tiles from www.airscout.eu (OpenStreetMap only); off by default."
    );
    let rect = designer_rect(body, [14, 480], [643, 17]);
    trace::record(
        ui,
        "lbl_Options_Map_PreloadEstimate",
        Kind::Text,
        &text,
        rect,
    );
    widgets::put_left(ui, rect, egui::Label::new(text).extend());

    let row = designer_rect(body, [14, 502], [394, 22]);
    let label_rect = Rect::from_min_size(row.min, vec2(140.0, row.height()));
    let field = Rect::from_min_size(label_rect.right_top(), vec2(180.0, row.height()));
    let label = fitted_label(
        ui,
        "lbl_Options_Map_ThunderforestKey",
        "Thunderforest API key",
        label_rect,
        field.left(),
    );
    trace::record(ui, "tb_Options_Map_ThunderforestKey", Kind::Text, "", field);
    let edit = TextEdit::singleline(&mut key.buf)
        .password(!key.show)
        .desired_width(field.width())
        .min_size(field.size());
    if ui.put(field, edit).labelled_by(label.id).changed() {
        g.thunderforest_api_key = Secret::from(key.buf.trim());
    }
    let toggle = Rect::from_min_max(field.right_top() + vec2(6.0, 0.0), row.max);
    trace::record(
        ui,
        "cb_Options_Map_ThunderforestKey_Show",
        Kind::Text,
        "show",
        toggle,
    );
    widgets::put_left(ui, toggle, egui::Checkbox::new(&mut key.show, "show"));
    ui.advance_cursor_after_rect(row);

    // D-068: right of the key row, after it in reading order.
    let rect = designer_rect(body, [415, 504], [242, 17]);
    fitted_checkbox(
        ui,
        "cb_Options_Map_DarkMap",
        "Dark map in dark mode",
        &mut g.map_dark,
        rect,
        rect,
    );
    ui.advance_cursor_after_rect(rect);
}

/// `groupBox23` "General": the overlay switches. `groupBox39` (an empty placeholder group,
/// Decision 10) is not drawn.
fn general_group(ui: &mut Ui, s: &mut Settings, body: Rect) {
    let group = designer_rect(body, [415, 10], [241, 78]);
    let g = &mut s.gui;
    widgets::group_box(ui, "groupBox23", "General ", group, |ui| {
        for (name, text, value, at, size) in [
            (
                "cb_Options_Airports_Activate",
                "Airports",
                &mut g.map_show_airports,
                [16, 13],
                [61, 17],
            ),
            (
                "cb_Options_Locators_Activate",
                "Locator Grid",
                &mut g.map_show_locators,
                [118, 13],
                [84, 17],
            ),
            (
                "cb_Options_Distances_Activated",
                "Distance Circles",
                &mut g.map_show_distances,
                [16, 34],
                [102, 17],
            ),
            (
                "cb_Options_Watchlist_Activate",
                "Watchlist Locations",
                &mut g.map_show_watchlist,
                [118, 34],
                [119, 17],
            ),
            (
                "cb_Options_Beamwidths_Activate",
                "Beamwidths",
                &mut g.map_show_beam_width,
                [16, 55],
                [83, 17],
            ),
            (
                "cb_Options_ShowUserSuppliedOverlay",
                "User Supplied",
                &mut g.overlay_enabled,
                [118, 57],
                [92, 17],
            ),
        ] {
            fitted_checkbox(ui, name, text, value, designer_rect(group, at, size), group);
        }
    });
    ui.advance_cursor_after_rect(group);
}

/// `groupBox58` "User supplied Overlay": the image file, its opacity and its lat/lon box.
fn user_supplied_group(ui: &mut Ui, s: &mut Settings, body: Rect) -> MapAction {
    let group = designer_rect(body, [415, 91], [242, 124]);
    let g = &mut s.gui;
    let mut action = MapAction::None;
    widgets::group_box(ui, "groupBox58", "User supplied Overlay", group, |ui| {
        let field = designer_rect(group, [68, 24], [114, 20]);
        let label = fitted_label(
            ui,
            "label209",
            "Filename:",
            designer_rect(group, [15, 28], [52, 13]),
            field.left(),
        );
        overlay_filename(ui, &mut g.overlay_filename, field).labelled_by(label.id);
        if widgets::button(
            ui,
            "btn_Options_UserSupplied_Filename",
            "Select",
            designer_rect(group, [188, 23], [47, 23]),
        )
        .clicked()
        {
            action = MapAction::SelectOverlay;
        }

        let field = designer_rect(group, [68, 49], [54, 20]);
        let label = fitted_label(
            ui,
            "label210",
            "Opacity:",
            designer_rect(group, [15, 51], [46, 13]),
            field.left(),
        );
        widgets::percentage_field(
            ui,
            "pc_Options_UserSupplied_Opacity",
            &mut g.overlay_opacity,
            field,
        )
        .labelled_by(label.id);

        for (label_name, text, at, size, name, value, range, field_at) in [
            (
                "label200",
                "Min. Lat:",
                [15, 77],
                [48, 13],
                "tb_Options_UserSupplied_MinLat",
                &mut g.overlay_min_lat,
                -90.0..=90.0,
                [69, 72],
            ),
            (
                "label208",
                "Min. Lon:",
                [131, 76],
                [51, 13],
                "cb_Options_UserSupplied_MinLon",
                &mut g.overlay_min_lon,
                -180.0..=180.0,
                [185, 72],
            ),
            (
                "label34",
                "Max. Lat:",
                [15, 101],
                [51, 13],
                "cb_Options_UserSupplied_MaxLat",
                &mut g.overlay_max_lat,
                -90.0..=90.0,
                [69, 96],
            ),
            (
                "label204",
                "Max. Lon:",
                [131, 101],
                [54, 13],
                "cb_Options_UserSupplied_MaxLon",
                &mut g.overlay_max_lon,
                -180.0..=180.0,
                [185, 97],
            ),
        ] {
            let field = designer_rect(group, field_at, [50, 22]);
            let label = fitted_label(
                ui,
                label_name,
                text,
                designer_rect(group, at, size),
                field.left(),
            );
            degrees(ui, name, value, range, field).labelled_by(label.id);
        }
    });
    ui.advance_cursor_after_rect(group);
    action
}

/// `tb_Options_UserSupplied_Filename`: the path as text. An empty field stores `None`; the
/// stored path is written only when the user edits the field.
fn overlay_filename(ui: &mut Ui, value: &mut Option<PathBuf>, rect: Rect) -> egui::Response {
    trace::record(ui, "tb_Options_UserSupplied_Filename", Kind::Text, "", rect);
    let mut text = value
        .as_ref()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default();
    let response = ui.put(
        rect,
        TextEdit::singleline(&mut text)
            .desired_width(rect.width())
            .min_size(rect.size()),
    );
    if response.changed() {
        *value = (!text.is_empty()).then(|| PathBuf::from(text));
    }
    response
}

/// A `DoubleTextBox` with `FormatSpecifier = "F2"` and its Designer min/max. An edit is clamped
/// to `range`; a stored value outside it, or with more decimals, is shown as is and kept until
/// the user changes the text.
fn degrees(
    ui: &mut Ui,
    name: &str,
    value: &mut f64,
    range: RangeInclusive<f64>,
    rect: Rect,
) -> egui::Response {
    trace::record(ui, name, Kind::Text, "", rect);
    let drag = egui::DragValue::new(value)
        .range(range)
        .speed(0.1)
        .fixed_decimals(2)
        .clamp_existing_to_range(false)
        .min_size(rect.size());
    widgets::number_field(
        ui,
        drag,
        widgets::number_text,
        widgets::egui_number,
        |ui, w| ui.put(rect, w),
    )
}

/// The overlay file behind `btn_Options_UserSupplied_Filename`, with the C# filter
/// `Dlg.Filter = "Image Files|*.jpg;*.jpeg;*.png;*.bmp;*.tiff"` (`OptionsDlg.cs:3363`).
pub(super) const OVERLAY_FILE: TmpFileKind = TmpFileKind::new(
    "options_overlay_file",
    "User supplied Overlay",
    "Image file",
    &["jpg", "jpeg", "png", "bmp", "tiff"],
);

/// `groupBox22` "Tracking Gauges": the large tracking display, its gauge width and colour.
fn gauges_group(ui: &mut Ui, s: &mut Settings, body: Rect) {
    let group = designer_rect(body, [415, 221], [242, 96]);
    let g = &mut s.gui;
    widgets::group_box(ui, "groupBox22", "Tracking Gauges", group, |ui| {
        fitted_checkbox(
            ui,
            "cb_Options_Gauges_Show",
            "Show large Tracking Display on map",
            &mut g.tracking_gauges_show,
            designer_rect(group, [16, 19], [199, 17]),
            group,
        );
        let width = designer_rect(group, [174, 41], [63, 22]);
        let label = fitted_label(
            ui,
            "label188",
            "Azimuth/Elevation Gauge Width:",
            designer_rect(group, [7, 44], [162, 13]),
            width.left(),
        );
        gauge_width(ui, &mut g.gauge_width, width).labelled_by(label.id);
        let combo = designer_rect(group, [106, 69], [130, 21]);
        let label = fitted_label(
            ui,
            "label198",
            "Gauge ForeColor:",
            designer_rect(group, [10, 72], [90, 13]),
            combo.left(),
        );
        gauge_color_combo(ui, &mut g.gauge_forecolor, combo).labelled_by(label.id);
    });
    ui.advance_cursor_after_rect(group);
}

/// `groupBox49` "Multi-Path": the mark size and the call labels at the watchlist locations.
fn multi_path_group(ui: &mut Ui, s: &mut Settings, body: Rect) {
    let group = designer_rect(body, [415, 323], [242, 62]);
    widgets::group_box(ui, "groupBox49", "Multi-Path", group, |ui| {
        fitted_checkbox(
            ui,
            "cb_Options_Map_SmallMarkers",
            "Use Small Markers for all Path Marks",
            &mut s.web.map_small_markers,
            designer_rect(group, [18, 16], [199, 17]),
            group,
        );
        fitted_checkbox(
            ui,
            "cb_Options_Map_LabelCalls",
            "Show Labels with Callsign at Locations",
            &mut s.gui.map_label_calls,
            designer_rect(group, [18, 35], [209, 17]),
            group,
        );
    });
    ui.advance_cursor_after_rect(group);
}

/// `ud_Options_Gauges_Width`: a whole-number field; an edit is rounded and clamped to
/// [`GAUGE_WIDTH_RANGE`], a stored value outside it is shown as is and kept until the user
/// changes the text.
fn gauge_width(ui: &mut Ui, value: &mut u32, rect: Rect) -> egui::Response {
    trace::record(ui, "ud_Options_Gauges_Width", Kind::Text, "", rect);
    let (min, max) = (
        f64::from(*GAUGE_WIDTH_RANGE.start()),
        f64::from(*GAUGE_WIDTH_RANGE.end()),
    );
    let drag = egui::DragValue::from_get_set(|edit| {
        if let Some(edit) = edit.filter(|edit| edit.is_finite()) {
            // In 175..=1000 after the clamp, so the cast is exact.
            *value = edit.round().clamp(min, max) as u32;
        }
        f64::from(*value)
    })
    .range(min..=max)
    .speed(1.0)
    .max_decimals(0)
    .clamp_existing_to_range(false)
    .min_size(rect.size());
    widgets::number_field(
        ui,
        drag,
        widgets::number_text,
        |text| {
            let text = text.trim();
            text.parse::<i64>()
                .map(|v| v as f64)
                .ok()
                .or_else(|| text.parse::<f64>().ok().map(f64::round))
        },
        |ui, w| ui.put(rect, w),
    )
}

/// `cb_Options_Gauges_ForeColor`: a drop-down list of the known colours with a swatch, shown as
/// `Color [Name]` and stored as the name (`OptionsDlg.cs:1212-1349`). The stored name matches
/// ignoring case (`Color.FromName`); an unknown stored name selects nothing and is kept.
fn gauge_color_combo(ui: &mut Ui, value: &mut String, rect: Rect) -> egui::Response {
    trace::record(ui, "cb_Options_Gauges_ForeColor", Kind::Text, "", rect);
    let current = known_color(value).map(|(n, _)| n);
    let selected = current.map(|n| format!("Color [{n}]")).unwrap_or_default();
    widgets::scoped(ui, rect, |ui| {
        let row = ui.spacing().interact_size.y;
        ComboBox::from_id_salt("cb_Options_Gauges_ForeColor")
            .width(rect.width())
            .truncate()
            .height(row * 10.0)
            .selected_text(selected)
            .show_ui(ui, |ui| {
                for (name, [r, g, b, a]) in KNOWN_COLORS {
                    ui.horizontal(|ui| {
                        // The swatch selects like its text.
                        let (swatch, swatch_response) = ui.allocate_exact_size(
                            vec2(2.0 * (row - 4.0), row - 4.0),
                            Sense::click(),
                        );
                        ui.painter().rect(
                            swatch,
                            0.0,
                            Color32::from_rgba_unmultiplied(r, g, b, a),
                            Stroke::new(1.0, palette::SWATCH_BORDER.of(ui)),
                            StrokeKind::Inside,
                        );
                        let text = format!("Color [{name}]");
                        let label = ui.selectable_label(current == Some(name), text);
                        if label.clicked() || swatch_response.clicked() {
                            *value = name.to_string();
                        }
                    });
                }
            })
            .response
    })
}
