# Dark and Light Mode Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A System/Light/Dark theme setting, every fixed UI colour with a readable dark variant, and a dark basemap (Thunderforest Transport Dark with a user or built-in key, else locally darkened tiles).

**Architecture:** `gui.theme` drives `ctx.set_theme` each frame. A `ui::palette` module of light/dark `Pair`s replaces the hard-coded UI `Color32`s; light values are today's values. The tile policy picks the basemap per pass (chosen provider, darkened chosen provider, or Transport Dark) and a key check through `Services` switches to darkened tiles when Thunderforest refuses the key.

**Tech Stack:** Rust, egui/eframe 0.37, walkers 0.66, egui_kittest, `image` 0.25 (png), reqwest 0.12 blocking, GitHub Actions, cross.

**Spec:** `docs/superpowers/specs/2026-11-30-dark-light-mode-design.md`

## Global Constraints

- Light mode stays identical: every palette pair's `light` equals the colour it replaced; light traces keep matching the Designer references.
- Dark text contrast at least 4.5:1 (WCAG relative luminance ratio) against the colour it is drawn on.
- `gui.theme` values `"System"` (default), `"Light"`, `"Dark"`; a missing key or an unknown value gives System. Stored settings are never rewritten: only missing keys get defaults.
- "Dark map in dark mode": Rust-only check box on Options → Map, default on.
- Transport Dark: `https://tile.thunderforest.com/transport-dark/{z}/{x}/{y}.png?apikey={apikey}`, max zoom 22, attribution "Maps © Thunderforest, Data © OpenStreetMap contributors", attribution URL `https://www.thunderforest.com/`. No GMap `DbId`: never in the tile store, the map preloader or "Download data for the area".
- Key order: the user's key (Options → Map) first, else the built-in key from the build env var `AIRSCOUT_THUNDERFOREST_KEY` read with `option_env!`. The built-in key is used only for Transport Dark (never OCM Landscape, preloader, area download), never shown in Options, written to `settings.toml`, logged, put in `Debug` output or in the repository.
- Fallback: HTTP 401, 403 or 429, or a non-image body, from the key check → darkened tiles for the rest of the session. Network errors do not switch.
- No new crates, no `Cargo.lock` change, no `cargo update`. No `RUSTFLAGS` in any workflow (an existing test asserts it).
- Synthetic test data only (TE1ST, TE2ST, JO50AA, JO60AA, localhost). Tests never reach the real Thunderforest server.
- Frozen: golden, `upstream_commit`, `docs/gui-reference/*.json` except `*.allow.json`, `crates/airscout/assets/TERMSANDCONDITIONS`. `TERMS-AIRSCOUT-RS` is editable.
- Gates before every commit, with `CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0`: `cargo fmt --all --check`; `cargo clippy --workspace --all-targets --locked -- -D warnings`; `cargo test --workspace --locked`; `python3 -m unittest discover -s packaging/tests </dev/null`.
- Signed single commits on the task branch: `SSH_AUTH_SOCK="$HOME/Library/Containers/com.bitwarden.desktop/Data/.bitwarden-ssh-agent.sock" git commit -S`. No amend, squash or force-push. No push.
- New deviation entries continue after D-065: D-066 theme combo box, D-067 View → Theme menu, D-068 dark map check box, D-069 dark basemap and built-in key.

## Review Focus

1. Menu View → Theme changed while Options is open: OK on Options must not revert the menu's choice (the draft takes the new theme too). Test in Task 1.
2. A settings file with `theme = "Blue"` must load (theme System, every other value kept), not fail the whole file. Test in Task 1.
3. Dark mode on a cache-only map or without an HTTP cache: darkened chosen tiles, never a Transport Dark layer that can only stay blank. Test in Task 5.
4. The user clears or changes their key in Options while Transport Dark is drawn: the next pass uses the built-in key or darkened tiles, and a `Refused` verdict of the old key does not stick to the new one. Test in Task 6.
5. The key never leaks: provider `Debug`, `MapProbe::url`, status texts and the check's error texts carry `{apikey}` or nothing, never the key. Test in Task 6.

---

### Task 1: Theme setting, menu and Options combo

**Files:**
- Modify: `crates/as-settings/src/gui.rs` (enum `Theme`, field `theme`, field `map_dark`)
- Modify: `crates/airscout/src/app/shell.rs` (apply theme in `AirScoutApp::frame` and `RootApp`)
- Modify: `crates/airscout/src/ui/mod.rs` (`menu_bar`: View → Theme)
- Modify: `crates/airscout/src/app/mod.rs` (`AppState::set_theme`)
- Modify: `crates/airscout/src/ui/options/general.rs` (Appearance combo), `docs/gui-reference/OptionsDlg.allow.json` (or the allow file the fidelity test names for it)
- Modify: `docs/gui-deviations.md` (D-066, D-067), `docs/desktop.md`
- Test: `crates/as-settings/tests/` (existing settings test file), `crates/airscout/tests/gui_optionsdlg.rs`, `crates/airscout/tests/gui_mapdlg.rs`

**Interfaces:**
- Produces: `as_settings::Theme { System, Light, Dark }` (`Default` = System, serde as `"System"`/`"Light"`/`"Dark"`, unknown string → System); `GuiSettings::theme: Theme`; `GuiSettings::map_dark: bool` (default `true`, serde key `map_dark`; the check box comes in Task 5); `airscout::app::shell::theme_preference(t: Theme) -> egui::ThemePreference`; `AppState::set_theme(&mut self, t: Theme)` (sets stored settings and an open Options draft, saves to `settings_path` if set).

- [ ] **Step 1: Write the failing tests**

```rust
// as-settings
#[test]
fn theme_defaults_to_system_and_keeps_stored_values() {
    let s: Settings = toml::from_str("[gui]\n").unwrap();
    assert_eq!(s.gui.theme, Theme::System);
    assert!(s.gui.map_dark);
    let s: Settings = toml::from_str("[gui]\ntheme = \"Dark\"\nmap_dark = false\n").unwrap();
    assert_eq!(s.gui.theme, Theme::Dark);
    assert!(!s.gui.map_dark);
}
#[test]
fn unknown_theme_falls_back_to_system_and_keeps_the_rest() {
    let s: Settings = toml::from_str("[gui]\ntheme = \"Blue\"\nmap_provider = \"OpenTopoMap\"\n").unwrap();
    assert_eq!(s.gui.theme, Theme::System);
    assert_eq!(s.gui.map_provider, "OpenTopoMap");
}
```

```rust
// gui_mapdlg.rs (shell harness)
#[test] fn theme_setting_sets_the_egui_theme()          // Light → !ctx.style().visuals.dark_mode; Dark → dark_mode
#[test] fn view_theme_menu_applies_and_saves_at_once()  // click View, Theme, "Light": settings.gui.theme == Light, file on disk has theme = "Light", visuals light next pass
// gui_optionsdlg.rs
#[test] fn appearance_combo_applies_on_ok()             // pick Dark, Cancel → unchanged; pick Dark, OK → Dark
#[test] fn menu_theme_while_options_open_survives_ok()  // open Options, state.set_theme(Light), OK → Light
```

- [ ] **Step 2: Run to verify they fail**

Run: `cargo test -p as-settings --locked theme && cargo test -p airscout --locked --test gui_mapdlg theme && cargo test -p airscout --locked --test gui_optionsdlg theme`
Expected: compile errors (`Theme`, `theme`, `set_theme` missing).

- [ ] **Step 3: Implement**

`Theme` deserializes through a string with a fallback (custom `Deserialize` or `#[serde(other)]`-style), so one bad value never fails the file. Apply with `ctx.set_theme(theme_preference(..))` only when it differs from the last applied value (keep it in the app struct). Menu: `ui.menu_button("View", ..)` with a `menu_button("Theme", ..)` of three `radio_value`s after "File". Options → General: an "Appearance" combo (System/Light/Dark) after the original controls of its group, traced so the fidelity test sees it; add its allow entry naming D-066. Deviation texts: D-066 combo, D-067 menu (extends D-002). `docs/desktop.md`: a short "Theme" paragraph.

- [ ] **Step 4: Run the tests and all gates**

Expected: PASS, gates green.

- [ ] **Step 5: Commit** `feat(gui): add the System, Light and Dark theme setting`

---

### Task 2: Palette module, contrast check, main window colours

**Files:**
- Create: `crates/airscout/src/ui/palette.rs` (register in `ui/mod.rs`)
- Create: `crates/airscout/tests/gui_ref/contrast.rs` (register in `gui_ref/mod.rs`)
- Modify: the hard-coded UI colours of `crates/airscout/src/ui/{control,status,profile,analysis,spectrum,multi,planes,station_map}.rs`, `crates/airscout/src/ui/map.rs` (UI boxes only), `crates/airscout/src/ui/forms/widgets.rs`
- Test: `crates/airscout/src/ui/palette.rs` (unit tests), new `crates/airscout/tests/gui_theme.rs`

**Interfaces:**
- Produces:
  - `pub struct Pair { pub light: Color32, pub dark: Color32 }`, `impl Pair { pub const fn get(&self, dark: bool) -> Color32; pub fn of(&self, ui: &egui::Ui) -> Color32 /* ui.visuals().dark_mode */ }`
  - named `pub const` pairs, one per semantic role (e.g. `FIELD_BG`, `FIELD_TEXT`, `VALID_BG`, `INVALID_BG`, `UTC_BG`, `NOTE_BG`, `LED_OK`, …); the builder names them by role, one pair per role, reused across windows.
  - `pub const ALL: &[(&str, Pair)]` (every pair) and `pub const TEXT_ON: &[(&str, Pair, Pair)]` (text pair, background pair).
  - `pub fn contrast_ratio(a: Color32, b: Color32) -> f32` (WCAG 2 relative luminance, sRGB).
  - test helper `gui_ref::contrast::low_contrast(output: &egui::FullOutput, base: Color32) -> Vec<LowText>` with `pub struct LowText { pub text: String, pub fg: Color32, pub bg: Color32, pub ratio: f32 }`.

- [ ] **Step 1: Write the failing tests**

```rust
// palette.rs
#[test] fn contrast_ratio_matches_wcag() {
    assert!((contrast_ratio(Color32::BLACK, Color32::WHITE) - 21.0).abs() < 0.01);
    assert!((contrast_ratio(Color32::WHITE, Color32::WHITE) - 1.0).abs() < 0.01);
}
#[test] fn light_values_are_the_replaced_colours() // table: (pair name, original Color32 from the replaced line) for every entry of ALL
#[test] fn dark_text_pairs_reach_4_5() { for (n, fg, bg) in TEXT_ON { assert!(contrast_ratio(fg.dark, bg.dark) >= 4.5, "{n}"); } }
```

```rust
// gui_theme.rs
#[test] fn main_window_text_is_readable_in_dark_mode()  // shell with theme Dark, stations TE1ST/JO50AA, TE2ST/JO60AA set; settle; low_contrast(output, panel_fill) is empty
#[test] fn main_window_keeps_its_designer_layout_in_light_mode() // theme Light; assert_window("MapDlg", &trace) as the existing main-window fidelity test does
```

- [ ] **Step 2: Run to verify they fail**

Run: `cargo test -p airscout --locked palette && cargo test -p airscout --locked --test gui_theme`
Expected: compile errors (module missing).

- [ ] **Step 3: Implement**

`low_contrast` walks `output.shapes` in paint order (flattening `Shape::Vec`); for each `Shape::Text` the text colour is `override_text_color`, else the section colour, `Color32::PLACEHOLDER` resolved to `fallback_color`; the background is the last earlier filled `Shape::Rect` whose rect contains the galley centre, alpha-blended over `base`; a text whose last earlier container is a textured `Shape::Mesh` (map tiles, images) is skipped. Replace every hard-coded UI colour in the listed files by a palette pair; colours drawn over the map tiles (tracks, planes, markers, area rectangle, coverage) and `crate::style::rgb` stay as they are. Dark values: neutral surfaces from egui's dark `Visuals` (`extreme_bg_color`, `text_color()`), signal colours darker and less saturated with light text (the mockup values are a starting point: valid `#244a24`/`#c9f2c9`, invalid `#5a2020`/`#ffd0d0`, UTC `#6e2f24`/`#ffd8cc`, note `#3d3820`/`#f2ebc6`, field `#0e0e0e`/`#e6e6e6`).

- [ ] **Step 4: Run the tests and all gates** — Expected: PASS, gates green, existing GUI tests unchanged.

- [ ] **Step 5: Commit** `feat(gui): add the light and dark palette and theme the main window`

---

### Task 3: Options colours

**Files:**
- Modify: hard-coded colours in `crates/airscout/src/ui/options/{coverage,network,fields,map,info,stations,database,cat}.rs`
- Modify: `crates/airscout/src/ui/palette.rs` (new pairs only where no existing role fits; extend `ALL`, `TEXT_ON` and the light-value table)
- Test: `crates/airscout/tests/gui_theme.rs`

**Interfaces:**
- Consumes: `palette::Pair`, `palette::ALL`, `TEXT_ON`, `gui_ref::contrast::low_contrast` (Task 2); `Shell::open_options(tab)`.

- [ ] **Step 1: Write the failing test**

```rust
#[test] fn every_options_page_is_readable_in_dark_mode()   // for each OptionsTab: shell theme Dark, open_options(tab), settle, low_contrast empty (message names tab and text)
#[test] fn every_options_page_keeps_its_layout_in_light_mode() // same pages, theme Light, the page's existing fidelity assertion
```

- [ ] **Step 2: Run to verify it fails** — `cargo test -p airscout --locked --test gui_theme options` — Expected: FAIL listing the low-contrast texts (e.g. white field backgrounds with dark-mode text).

- [ ] **Step 3: Replace the colours by palette pairs.**

- [ ] **Step 4: Run the tests and all gates** — Expected: PASS.

- [ ] **Step 5: Commit** `feat(gui): theme the Options pages`

---

### Task 4: Dialog and wizard colours

**Files:**
- Modify: hard-coded colours in `crates/airscout/src/ui/dialogs/*.rs` and `crates/airscout/src/ui/dialogs/wizard/{user,frame,coverage}.rs`
- Modify: `crates/airscout/src/ui/palette.rs` (as in Task 3)
- Modify: `crates/airscout/tests/gui_ref/adapters.rs` (theme parameter for the observations), `crates/airscout/tests/gui_dialogs.rs`, `crates/airscout/tests/gui_firstrunwizard.rs`

**Interfaces:**
- Consumes: Task 2 palette and `low_contrast`.
- Produces: `adapters::observe_in(adapter: Adapter, size: Vec2, ppp: f32, theme: egui::Theme) -> (DialogObservation, egui::FullOutput)` or an equivalent theme seam; existing `Adapter` calls keep their behaviour.

- [ ] **Step 1: Write the failing tests**

```rust
#[test] fn every_dialog_is_readable_in_dark_mode()          // all 18 DIALOGS at 1366×768 1×, Dark: low_contrast empty
#[test] fn every_wizard_page_is_readable_in_dark_mode()     // every wizard page, Dark
#[test] fn every_dialog_keeps_its_layout_in_light_mode()    // all DIALOGS, Light: assert_window as today
```

- [ ] **Step 2: Run to verify they fail** — Expected: FAIL with the low-contrast list.

- [ ] **Step 3: Replace the colours by palette pairs.**

- [ ] **Step 4: Run the tests and all gates** — Expected: PASS.

- [ ] **Step 5: Commit** `feat(gui): theme the dialogs and the first-run wizard`

---

### Task 5: Dark basemap (darkened tiles, Transport Dark, check box)

**Files:**
- Modify: `crates/airscout/src/tiles.rs`
- Modify: `crates/airscout/src/ui/map.rs` (`MapView` layer choice), `crates/airscout/src/app/mod.rs` (`sync_tile_policy` mirrors `map_dark` and the user key)
- Modify: `crates/airscout/src/ui/options/map.rs` (check box "Dark map in dark mode"), the Options allow file
- Modify: `docs/gui-deviations.md` (D-068, D-069 first part), `docs/desktop.md`
- Test: `crates/airscout/src/tiles.rs` (unit), `crates/airscout/tests/tiles.rs`, `crates/airscout/tests/gui_theme.rs`

**Interfaces:**
- Consumes: `GuiSettings::map_dark` (Task 1).
- Produces:
  - `pub const TRANSPORT_DARK_NAME: &str = "Transport Dark"`; `pub fn transport_dark(key: &Secret) -> TileProvider` (values from Global Constraints).
  - `pub fn darken_rgb(p: [u8; 3]) -> [u8; 3]` (invert, hue back by 180°, brightness ×0.92, contrast ×0.88, saturation ×0.7, the mockup's filter); `pub fn darken_image(encoded: &[u8]) -> Option<Vec<u8>>` (decode with `image`, map pixels, re-encode PNG; `None` if not decodable).
  - `pub struct Darkened<F: TiledSource>` wrapping any source; `Ready(Encoded)` tiles are darkened once and memoised per `TileId` (cap like `MEMO_CAP`); `Loading`/`Missing` pass through.
  - `#[derive(Clone, Debug, PartialEq, Eq)] pub struct Basemap { pub provider: TileProvider, pub darkened: bool }`.
  - `TilePolicy::set_dark_map(&self, on: bool)`, `TilePolicy::set_dark_key(&self, key: Option<Secret>)` (the key in effect; Task 6 adds the built-in fallback), `TilePolicy::basemap(&self, chosen: TileProvider, dark_ui: bool) -> Basemap`.
  - `MapTiles::layer(&self, b: &Basemap, ctx)`; `MapLayer` keyed by `(Basemap, bool)`; `MapProbe` gains `pub darkened: bool`.

Rules of `basemap`: light UI or `map_dark` off → chosen, not darkened. Dark UI and `map_dark` on: Transport Dark when a key is in effect and the policy may download (Task 6 adds "and the key is not refused/unchecked"); else chosen, darkened. Cache-only `MapTiles` (no policy) in dark UI: chosen, darkened.

- [ ] **Step 1: Write the failing tests**

```rust
#[test] fn darken_rgb_turns_white_dark_and_keeps_hue() { assert!(luma(darken_rgb([255,255,255])) < 40); /* blue water stays bluish: b > r for darken_rgb([170,211,223]) */ }
#[test] fn darken_image_round_trips_a_png()        // 2×2 PNG in, decodable PNG out, same size, darker
#[test] fn darken_image_rejects_non_images()       // b"{\"error\":1}" → None
#[test] fn darkened_source_darkens_ready_tiles_and_passes_missing()
#[test] fn basemap_rules()                         // table over (dark_ui, map_dark, key, may_download) → expected Basemap
#[test] fn transport_dark_is_never_in_the_store()   // as_maps::db_id(TRANSPORT_DARK_NAME) == None
// gui_theme.rs
#[test] fn dark_maps_probe_transport_dark_with_a_key()     // Dark, map_dark on, user key "TE1STKEY", tile_policy with http cache (tile_server()): every map probe url == transport-dark template, darkened false
#[test] fn dark_maps_probe_darkened_tiles_without_a_key()  // probe url == chosen provider, darkened true
#[test] fn light_or_box_off_probes_the_chosen_tiles()      // darkened false, chosen url
#[test] fn cache_only_dark_maps_are_darkened()             // shell without http cache, Dark, key set: darkened true, chosen url
#[test] fn dark_map_check_box_applies_on_ok()
```

- [ ] **Step 2: Run to verify they fail** — `cargo test -p airscout --locked tiles && cargo test -p airscout --locked --test gui_theme map` — Expected: compile errors.

- [ ] **Step 3: Implement** per the interfaces. The main and Spectrum `MapView` and every `MapLayer` take their layer from `basemap`, with `dark_ui = ui.visuals().dark_mode`. The map preloader and area download keep using the chosen provider only (no change, assert it in an existing preloader/area test). The credit shows the drawn provider's attribution. Deviation D-068 (check box) and D-069 (dark basemap); `docs/desktop.md` "Dark map" paragraph.

- [ ] **Step 4: Run the tests and all gates** — Expected: PASS.

- [ ] **Step 5: Commit** `feat(map): draw a dark basemap in dark mode`

---

### Task 6: Built-in key, key check and fallback, release wiring, terms

**Files:**
- Modify: `crates/airscout/src/tiles.rs`, `crates/airscout/src/services.rs` (`ServiceEvent`), `crates/airscout/src/app/services_trait.rs`, `crates/airscout/src/app/services_api.rs`, `crates/airscout/src/app/mod.rs`
- Modify: `.github/workflows/release.yml` (both build steps), `Cross.toml`
- Modify: `crates/airscout/assets/TERMS-AIRSCOUT-RS`, `docs/gui-deviations.md` (D-069 key part), `docs/desktop.md`, `docs/packaging.md`
- Test: `crates/airscout/src/tiles.rs` (unit), `crates/airscout/tests/gui_theme.rs`, `packaging/tests/test_release_workflow.py` (or the existing workflow test file)

**Interfaces:**
- Consumes: Task 5 `TilePolicy::basemap`, `transport_dark`.
- Produces:
  - `pub fn builtin_key() -> Option<Secret>`: `option_env!("AIRSCOUT_THUNDERFOREST_KEY")`, trimmed, `None` if empty.
  - `TilePolicy::set_builtin_key(&self, key: Option<Secret>)` (`#[doc(hidden)]` test seam; the app sets `builtin_key()` at start).
  - `#[derive(Clone, Copy, Debug, PartialEq, Eq)] pub enum DarkTilesCheck { Ok, Refused, Failed }`; `pub fn classify_dark_check(status: u16, content_type: Option<&str>) -> DarkTilesCheck` (2xx + `image/*` → Ok; 401, 403, 429 → Refused; 2xx non-image → Refused; anything else → Failed).
  - `Services::check_dark_tiles(&mut self, provider: TileProvider)` (default no-op); `ServiceEvent::DarkTilesChecked { key_id: u64, result: DarkTilesCheck }`.
  - `TilePolicy` key state per key in effect (identified by a `key_id` that changes whenever the key in effect changes): `Unchecked` → request a check (z 0/0/0 of Transport Dark, one at a time); `Ok` → Transport Dark, re-check after 30 min; `Refused` → darkened for the rest of the session; `Failed` → stays `Unchecked`, retry after 5 min. Results for an old `key_id` are dropped. `basemap` draws Transport Dark only in `Ok`.

- [ ] **Step 1: Write the failing tests**

```rust
#[test] fn classify_dark_check_table() // (200,"image/png")→Ok, (401,json)→Refused, (403,_)→Refused, (429,_)→Refused, (200,"application/json")→Refused, (500,_)→Failed, (0,None)→Failed
#[test] fn user_key_wins_over_builtin_and_builtin_only_for_transport_dark() // set_builtin_key(Some("BUILTIN")), no user key: basemap provider is transport-dark with api_key BUILTIN; providers(&user_key) never contains OCM Landscape from the built-in key
#[test] fn refused_key_falls_back_to_darkened_for_the_session()
#[test] fn new_key_resets_a_refused_verdict()          // Review Focus 4
#[test] fn stale_check_results_are_dropped()
#[test] fn key_never_appears_in_debug_probes_or_errors() // Review Focus 5: format!("{:?}", provider), probe.url, Failed error text do not contain "TE1STKEY"
// gui_theme.rs
#[test] fn dark_mode_requests_one_key_check_and_draws_darkened_until_ok() // CountingServices records check_dark_tiles once; probes darkened; answer Ok → probes transport-dark
#[test] fn no_key_check_in_light_mode_or_with_the_box_off()
```

```python
def test_release_build_passes_the_thunderforest_key(self):
    # both "Build release binaries" and "Cross-build release binaries" steps have
    # env AIRSCOUT_THUNDERFOREST_KEY: ${{ secrets.THUNDERFOREST_API_KEY }}
def test_cross_passes_the_key_into_the_container(self):
    # Cross.toml [build.env] passthrough contains "AIRSCOUT_THUNDERFOREST_KEY"
```

- [ ] **Step 2: Run to verify they fail** — `cargo test -p airscout --locked dark && python3 -m unittest discover -s packaging/tests </dev/null` — Expected: compile errors / assertion failures.

- [ ] **Step 3: Implement.** The real check uses the app's blocking reqwest client with `as_net::user_agent()` on a worker thread, as `check_news` does; it builds the URL with `tile_url` and never formats the URL into an error (error texts name only "Thunderforest key check" and the status). `CountingServices` in `tests/gui_ref/shell.rs` records `check_dark_tiles` as a network call. Workflow: add the env var to the two build steps only; `Cross.toml` `[build.env] passthrough`. `TERMS-AIRSCOUT-RS` Maps bullet: dark mode loads Transport Dark tiles from tile.thunderforest.com with the user's key or, without one, with a key of HamRadioOnline built into release builds, plus one key check request at the start and every 30 minutes while a dark map is shown. `docs/packaging.md`: the secret; every channel packaged from the release build (macOS, Windows MSI/ZIP, Linux archives, AppImage, Flatpak, container, AUR `-bin`, Homebrew, winget) carries the key; builds from source (AUR source and `-git` packages, local and fork builds) have none and use darkened tiles.

- [ ] **Step 4: Run the tests and all gates** — Expected: PASS.

- [ ] **Step 5: Commit** `feat(map): use the built-in Thunderforest key for the dark map with a fallback`
