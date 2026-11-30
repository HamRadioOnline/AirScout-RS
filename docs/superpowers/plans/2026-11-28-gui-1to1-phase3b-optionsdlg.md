# GUI 1:1 — Phase 3B (OptionsDlg, second half) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Port the remaining OptionsDlg pages (Database with the Map Data row, the five elevation pages, Path, Alarm, Network, Spectrum, Track, CAT, Watchlist, Misc. and Info) with working controls, and extend the fidelity gate to the whole window.

**Architecture:** Each page is rebuilt on `ui::forms` at its Designer rects, reusing the Options draft, the frame and the field helpers that Phase 3A built. Missing logic follows the C# handlers through to the existing workers (elevation updater, track worker, CAT worker, jobs). Task 1 replaces the interim combined Elevation page with the five Designer pages and adds the Misc. header, so every task after it is gated against a growing list of finished page bodies; Task 11 removes the projection and compares the whole window.

**Tech Stack:** Rust, egui/eframe 0.37, egui_kittest 0.37, walkers 0.66, serial2 0.2, SQLite and TOML through existing dependencies.

**Spec:** `docs/superpowers/specs/2026-11-26-gui-1to1-design.md`. Phase split: `docs/superpowers/plans/2026-11-26-gui-1to1-windows-outline.md`. Model and frame: `docs/superpowers/plans/2026-11-27-gui-1to1-phase3a-optionsdlg.md`.

## Global Constraints

- egui/eframe as today; no new crates, no new dependency edges or features. `Cargo.lock` stays exactly as merged on `main` (it already holds the one `image` line the owner approved for Phase 3A Task 9); never edit it, never `cargo update`. `serial2` is already a direct dependency of `crates/airscout`.
- `tests/golden/*.json`, `upstream_commit` and `docs/gui-reference/*.json` stay unchanged, except `docs/gui-reference/OptionsDlg.allow.json`.
- Upstream pinned at `91b02cb7f4210f3cf1e2cb7c3666ce29b65e69c5` (`tools/fetch-upstream.sh`). C# paths below are relative to `target/upstream/AirScout`.
- GPL-3.0-only. Texts copied from upstream Designer files are GPL like the rest; NOTICE stays accurate.
- Designer `Font` is ignored; egui default font. Control sizes may grow to fit the egui text, never shrink below the Designer size; relative arrangement stays.
- Windows are resizable. Below the scaled Designer size, containers scroll instead of clipping. Target: main window and Options fully usable at 1366×768.
- Designer strings are English; `\r\n` is normalised to `\n` before comparison. Strip mnemonics, retain deliberate literal ampersands, and record runtime text exceptions per control.
- Rust-only controls go after the original controls in the nearest container. Record each difference with an owner approval date. Use the recommended decision paths for planning and tests, and obtain approval before shipping a new difference or marking its row resolved.
- No disabled shells, no no-op buttons. Genuine capability or lifecycle guards continue to apply.
- Windows that belong to features we deliberately do not port (getkey.php, session keys, register, upload, plugin download, U4 token print #342). Their menu entries and buttons stay absent.
- Network features stay off by default and use `as_net::user_agent()`. Bulk downloads only on explicit user action. No call sign, position or email in requests or metadata. No credentials in logs, Debug output, errors or status. Opening a link in the system browser happens only on an explicit click.
- Synthetic test data only. Use TE1ST, TE2ST, JO50AA, JO60AA and localhost for station/network fixtures. No personal data or upstream LAN defaults.
- Preserve stage-6 prediction, feed, database and network semantics, including #155 worker/maintenance sequencing and #115 history-mode lifecycle. Add behavior only for the named gaps. Keep existing test scenarios and update label lookups when their controls move.
- A stored setting is never rewritten by a widget the user did not edit: every number field uses the C# range for edits and `clamp_existing_to_range(false)` (owner 2026-11-28: "Options fields get the C# ranges, stored values never clamped"). New settings fields are additive and `#[serde(default)]`; none is added to `web_settings_json.rs` (`tests/web_api.rs` asserts exactly 45 keys).
- No screenshots committed. Review transient local renders for every 3B page at 1366×768, 900×600 and 2× pixels-per-point.
- Cargo invocations use `CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0` and `--locked` wherever supported. In each task, export these three variables before the first Cargo command. `cargo fmt --all --check` does not accept `--locked`.
- Per-task gates are `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings` and `cargo test --workspace --locked`. Final gates also include hamlib clippy, Linux and windows-gnu Docker gates, and green hosted CI. Sign task commits with `git commit -S`.

## Review Focus

1. Opening a page with an out-of-range stored value (alarm distance 20 000 km, SpecLab F1 20 000 Hz with F2 25 000 Hz so the F1 ≤ F2 check passes, track offset 5000 s, watchlist max 200 000, update period 200 000 min, a band K-factor of 12) and pressing OK leaves the stored value unchanged. Each value lies outside both the C# range and today's Rust range, so its test fails before the page task. Today's `fields::num` uses a plain `DragValue`, which clamps on display — Task 1 (helper test) and each page task (one stored-value test per page).
2. Entering any elevation page, Info, Misc. or Network makes zero network requests; the coverage catalogue loads only on click, leaving the page cancels it, and a late reply for another model is dropped — Task 2.
3. Opening a directory whose path contains spaces or does not exist neither runs a shell nor hangs: the path is passed as one argument, a missing directory gives a status message — Task 4.
4. A callsign import file that is malformed, huge or not UTF-8 does not freeze the UI, leaves the station DB unchanged when nothing parses, and reports inserted and skipped counts — Task 5.
5. A Path CSV export with an invalid DX call or position, or missing elevation tiles, writes no file, changes neither the station DB nor the settings, and says why in the status strip — Task 6.

---

## Scope and file structure

Join the gap inventory to the Designer by control name and walk the parent chain (as 3A did). Phase 3B owns **59 missing rows and 1 not-ported row**:

| Page | rows | ok | missing | not ported |
|---|---|---|---|---|
| Database (incl. Map Data row, Import) | 85 | 68 | 17 | 0 |
| GLOBE | 9 | 4 | 5 | 0 |
| SRTM3 | 9 | 4 | 5 | 0 |
| SRTM1 | 9 | 4 | 5 | 0 |
| ASTER3 | 8 | 4 | 4 | 0 |
| ASTER1 | 8 | 4 | 4 | 0 |
| Path | 11 | 7 | 4 | 0 |
| Alarm | 10 | 10 | 0 | 0 |
| Network | 13 | 13 | 0 | 0 |
| Spectrum | 17 | 17 | 0 | 0 |
| Track | 73 | 70 | 3 | 0 |
| CAT | 28 | 26 | 2 | 0 |
| Watchlist | 9 | 8 | 1 | 0 |
| Misc. | 10 | 0 | 9 | 1 (`btn_Options_Open_PluginDirectory`) |
| Info | 20 | 20 | 0 | 0 |

The Map page keeps its two deliberate omissions (`groupBox39` D-021, `btn_Options_SelectFont` D-024). An `ok` row says only that logic exists: every 3B page today is a plain egui grid, not the Designer layout, so every page is rebuilt even where it has no missing row. Child-dialog fidelity (ElevationCopyrightDlg, DatabaseMaintenanceDlg, WatchlistDlg, LicenseDlg, DeleteSingleStationDlg) stays in Phase 5; 3B only opens them.

- `crates/airscout/src/ui/options/mod.rs` owns the frame, tab list, page enter/leave hooks and child actions. One file per page: `database.rs`, `elevation.rs` (all five model pages, one function parameterised by model), `coverage.rs` (the inline Info-group map), `path.rs`, `alarm.rs`, `network.rs`, `speclab.rs`, `track.rs`, `cat.rs`, `watchlist.rs`, new `misc.rs`, `info.rs`. `fields.rs` owns the number/text helpers and validation.
- New `crates/airscout/src/open_dir.rs` owns opening a directory in the platform file manager (Decision 3). New `crates/as-stations/src/txt_import.rs` owns the old-format callsign TXT parser. `crates/airscout/src/exports.rs` gains the Path CSV writer.
- `crates/as-settings/src/{lib,cat,gui}.rs` own the additive settings. `crates/as-elevation/src/updater.rs`, `crates/airscout/src/track_service.rs` and `crates/as-cat/src/*` consume them.
- `crates/airscout/tests/gui_optionsdlg.rs` drives the real dialog and owns the fidelity gate; the exceptions live in `docs/gui-reference/OptionsDlg.allow.json` with `D-NNN` entries in `docs/gui-deviations.md`.

### Task 1 — Nineteen tabs, page hooks, field helpers, scoped gate

**Files**

- Modify `crates/airscout/src/ui/options/{mod,elevation,fields,speclab,general}.rs`, `crates/airscout/src/ui/forms/widgets.rs`, `crates/airscout/tests/{gui_optionsdlg,maintenance_ui,coverage_ui,ui_options}.rs`.
- Create `crates/airscout/src/ui/options/misc.rs`.

**Interfaces**

- `OptionsTab` loses `Elevation` and gains `Globe`, `Srtm3`, `Srtm1`, `Aster3`, `Aster1`, `Misc`. `OptionsTab::ALL: [(OptionsTab, &str, &str); 19]` in Designer order: General, Database, Stations, Map, GLOBE (`tab_Options_GLOBE`), SRTM3, SRTM1, ASTER3, ASTER1 (`tba_Option_ASTER1`, caption "ASTER1"), Path, Planes, Alarm, Network, Spectrum (`tab_Options_SpecLab`), Track, CAT, Watchlist, Misc. (`tab_Options_Misc`, caption "Misc."), Info. Add `pub fn all() -> impl Iterator<Item = OptionsTab>` (Designer order, for the tests), `pub fn model(self) -> Option<ElevationModel>` and `pub fn for_model(m: ElevationModel) -> OptionsTab`.
- Replace `note_general_entry` and the duplicated General-entry check in `try_select_tab`/`show` (3A minor) with `fn page_left(&mut self, tab: OptionsTab)` and `fn page_entered(&mut self, tab: OptionsTab)`. Both take `&mut self`, so they cannot run inside the tab-control closures while `show` holds the destructured borrows of `self`. Therefore:
  - Add `pub fn tab_control_deferred(ui: &mut egui::Ui, name: &str, rect: Rect, pages: &[(&str, &str)], selected: usize, body: impl FnOnce(&mut egui::Ui, usize)) -> Option<usize>` to `ui/forms/widgets.rs`. It draws the strip and the body of page `selected` exactly like `tab_control_with_guard` (same trace scopes `[.., name, page_name]`), never changes the selection, and returns the index of a clicked tab other than `selected`. `tab_control_with_guard` and its other callers stay unchanged.
  - `OptionsDlg::show` uses `tab_control_deferred`. After the call, outside the destructuring, a returned index runs `self.try_select_tab(OptionsTab::ALL[i].0)` and `ctx.request_repaint()`; the destination body draws on the next frame. `try_select_tab` is the only switch path: it computes `departing_errors()`, calls `commit_switch`, and on success calls `page_left(prev)` then `page_entered(next)`. The `commit_switch` closure in `show` and the precomputed `departing` go.
  - `departing_errors()` runs on a switch attempt, and in `show` only while `!self.tab_errors.is_empty()`, where an empty result clears `tab_errors` (fixing the input clears the status on the next frame, `refusing_guard_keeps_departing_tab` at `gui_optionsdlg.rs:452-455`). Idle frames with no refused switch do no validation work (3A minor).
  Task 2 hangs the elevation Enter/Leave onto `page_entered`/`page_left`.
- Departing validators (C# `Validating`): Network (`network::validate`, exists), Spectrum (new `speclab::validate(s: &Settings) -> Vec<String>` = `["F1 must be lesser than F2."]` when `f1 > f2`, `OptionsDlg.cs:2608-2615`), Track (`track::validate`, exists). Network and Track keep blocking OK as today; add `e.extend(speclab::validate(s));` to `fields::validate` (`fields.rs:20-42`) so Spectrum blocks OK too.
- In `fields.rs` add, next to `whole_number`: `pub(super) fn whole_number_step<N: Numeric>(ui: &mut egui::Ui, name: &str, value: &mut N, range: RangeInclusive<N>, step: f64, rect: Rect) -> egui::Response` (a `NumericUpDown` with `Increment`; `whole_number` delegates with `step = 1.0`), `pub(super) fn decimal_number(ui: &mut egui::Ui, name: &str, value: &mut f64, range: Option<RangeInclusive<f64>>, decimals: usize, rect: Rect) -> egui::Response` (a `DoubleTextBox`; `None` = C# `NaN` limits), `pub(super) fn text_field(ui: &mut egui::Ui, name: &str, value: &mut String, rect: Rect) -> egui::Response` and `pub(super) fn read_only_text(ui: &mut egui::Ui, name: &str, text: &str, rect: Rect) -> egui::Response`. All trace their `name` and never clamp an existing value. An Int32TextBox with `MinValue == MaxValue == 0` is unbounded (`whole_number` with the type's full range).
- `status_text` deduplicates identical messages across `tab_errors` and `errors` (3A Final minor: one error shown twice after a refused OK and a refused switch).
- Clamp the frame's `viewport - menu_margin` to ≥ 0 and include `2 * window_stroke.width` in the clamped size (`mod.rs:442-447`, 3A minor). Fix the two "panned or zoomed away" comments (`general.rs:90`, `mod.rs:531-533`, 3A minor).
- `elevation::show(ui, s, model) -> Option<ElevationAction>` draws, for the given model, only the `Use Elevation Model` group (`groupBox10`/`8`/`12`/`53`/`56` with `cb_Options_Elevation_<M>`) and `btn_Options_<M>_Copyright` (text `"Licence/Copyright \nInformation"`, with the Designer's space before the line break) at their rects; the existing coverage button stays below the group until Task 2. The "No elevation model enabled" warning moves into `tsl_Options_Status` (it is a status, not a control). `elevation_download`/`elevation_base_url` move to Task 4's Rust-only Database group; until then they stay on the GLOBE page after the original controls.
- `misc::show(ui, s)` draws `label143` and `groupBox35` "News Feed" with `cb_Options_NewsFeed` bound to `gui.news_feed_enabled` (default false, D-013) at their rects, so the page is not inert. Task 10 adds the rest.
- In `gui_optionsdlg.rs` replace `DEFERRED_HEADERS`, `PHASE_A_BODIES`, `INTERIM_ELEVATION` and `assert_options_phase_a` with `const PORTED_BODIES: &[&str]` (the four 3A pages; each later task appends its pages), `fn project_reference(reference: &Window) -> Window` that keeps the frame, all 19 headers and the `PORTED_BODIES` subtrees, the matching `project_trace`, `fn assert_options_scoped(trace: &[Entry])`, and `fn trace_options_pages(tabs: &[OptionsTab], size: egui::Vec2, ppp: f32) -> Vec<Entry>` (merged per-tab traces).

- [ ] **Step 1 — Write the failing tests.** `frame_and_tab_order` asserts the 19 captions in Designer order and calls `assert_options_scoped`. `elevation_pages_toggle_their_model` clicks each `Use <M> elevation data` box and asserts only that model's flag flips. `departing_validators_keep_the_page` sets `server.port == web.port` (Network), `speclab.f1 = 2000, f2 = 1000` (Spectrum) and equal track UDP ports (Track), and asserts `!dlg.try_select_tab(OptionsTab::Info)`, one status message each, and that a second refused click shows it once. `decimal_number_keeps_stored_value` and `whole_number_unbounded_keeps_stored_value` render 5000.0 into a `0.0..=1000.0` field and `i32::MAX` into an unbounded field, step a frame, and assert the values are unchanged. `misc_news_feed_toggles_setting` clicks the check box and asserts `gui.news_feed_enabled`. Update `maintenance_ui.rs:248` and `coverage_ui.rs:45` to `OptionsTab::Globe`. In `maintenance_ui.rs:250-251` (`copyright_and_license_windows`) the GLOBE page now has one button: assert `get_all_by_label("Licence/Copyright \nInformation").count() == 1` and click it. In `ui_options.rs:162-170` replace `"Elevation"` in the tab list with `"GLOBE"`, `"SRTM3"`, `"SRTM1"`, `"ASTER3"`, `"ASTER1"` and add `"Misc."`.
- [ ] **Step 2 — Run** `cargo test -p airscout --locked --test gui_optionsdlg --test maintenance_ui --test coverage_ui --test ui_options`. Expect FAIL (no such tabs or helpers).
- [ ] **Step 3 — Implement** the tab list, hooks, validators, helpers and the scoped gate as above. Every existing caller of `OptionsTab::Elevation` uses `OptionsTab::Globe`.
- [ ] **Step 4 — Run** the Step 2 command and the per-task gates. Expect PASS.
- [ ] **Step 5 — Commit** with `git commit -S -m "feat(gui): restore the nineteen Options tabs"`.

### Task 2 — Elevation pages: description, copyright and inline coverage map

**Files**

- Modify `crates/airscout/src/ui/options/{elevation,coverage,mod}.rs`, `crates/airscout/src/tiles.rs`, `crates/airscout/src/app/maintenance.rs`, `docs/gui-deviations.md`, `docs/gui-reference/OptionsDlg.allow.json`, `crates/airscout/tests/coverage_ui.rs`.
- Test `crates/airscout/tests/{gui_optionsdlg,coverage_ui}.rs`, unit tests in `tiles.rs`.

**Interfaces**

- `elevation::show` draws the full page: the use group (Task 1), the description group (`groupBox41`/`42`/`43`/`51`/`54` with `label98`/`99`, `label110`/`100`, `label112`/`111`, `label146`, `label145`), `btn_Options_<M>_Copyright` (`"Licence/Copyright \nInformation"` verbatim from `OptionsDlg.json`, including the space before `\n`, 116×64, opens the existing `ElevationCopyrightDlg` through `ElevationAction::Copyright`), and the Info group (`groupBox11`/`9`/`13`/`52`/`55`) whose body is the coverage map `gm_Options_<M>` docked Fill.
- `coverage::CoverageView` stops being a separate window: `pub(super) fn show_inline(&mut self, ui: &mut egui::Ui, rect: Rect, s: &Settings, store: Option<&Arc<TileStore>>) -> Option<CoverageAction>` with `pub(super) enum CoverageAction { Load }`. It uses `tiles::cached_tile_layer` (local tiles only, Decision 2 of 3A), draws the magenta 3 pt area rectangle, and fits the one-degree padded area on page entry (`OptionsDlg.cs:1429-1450`).
- Decision 1: `page_entered(Globe..Aster1)` fits the map and draws the area only; the catalogue job (`ViewRequest::Coverage`, unchanged: `{ model: ElevationModel, base_url: String, area: GRect }`) starts only from the Rust-only button `btn_Options_<M>_ShowCoverage` "Show coverage" (after the map inside the Info group). `page_left` pushes `ViewRequest::CancelCoverage` (`OptionsDlg.cs:1452-1461`).
- Reply routing. `MaintState::coverage_job` becomes `Option<(u64, ElevationModel)>` (job id, model); the app keeps dropping events of a superseded or cancelled job by the job id (`app/maintenance.rs:272-308`). `OptionsDlg` gains `coverage_pending: Option<ElevationModel>`, set when it pushes `Coverage` and cleared by `page_left` and by an applied reply. The signatures become `pub fn set_coverage(&mut self, model: ElevationModel, found: &[String], missing: &[String])` and `pub fn coverage_failed(&mut self, model: ElevationModel, text: &str)`. Each applies only when `coverage_pending == Some(model)` and `self.tab.model() == Some(model)`; otherwise the reply is dropped. A request id inside the dialog is not needed: the app's job id already identifies the request.
- Coverage texts (the found/missing summary, a failure) go to `tsl_Options_Status` through C# `Say`, and `page_left` clears them (`Say("")`, `OptionsDlg.cs:1421,1460`). The separate coverage window with its title and "Close" button goes; leaving the page is the cancel.
- Fold 3A minors: a unit test executes `cached_tile_layer` on a store hit and a miss (`MissingTiles`), and the `StoreFirst` SQLite-error log no longer claims tiles come from the tile server when the layer is cache-only.

- [ ] **Step 1 — Write the failing tests.** `elevation_pages_match_designer` calls `assert_subtree("OptionsDlg", tab, None, &trace)` for the five pages (with the D-NNN extra for the coverage button). `elevation_entry_is_local` enters each page with no tile store and asserts zero view requests and zero tile fetches. `coverage_starts_on_click_and_cancels_on_leave` clicks "Show coverage" on SRTM3, asserts one `Coverage { model: Srtm3, .. }`, switches to Path and asserts `CancelCoverage`. `late_coverage_for_other_model_is_dropped` opens GLOBE after SRTM3's request and feeds the SRTM3 reply, asserting no tiles drawn. `copyright_button_opens_dialog` asserts `ElevationAction::Copyright(Aster1)`. Rewrite `coverage_ui.rs:70-110` for the inline view: no `"GLOBE elevation coverage"` window and no `"Close"` button; the summary `"GLOBE: 1 tile(s) found, 2 more tile(s) available and missing."` is asserted in `tsl_Options_Status`; switching to another tab replaces both "Close" clicks and asserts the same `cancelled` ids; the late answer of the cancelled job is still dropped.
- [ ] **Step 2 — Run** `cargo test -p airscout --locked --test gui_optionsdlg --test coverage_ui` and `cargo test -p airscout --locked tiles`. Expect FAIL.
- [ ] **Step 3 — Implement.** Append the five pages to `PORTED_BODIES`. Add the deviation and allow entries for the coverage button and for the click-started catalogue. Set the 18 description/info rows in `gaps.md` to `ok <path>:<line>`.
- [ ] **Step 4 — Run** the Step 2 commands and the per-task gates. Expect PASS.
- [ ] **Step 5 — Commit** with `git commit -S -m "feat(gui): restore the Options elevation pages"`.

### Task 3 — Keep downloaded elevation tiles

**Files**

- Modify `crates/as-settings/src/lib.rs`, `crates/as-elevation/src/{updater,prepare,lib}.rs`, `crates/airscout/src/{background,maintenance,services,download_area}.rs`, `crates/airscout/src/app/maintenance.rs`, `crates/airscout/src/ui/options/elevation.rs`. `crates/as-cli/src/main.rs`, `crates/elevation-tile-gen/tests/pack.rs`, `crates/airscout/tests/common/mod.rs` and the existing `as-elevation` tests keep compiling unchanged (no existing `as-elevation` public signature changes; the one airscout-internal change is `MaintenanceJob::DownloadArea` below).
- Test `crates/as-elevation/tests/updater.rs`, `crates/airscout/tests/{gui_optionsdlg,download_area}.rs`.

**Interfaces**

- Add `Settings::elevation_keep_tiles: ElevationEnabled` (`#[serde(default)]`). `ElevationEnabled::default()` already equals the C# `Elevation_<M>_EnableCache` defaults (GLOBE true, all others false, `Settings.settings:413-421,632,658`). `cb_Options_Elevation_<M>_EnableCache` "Keep downloaded elevation tiles" binds to it.
- In `updater.rs` add `#[derive(Clone, Copy, Debug, PartialEq, Eq)] pub enum ZipCache { Ignore, Keep, Discard }` and `pub fn update_square_cached(client: &reqwest::blocking::Client, base_url: &str, model: ElevationModel, square4: &str, store: &ElevationStore, cache: ZipCache, cancel: Option<&AtomicBool>, progress: &mut dyn FnMut(UpdateProgress)) -> Result<usize, ElevationError>`. `update_square` keeps its signature and delegates with `ZipCache::Ignore` (today's in-memory path; no file is read, written or removed). The cache file is always `store.dir().join(model.dir_name()).join(format!("{SQUARE}.zip"))`; its directory is created on demand.
  - `Keep` ports `DownloadFileIfNewer` (`ElevationDatabaseUpdater.cs:74-108`) through the existing `as_net::download_if_newer(client, url, path, u64::MAX)` (`as-net/src/lib.rs:147`): it already sends `If-Modified-Since` from the local mtime, keeps the file on 304, and publishes a 200 body atomically (staging file + rename). `u64::MAX` keeps today's unlimited square size. `NetError::NotFound` maps to `ElevationError::NotFound` (sea squares, as today), every other `NetError` to `ElevationError::Http`. The tiles are then read from the cached file. If that file is not a valid zip, it is removed and downloaded once more unconditionally; a second invalid zip gives `ElevationError::Corrupt` and is removed.
  - `Discard` is the C# cache-off path: in memory as today, and after a successful store an existing cache file is removed.
  - No new crate edge: `as-net` is already a dependency of `as-elevation`; `httpdate` stays behind `as-net`.
- `prepare.rs`: `prepare_area` and `download_area` keep their signatures and delegate with `ZipCache::Ignore` (as-cli, tests). Add `pub fn prepare_area_cached(.., cache: ZipCache, ..)` and `pub fn download_area_cached(.., cache: ZipCache, ..)` with the same parameters plus `cache` before `progress`; `scan_area` passes it to `update_square_cached`.
- Callers: `services.rs:689`, `background.rs:358` and `download_area.rs:165` (wired from `app/maintenance.rs:177-214`) call the `_cached` variants with `ZipCache::Keep` when `elevation_keep_tiles` is set for the model, else `ZipCache::Discard`. For the area download add `keep_tiles: ElevationEnabled` to `MaintenanceJob::DownloadArea` (`maintenance.rs:150`) and to `download_area::run` (`download_area.rs:148`), filled from `settings.elevation_keep_tiles` in `app/maintenance.rs:203-208`; update the three struct literals in `crates/airscout/tests/download_area.rs:163,208,243`.

- [ ] **Step 1 — Write the failing tests.** In `as-elevation/tests/updater.rs` with a localhost `TcpListener`: `keep_writes_zip_and_reuses_on_304` (second call sends `If-Modified-Since`, server answers 304, tiles still stored, one body download in total); `keep_off_removes_stale_zip` (`Discard` after a successful update removes an existing cache file); `ignore_leaves_cache_file_alone` (`update_square` neither reads nor removes it); `corrupt_cached_zip_is_redownloaded` (a garbage local zip with a server answering 304 to a conditional request and 200 to an unconditional one: the file is replaced and the tiles stored). In `gui_optionsdlg.rs`, `keep_tiles_defaults_match_csharp` asserts the five defaults and that each check box flips only its model.
- [ ] **Step 2 — Run** `cargo test -p as-elevation --locked --test updater` and `cargo test -p airscout --locked --test gui_optionsdlg --test download_area`. Expect FAIL.
- [ ] **Step 3 — Implement** as above (Decision 2). Set the five `cb_Options_Elevation_<M>_EnableCache` rows to `ok`.
- [ ] **Step 4 — Run** the Step 2 commands and the per-task gates. Expect PASS.
- [ ] **Step 5 — Commit** with `git commit -S -m "feat(elevation): keep downloaded elevation tiles"`.

### Task 4 — Database page, Map Data row and opening directories

**Files**

- Modify `crates/airscout/src/ui/options/{database,mod}.rs`, `crates/airscout/src/maintenance.rs`, `crates/airscout/src/app/{dialogs,maintenance}.rs`, `crates/airscout/src/ui/dialogs/{mod,db_maintenance}.rs`, `crates/airscout/src/lib.rs`, `crates/as-maps/src/store.rs`, `docs/gui-deviations.md`, `docs/gui-reference/OptionsDlg.allow.json`.
- Create `crates/airscout/src/open_dir.rs`.
- Test `crates/airscout/tests/{gui_optionsdlg,maintenance_ui}.rs`, unit tests in `open_dir.rs` and `maintenance.rs`.

**Interfaces**

- `open_dir.rs`: `pub fn open_directory(path: &Path) -> Result<(), String>` and the testable `pub fn open_directory_with(path: &Path, spawn: &mut dyn FnMut(&OsStr, &Path) -> std::io::Result<()>) -> Result<(), String>`. The program is `open` (macOS), `explorer` (Windows) or `xdg-open` (others), started with `std::process::Command::new(program).arg(path)` and not waited for; no shell. A path that is not an existing directory returns `Err("Directory not found.")` without spawning. Tests never use the real spawner.
- `DbId` gains `MapTiles` (file `tiles::store_path(data_dir)`, title "ScoutBase Map Database (GMaps.NET)" and description from `ScoutBase.Maps/MapDatabase.cs:55-57`). It is **not** added to `DbId::all()`: `cleanup.rs:69` deletes every `all()` database. Add `pub fn options_rows() -> [DbId; 11]` in C# Info order (Stations, Aircraft, Propagation GLOBE/SRTM3/SRTM1, Elevation GLOBE/SRTM3/SRTM1/ASTER3/ASTER1, MapTiles) and `pub fn rust_only_rows() -> [DbId; 4]` (Positions, Signals, Propagation ASTER3/ASTER1). The size reader (`maintenance.rs:336`) covers both lists. `DbId::MapTiles.file_name()` is `"maptiles.gmdb"` (`tiles::store_path`).
- Map tile maintenance goes through `TileStore`, never a raw connection: add `pub fn with_conn<T>(&self, f: impl FnOnce(&Connection) -> T) -> T` to `crates/as-maps/src/store.rs` (under the existing mutex, so the connection keeps `PRAGMA foreign_keys = ON` from `TileStore::open`, `store.rs:253`, and `ON DELETE CASCADE` on `TilesData` works). `maintenance.rs::with_db` gains `DbId::MapTiles => { existing(dir, db)?; TileStore::open(&tiles::store_path(dir)).map_err(err)?.with_conn(f).map_err(err) }`. `table_description` gains `"Tiles" => "Holds map tile inoformation."` and `"TilesData" => "Holds map tile data."` (verbatim, typo included, `MapDatabase.cs:59-60`).
- `gb_Options_Database_Info`: per row the caption label, `lbl_Options_<X>_Database_FileName` (`shorten_path` of the directory; hover = full path + "\n\nClick here to open database location in Explorer window.", `OptionsDlg.cs:321-331`; click opens the directory, `:476-520`), the read-only size box (`F0`), "MB" and `btn_Options_<X>_Database_Maintenance` (`MaintAction::Maintenance`). `label104` heads the group; `lbl_Options_Database_TotalSize` shows the sum of every listed database (Decision 6). The two ASTER file-name labels have no C# click handler and stay plain labels. Decision 5 wires `btn_Options_Map_Database_Maintenance` to `Maintenance(DbId::MapTiles)`.
- `gb_Options_Database_Settings`: the three radios, `label47` + `ud_Options_Database_Update_Period` (`whole_number` 1..=6000, `Designer.cs:6415-6424`; enabled only for Periodically, `:345-348`) and `cb_Options_Background_Calculations_Enable`. `groupBox47` "Quick Maintenance Commands": the four existing buttons at their rects, still disabled while playing or a job runs (#155); the "waiting for N background workers" text moves to `tsl_Options_Status`.
- Decision 6: a Rust-only group `gb_Options_Database_Further` "Further Databases" below the Designer groups holds the four Rust-only rows (same row layout) and the `elevation_download` / `elevation_base_url` fields moved from Task 1's GLOBE page.
- `OptionsDlg` gains `pub(crate) fn take_open_dir_request(&mut self) -> Option<PathBuf>` and `pub(crate) fn set_status(&mut self, text: String)` (shown in `tsl_Options_Status`, cleared by `page_left`); `ui/dialogs/mod.rs` drains the request next to `take_maint_request` (`:50`), calls `open_directory` and reports an error in `tsl_Options_Status`. Task 10 reuses this path.

- [ ] **Step 1 — Write the failing tests.** `database_matches_designer` calls `assert_subtree` for `gb_Options_Database_Info`, `gb_Options_Database_Settings` and `groupBox47` (Task 5 adds `groupBox27` and the whole tab). `open_directory_passes_one_argument` uses `open_directory_with` on a temp dir named `a b` and asserts one call with that exact path; `open_missing_directory_spawns_nothing` asserts `Err` and zero calls. `file_name_click_requests_directory` clicks the Stations file-name label and asserts the request is the database's parent directory. `map_data_row_opens_maintenance` asserts `MaintAction::Maintenance(DbId::MapTiles)`. `cleanup_list_excludes_map_tiles` asserts `!DbId::all().contains(&DbId::MapTiles)`. `database_total_sums_all_rows` feeds sizes 1..=15 MB and asserts "120". `update_period_keeps_stored_value` stores 200 000 min (above the C# 6000 and today's 100 000) and asserts it is unchanged after OK. `map_tiles_tables_have_descriptions` asserts the two `table_description` texts. Update `maintenance_ui.rs:29` from `get_by_label_contains("Total")` to `get_by_label("total:")` (`label139`).
- [ ] **Step 2 — Run** `cargo test -p airscout --locked --test gui_optionsdlg --test maintenance_ui` and `cargo test -p airscout --locked open_dir`. Expect FAIL.
- [ ] **Step 3 — Implement** as above (Decisions 3, 5, 6). Append `tab_Options_Database` to `PORTED_BODIES` in Task 5 (after the import group exists). Set the 14 rows (nine file-name labels, `btn_Options_Map_Database_Maintenance`, `label38`, `tb_Options_Map_Database_FileSize`, `label140`, `label142`) to `ok`.
- [ ] **Step 4 — Run** the Step 2 commands and the per-task gates. Expect PASS.
- [ ] **Step 5 — Commit** with `git commit -S -m "feat(gui): restore the Options Database page"`.

### Task 5 — Callsign database import

**Files**

- Modify `crates/as-stations/src/{lib,db}.rs`, `crates/airscout/src/ui/options/{database,mod}.rs`, `crates/airscout/src/ui/dialogs/mod.rs`, `crates/airscout/src/app/{dialogs,services_trait,services_api,mod}.rs`, `crates/airscout/src/services.rs`, `crates/airscout/src/ui/options/stations.rs`, `docs/gui-deviations.md`.
- Create `crates/as-stations/src/txt_import.rs` and `crates/airscout/src/station_edits.rs`.
- Test `crates/as-stations/tests/txt_import.rs`, `crates/airscout/tests/{gui_optionsdlg,ui_stations,services}.rs`.

**Interfaces**

- `txt_import.rs`: `pub struct TxtImport { pub locations: Vec<Location>, pub skipped: usize }` and `pub fn parse_locations_txt(text: &str) -> TxtImport`, porting `StationDatabase.LocationFromTXT` (`ScoutBase.Stations/StationDatabase.cs:766-811`): split on `\n` (trim a trailing `\r`), skip empty lines and lines starting with `//`, fields `call;lat;lon;loc;_;_;last_updated` with invariant-culture numbers; `GeoSource::FromUser` when the position is precise to `loc.len() / 2` locator pairs, else `FromLoc`; `hits = 0`; `last_updated` accepts `%m/%d/%Y %H:%M:%S` (invariant `DateTime.Parse`), `%Y-%m-%d %H:%M:%S` and RFC 3339, read as UTC. Per Decision 7 a malformed line or an invalid position is counted in `skipped` and parsing continues (the C# stops at the first bad line). A line also counts as malformed when `as_stations::callsign::check(&call)` fails or `as_geo::maidenhead::check(&loc)` fails (the C# checks only `GeographicalPoint.Check`; without these checks a replacement character from a non-UTF-8 byte or a broken locator would be written to the station DB). Add `pub fn read_locations_txt(path: &Path, max_bytes: u64) -> Result<TxtImport, TxtImportError>` in the same file: it reads at most `max_bytes + 1` bytes (more is `TxtImportError::TooLarge`), decodes UTF-8 with lossy replacement (the C# `StreamReader` default) and calls `parse_locations_txt`. `TxtImportError`'s `Display` never contains the path.
- `groupBox27` "Import": `label108` and `btn_Options_Import_Callsigns` "Select File". The click opens the Decision-7 (3A) file picker listing `*.txt` in `<data_dir>/Tmp`. Add `Services::import_callsigns(&mut self, id: u64, path: PathBuf)` and `ServiceEvent::CallsignImport { id: u64, result: Result<(usize, usize), String> }` (inserted/updated, skipped) on the existing worker/event pattern: `read_locations_txt(path, 16 * 1024 * 1024)`, then one `StationDb::location_bulk_insert_or_update_if_newer` transaction, skipped entirely when `locations` is empty. Per Decision 7 the write happens at once (an action button like "Delete Single Station"), not on outer OK. Status texts: `"The callsign database was imported succuessfully.\n{n} entries were inserted/updated."` (C# copy, `OptionsDlg.cs:3294`) plus `" {k} lines were skipped."` when `k > 0`; errors are sanitized (no path).
- `OptionsDlg` wiring: the picker's Use stores the path; `pub(crate) fn take_import_request(&mut self) -> Option<PathBuf>` hands it to `ui/dialogs/mod.rs`, which calls `services.import_callsigns(id, path)` and keeps `id` as the pending import. `app/mod.rs` delivers `ServiceEvent::CallsignImport` with the pending `id` to `pub(crate) fn set_import_result(&mut self, result: &Result<(usize, usize), String>)`, which shows the status text in `tsl_Options_Status`; an event with another id is dropped. `btn_Options_Import_Callsigns` is disabled while an import is pending.
- Fold the 3A Final M4 ruling: move `Who`, `QrvEdit`, `station_key` and `details_key` from `ui/options/stations.rs` into `crates/airscout/src/station_edits.rs`, re-exported from `stations.rs`, so `services.rs`, `app/services_trait.rs` and `app/services_api.rs` no longer import from `ui::options`.

- [ ] **Step 1 — Write the failing tests.** In `as-stations/tests/txt_import.rs`: `parses_old_format` (`TE1ST;50.02;10.04;JO50AA;;;01/02/2020 10:00:00` gives FromUser, 2020-01-02T10:00:00Z), `loc_precision_sets_source` (a JO50 point not precise to six characters gives FromLoc), `bad_lines_are_skipped_not_fatal` (one bad line between two good ones gives 2 locations, 1 skipped), `comments_and_crlf`, `invalid_call_or_locator_is_skipped`, `non_utf8_line_is_skipped` (`read_locations_txt` on a file with a Latin-1 byte inside `TE1ST`: one skipped line, the other lines parsed), `oversized_file_is_rejected` (17 MiB with `max_bytes` = 16 MiB gives `TooLarge`). In `services.rs` with a temp-dir `StationDb`: `nothing_parsed_writes_nothing` (only bad lines: zero rows written, "0 entries") and `oversized_import_leaves_db_unchanged`. In `gui_optionsdlg.rs`: `import_group_matches_designer`, and with fake services `import_requests_service` (Use in the picker gives one `import_callsigns` call with that path) and `import_reports_counts` (a fake `CallsignImport` result `Ok((2, 1))` shows the C# text plus `" 1 lines were skipped."`; an event with another id changes nothing). Append `tab_Options_Database` to `PORTED_BODIES` and assert the scoped gate.
- [ ] **Step 2 — Run** `cargo test -p as-stations --locked --test txt_import` and `cargo test -p airscout --locked --test gui_optionsdlg --test ui_stations --test services`. Expect FAIL.
- [ ] **Step 3 — Implement** as above. Set `groupBox27`, `label108`, `btn_Options_Import_Callsigns` to `ok`.
- [ ] **Step 4 — Run** the Step 2 commands and the per-task gates. Expect PASS.
- [ ] **Step 5 — Commit** with `git commit -S -m "feat(gui): restore the Options callsign import"`.

### Task 6 — Path page and CSV export

**Files**

- Modify `crates/airscout/src/ui/options/{path,mod}.rs`, `crates/airscout/src/exports.rs`, `crates/airscout/src/app/{dialogs,maintenance}.rs`, `crates/airscout/src/ui/dialogs/mod.rs`, `docs/gui-deviations.md`, `docs/gui-reference/OptionsDlg.allow.json`.
- Test `crates/airscout/tests/{gui_optionsdlg,exports}.rs`.

**Interfaces**

- `groupBox1` "Path Options": `dgv_BandSettings` at [9,19] 566×336 as a grid of the bands with the C# column headers, widths and tooltips (`OptionsDlg.cs:75-97`: "Band", "K-Factor", "F1-Clearance", "Ground Clearance [m]", "Max. Distance [km]", "Max. Squint [deg]", "Max. Elevation [deg]"; Band read-only); cells use `decimal_number` with `range: None` (the C# grid has no range). `label129` + `tb_Options_Path_StepWidth` (read-only, `ElevationModel::default_step_width_m()` of the draft's effective model in `F0`, refreshed on page entry, `OptionsDlg.cs:1951-1955`), `label130` + `tb_Options_Path_MaxLength` (`decimal_number`, no range) + `label131` "km", `cb_Options_Path_BestCaseElevation`, `label147` + `btn_Options_Path_Export`. `label57` "m" stays at its rect. Rust-only `path_near_field_suppression_m` row after the originals (Decision 12).
- Export (Decision 8): `pub fn write_elevation_path_csv(w: &mut impl Write, start: GPoint, bearing_deg: f64, step_width_m: f64, elevations: &[i16]) -> io::Result<()>` (the name `write_path_csv` is taken by the 14-column Analysis export, `exports.rs:111`) porting `OptionsDlg.cs:2135-2152`: header `Distance[km];Lat[deg];Lon[deg];Elevation[m]`; for each point `i` and each `j` with `(j as f64) < step_width_m / 10.0`, `distance_km = (i as f64 + j as f64 * 10.0 / step_width_m) * step_width_m / 1000.0`, the destination point from `start` on `bearing_deg`, all with `{:.8}`, and `elevations[i]`. The job reads the **committed** settings (the C# reads `Properties.Settings.Default`, and `label147` warns about unsaved changes), resolves My and DX like `best_case.rs` without writing the station DB or settings, first checks tile coverage read-only with `as_elevation::check_area(&store, model, path_bbox, &sea_file, Some(&cancel), &mut |_| {})` (`prepare.rs:163`; no download, no DB write, no store-status change), then gets the path with `find_path` and, on a miss, `create_path_in(model, .., model.default_step_width_m(), false, Some(&cancel), Some(Coverage { complete: true, bounds: path_bbox }))` (`path.rs:173,331`; `save = false`: the export writes no database at all; the analysis export at `exports.rs:269-280` passes `true`). `find_or_create_path`'s `valid` flag is not used: it follows the in-memory `DbStatus::COMPLETE` flag, which is unset on a freshly opened store (`store.rs:95-101`). It writes the file chosen in the Decision-7 picker (default name `Path Information <MyCall> to <DXCall>.csv` with `/` → `_`, in `<data_dir>/Tmp`). Before the output file is created, the job refuses with a sanitized status and writes nothing when: the DX call fails `callsign::check` or the DX position fails `check_lat_lon` (the C# returns silently, `OptionsDlg.cs:2087-2089`); the effective model is `ElevationModel::None` ("No elevation model enabled."); the path is `None` (cancelled); or `check_area` reports the path area not complete (missing elevation tiles).

- [ ] **Step 1 — Write the failing tests.** `path_matches_designer` (`assert_subtree` plus the D-NNN extra). `step_width_follows_model` sets SRTM1, then GLOBE, then no model and asserts "15", "500" and "1000" (`ElevationModel::default_step_width_m`, `model.rs:33-40`, the stage-6 #351 halved values). In `exports.rs` tests: `path_csv_matches_csharp_loop` (on `write_elevation_path_csv`) with step width 90 and elevations `[100, 110]` asserts 18 rows, row 1 distance `0.00000000`, row 10 distance `0.09000000`, and elevation 110 from row 10 on. `export_reads_committed_settings` changes the draft DX call and asserts the file name uses the committed one. `invalid_dx_writes_nothing` asserts no file, an unchanged station DB, unchanged committed settings and one status message. `missing_tiles_writes_nothing` (an enabled model with an empty elevation store) and `no_model_writes_nothing` assert the same, plus no new elevation-path row. `export_on_fresh_store_with_tiles` opens a new `ElevationStore` holding every tile the path needs, without calling `prepare_area`, and asserts the file is written. `band_cell_keeps_stored_value` stores K-factor 12 and asserts it survives OK.
- [ ] **Step 2 — Run** `cargo test -p airscout --locked --test gui_optionsdlg --test exports`. Expect FAIL.
- [ ] **Step 3 — Implement** as above. Append `tab_Options_Path` to `PORTED_BODIES`. Set `btn_Options_Path_Export`, `label147`, `tb_Options_Path_StepWidth`, `label129` to `ok`.
- [ ] **Step 4 — Run** the Step 2 command and the per-task gates. Expect PASS.
- [ ] **Step 5 — Commit** with `git commit -S -m "feat(gui): restore the Options Path page and CSV export"`.

### Task 7 — Alarm, Network and Spectrum pages

**Files**

- Modify `crates/airscout/src/ui/options/{alarm,network,speclab,mod}.rs`, `crates/airscout/src/speclab.rs`, `docs/gui-deviations.md`, `docs/gui-reference/OptionsDlg.allow.json`.
- Test `crates/airscout/tests/gui_optionsdlg.rs`, unit tests in `speclab.rs`.

**Interfaces**

- Alarm: `groupBox21` "Activate Alarm" (`cb_Options_Alarm_Activate`), `groupBox20` "Generate Alarm" (`label56`, `tb_Options_Alarm_Distance` 0..=1000 km, `label36`), `groupBox19` "Alarm Settings" (bring to front, play sound).
- Network: `groupBox31` "Activate Server" (`cb_Options_Server_Activate`, `label3`), `groupBox24` "UDP Server Settings" (name `text_field`, port `whole_number` 0..=65535), `groupBox32` "HTTP Server Settings" (port 0..=65535), `label86` caution text. Decision 12: the Rust-only security texts, the localhost link and the HTTP server state go after `label86` in the page as one Rust-only block.
- Spectrum: `groupBox3` "Spectrum Lab Settings": `label65`, `cb_SpecLab_Enabled` "Activate Connection", URL and file name `text_field`s, F1/F2 `whole_number` 0..=10000 Hz, update interval 0..=100 s (`Designer.cs:7572-7601`). The SpecLab worker already uses `max(update_s, 1)` s at use time (`speclab.rs:55`), so a stored 0 never spins and is never rewritten; extract it as `pub fn poll_interval(update_s: u64) -> Duration` in `crates/airscout/src/speclab.rs`, called by `SpecLabService::start`, so the rule has a named, tested home (a refactor, no behaviour change).

- [ ] **Step 1 — Write the failing tests.** `alarm_network_spectrum_match_designer` (`assert_subtree` for the three pages, Network with its D-NNN extras). `stored_values_survive_ok` stores alarm 20 000 km (above the C# 1000 and today's 10 000), F1 20 000 Hz with F2 25 000 Hz (both above the C# 10 000, F1 ≤ F2 so `speclab::validate` passes) and update 0 s (below today's 1) and asserts all unchanged after OK. `speclab_zero_interval_does_not_spin` asserts `poll_interval(0) == Duration::from_secs(1)` and `poll_interval(5) == Duration::from_secs(5)`; it fails to compile before the helper exists. `network_page_makes_no_request` enters Network and asserts zero network work.
- [ ] **Step 2 — Run** `cargo test -p airscout --locked --test gui_optionsdlg` and `cargo test -p airscout --locked speclab`. Expect FAIL.
- [ ] **Step 3 — Implement** as above. Append the three pages to `PORTED_BODIES`.
- [ ] **Step 4 — Run** the Step 2 commands and the per-task gates. Expect PASS.
- [ ] **Step 5 — Commit** with `git commit -S -m "feat(gui): restore the Options Alarm, Network and Spectrum pages"`.

### Task 8 — Track page and refresh rate

**Files**

- Modify `crates/airscout/src/ui/options/{track,mod}.rs`, `crates/airscout/src/{track_service,track_outputs}.rs`, `docs/gui-deviations.md`, `docs/gui-reference/OptionsDlg.allow.json`.
- Test `crates/airscout/tests/{gui_optionsdlg,track_service,ui_options_4a,ui_options_4b,ui_options_4c}.rs`.

**Interfaces**

- `groupBox28` "Activate Tracking": `cb_Options_Track_Activate`, `label151` "Track Refresh Rate:" + `int32TextBox2` (`track.update_ms`, 100..=10000) + `label185` "ms", `label187` + `tb_Options_Track_Offset` (-30..=30) + `label186` "s". The four output groups (`gb_Options_Track_Serial`, `_UDP`, `_DDE`, `_File`) at their rects, enabled only while tracking is active (`:2682-2703`). `gb_Options_Track_DDE` is drawn on every platform and is disabled off Windows with the tooltip "DDE output is available on Windows only." (capability guard; today the group is hidden off Windows). The Rust-only `azel.dat` hint becomes the `gb_Options_Track_File` tooltip.
- `gb_Options_Doppler`: `label155`, the dial frequency `tb_Options_Track_DialFreq` as `read_only_text` of `doppler.dial_freq_hz` with the Designer tooltip (the C# box writes nothing back, `:2659-2661`), `label150` "Hz", the column captions and the yes/no table (`label152`–`label184`), and the five empty-text radios `rb_Options_Doppler_Strategy_{None,A,B,C,D}` mapped to `DopplerStrategy`. Each radio draws no text and gets `.labelled_by(id)` of its row description label (`None` → `label184`, `A` → `label156`, `B` → `label157`, `C` → `label158`, `D` → `label159`), so assistive technology and the tests address it by that text. The `STRATEGIES` combo goes. Enabled only when both CAT and tracking are active (`tab_Options_Track_Enter`, `:2620-2628`, and `cb_Options_Track_Activate_CheckedChanged`, `:2682-2703`).
- Decision 9: `track.update_ms` is the pause of the C# outer loop before it reopens its outputs (`MapDlg.cs:8313-8315`). A "failed output" is one whose open or send returned `OutputError::Failed` (uncounted; today it is closed and reconnected on the next step, `track_service.rs:99-104`). A *disabled* output (more than `MAX_ERRORS` counted errors) stays off: the C# writes `Track_*_None` into the settings (`MapDlg.cs:8204-8246`), so its outer loop never reopens it, and the app mirrors that (`app/integrations.rs:109-116`). Interfaces:
  - `TrackConfig` gains `pub update_ms: u64` from `s.track.update_ms`; use time clamps it to `100..=10_000`.
  - `TrackFanout::with_retry(outputs: Vec<Box<dyn TrackOutput>>, retry: Duration) -> Self`; `TrackFanout::new` delegates with `Duration::ZERO` (today's behaviour). Each slot gains `retry_at: Option<Instant>`.
  - `pub fn step_at(&mut self, s: &TrackStep, now: Instant) -> Vec<TrackEvent>`; `step` delegates with `Instant::now()`. On `Failed` the slot is closed and `retry_at = Some(now + retry)`. While `now < retry_at` the slot is skipped entirely (no `connect`, no `send`, no error count); from `retry_at` on it connects and sends as today.
  - `TrackService::start` passes `Duration::from_millis(cfg.update_ms.clamp(100, 10_000))` through a new `start_with_retry(make, retry, ctx)`; `start_with(make, ctx)` keeps its signature and delegates with `Duration::ZERO` (tests at `track_service.rs:568`).
  `TRACK_STEP` stays 1 s (#177 unchanged), so a retry in the thread lands on the first step at or after `retry_at`.

- [ ] **Step 1 — Write the failing tests.** `track_matches_designer` (`assert_subtree`, DDE group present on every platform). `doppler_radios_select_strategy` clicks each radio by its row label (`get_by_role_and_label(Role::RadioButton, <label text>)` for A–D; the `None` row label `label184` "None" is shared with the four output-group `None` radios, so that radio is the one of `get_all_by_role_and_label(Role::RadioButton, "None")` whose bounds lie inside `gb_Options_Doppler`) and asserts the strategy. `dial_frequency_is_read_only` asserts typing leaves `doppler.dial_freq_hz` unchanged. `track_offset_keeps_stored_value` stores 5000 s (above the C# 30 and today's 3600) and asserts unchanged after OK. In `track_service.rs` tests, with a fake output and `TrackFanout::with_retry(.., 100 ms)`: `failed_output_is_rebuilt_after_update_ms` — `step_at(t0)` gets one `Failed`; `step_at(t0 + 99 ms)` makes zero `connect`/`send` calls; `step_at(t0 + 100 ms)` makes one `connect` and one `send`. `disabled_output_stays_off` — 11 `NotConnected` steps give `Disabled`; `step_at` 10 s later makes zero calls on that output. Update existing tests: `ui_options_4b.rs:161,167` select the strategy through the radios instead of the `"Doppler strategy"` combo; `ui_options_4c.rs:95-103` becomes `dde_group_disabled_off_windows` (the HRD radio exists on every platform and is disabled off Windows); `ui_options_4c.rs:145-157` becomes `baudrate_stored_value_kept` (a stored 230 400 survives OK unchanged; typing 230400 into the field gives 115 200); `ui_options_4a.rs:137` clicks `get_by_role_and_label(Role::CheckBox, "Activate Tracking")`, because the `groupBox28` caption has the same text.
- [ ] **Step 2 — Run** `cargo test -p airscout --locked --test gui_optionsdlg --test track_service --test ui_options_4a --test ui_options_4b --test ui_options_4c`. Expect FAIL.
- [ ] **Step 3 — Implement** as above. Append `tab_Options_Track` to `PORTED_BODIES`. Set `label151`, `label185`, `int32TextBox2` to `ok`.
- [ ] **Step 4 — Run** the Step 2 command and the per-task gates. Expect PASS.
- [ ] **Step 5 — Commit** with `git commit -S -m "feat(gui): restore the Options Track page"`.

### Task 9 — CAT page and poll interval

**Files**

- Modify `crates/airscout/src/ui/options/{cat,mod}.rs`, `crates/as-settings/src/cat.rs`, `crates/as-cat/src/{config,from_settings,rig}.rs`, `docs/gui-deviations.md`, `docs/gui-reference/OptionsDlg.allow.json`. `hamlib.rs` and `worker.rs` stay unchanged.
- Test `crates/airscout/tests/{gui_optionsdlg,cat_service,ui_options_4b,ui_options_4c}.rs`, `crates/as-cat/tests/{rig,worker}.rs` (`worker.rs:548-554` builds a `CatConfig` literal and gains `poll`).

**Interfaces**

- `groupBox57` "Activate CAT Interface": `cb_Options_CAT_Activate`, `label189` + `ud_Options_CAT_Update` (100..=10000, step 100). `gb_Options_CAT_RigType`: `label199` + `cb_Options_CAT_Rig`, and the four rich-text areas (`richTextBox2`–`5`, not text-checked) carrying the Rust engine descriptions now in `rig_type` (Decision 11). `gb_Options_CAT_PortSettings`: PortName (editable combo listing `serial2::SerialPort::available_ports()` on page entry, plus the stored name), Baudrate, Databits, Parity, Stopbits, RTS, DTR with the C# item lists (`OptionsDlg.cs:2790-2850`), `label190` + `ud_Options_CAT_Poll`, `label149` + `ud_Options_CAT_Timeout`. `ud_Options_CAT_Update`, `ud_Options_CAT_Poll` and `ud_Options_CAT_Timeout` use `whole_number_step` with step 100. `gb_Options_CAT_OperatingInstructions` with `richTextBox1`. `label199` keeps its literal ampersand, "Select CAT-Engine & Rig-Type:" (`UseMnemonic = false`, `Designer.cs:5683`): it is drawn with `"Select CAT-Engine && Rig-Type:"` and gets a `text` allow entry, since the reference normaliser drops a lone `&`. Enable rules:
  - C# (`:2867-2909`): every group follows activation; `gb_Options_CAT_PortSettings` is disabled for OmniRig.
  - Capability guards on top: the serial fields (PortName, Baudrate, Databits, Parity, Stopbits, RTS, DTR) and `ud_Options_CAT_Poll` are enabled only for `[Hamlib] native library` with `hamlib_available()`. They are consumed by no other engine.
  - `ud_Options_CAT_Timeout` follows only the C# rule: it stays enabled for rigctld, which reads `cat.timeout_ms` (`from_settings.rs:74`, `config.rs:92`), in builds without the `hamlib` feature too.
- Decision 11: `cb_Options_CAT_Rig` lists `[None]`, `[OmniRig] Rig 1`..`Rig 4` (when `omnirig_available()`), `[rigctld] Hamlib rigctld (TCP)` and `[Hamlib] native library` (when `hamlib_available()`); the choice sets `cat.engine` and `cat.omnirig_rig`. The Rust-only rows (rigctld host and port, Hamlib rig model) go after the originals in a Rust-only group `gb_Options_CAT_Rust` below `gb_Options_CAT_OperatingInstructions`; as today, the rigctld host and port rows are shown only while rigctld is chosen and the Hamlib model row only while native Hamlib is chosen (`ui_options_4b.rs:114-118` keeps passing). The Serial Port Settings group is drawn in every build; its field enable states follow the rules above.
- Decision 10: add `Cat::poll_ms: u64` = 100 (`AirScout.CAT/Properties/Settings.settings:38-40`), range 100..=10000 step 100. `CatConfig` gains `pub poll: Duration`; `cat_config` fills it from `poll_ms` clamped like `update_ms`. The throttle lives in `CatRig<B: Backend>` (`rig.rs:28-85`), not in `NativeHamlib`, which is feature-gated FFI and not testable with a fake:
  - `CatRig::with_poll(backend: B, poll: Option<Duration>) -> Self`; `CatRig::new` delegates with `None`.
  - Inherent `pub fn status_at(&mut self, s: Doppler, now: Instant) -> RigStatus`; `Rig::get_status` calls it with `Instant::now()`.
  - With `Some(poll)`, `status_at` returns the cached status without touching the backend when the last read was `RigStatus::Online`, it happened less than `poll` before `now`, and `s.is_active()` equals the value of that read (an active strategy also reads the split, `rig.rs:66-75`). Every other status is never cached, so errors and disconnects are seen at once; every `set_*` call clears the cache.
  - `make_rig` (`config.rs:95`) builds `Engine::Hamlib` with `CatRig::with_poll(NativeHamlib::new(..), Some(c.poll))` (ScoutBase `PollMs`, `ScoutBase.CAT/CommWorker.cs:79`). rigctld (`rigctld_rig`, `CatRig::new`) and OmniRig ignore it.

- [ ] **Step 1 — Write the failing tests.** `cat_matches_designer` (`assert_subtree` plus the D-NNN extras; the port group is present without the `hamlib` feature). `rig_list_selects_engine` picks `[OmniRig] Rig 3` when available and `[rigctld] ...` and asserts `cat.engine`/`cat.omnirig_rig`. `port_group_disabled_for_omnirig`. `poll_default_matches_csharp` asserts 100 and the range. `cat_update_keeps_stored_value` stores 50 ms and asserts unchanged after OK. In `as-cat/tests/rig.rs` with `FakeBackend` (`tests/common/fake_backend.rs`) and `CatRig::with_poll(fake, Some(100 ms))`: `status_read_throttled_by_poll_ms` — `status_at` at `t0` and `t0 + 10 ms` reach the backend's `get_freq` once, at `t0 + 100 ms` twice; `offline_status_is_not_cached` — after a failed `get_freq`, the next call at `t0 + 10 ms` reads again; `strategy_change_bypasses_cache` — `Doppler::None` then an active strategy 10 ms later reads `get_split`. Update existing tests: `ui_options_4b.rs:133` asserts `"PortName:"` is present and its combo disabled without the `hamlib` feature; `ui_options_4c.rs:135` (Windows) picks `[OmniRig] Rig 3` in `cb_Options_CAT_Rig` instead of the removed `"Rig:"` combo.
- [ ] **Step 2 — Run** `cargo test -p airscout --locked --test gui_optionsdlg --test cat_service --test ui_options_4b --test ui_options_4c` and `cargo test -p as-cat --locked --test rig --test worker`. Expect FAIL.
- [ ] **Step 3 — Implement** as above. Append `tab_Options_CAT` to `PORTED_BODIES`. Set `ud_Options_CAT_Poll`, `label190` to `ok`.
- [ ] **Step 4 — Run** the Step 2 commands, the per-task gates and `cargo clippy -p as-cat --features hamlib --all-targets --locked -- -D warnings`. Expect PASS.
- [ ] **Step 5 — Commit** with `git commit -S -m "feat(gui): restore the Options CAT page"`.

### Task 10 — Watchlist and Misc. pages

**Files**

- Modify `crates/airscout/src/ui/options/{watchlist,misc,mod}.rs`, `crates/airscout/src/ui/dialogs/{mod,watchlist}.rs`, `crates/airscout/src/app/{dialogs,mod}.rs`, `crates/as-settings/src/gui.rs`, `docs/gui-deviations.md`, `docs/gui-reference/OptionsDlg.allow.json`.
- Test `crates/airscout/tests/{gui_optionsdlg,ui_options_4a}.rs`.

**Interfaces**

- Watchlist: `groupBox50` "Info" with `label37` (the three picture boxes are images without text and stay empty space, D-007), `groupBox17` "General" (`label31` + `tb_Options_Watchlist_MaxCount` 1..=1000, `cb_Options_Watchlist_SyncWithKST`, enabled only with the server, #215 kept), `btn_Options_Watchlist_Manage` and `btn_Options_Watchlist_Clear`, both enabled only while sync is off (`:3168-3173`).
- Decision 14: Manage opens the existing `WatchlistDlg` on the draft's watchlist; its OK rebuilds `draft.watchlist` with the C# merge (`OptionsDlg.cs:3175-3213`: out-of-range when the station is farther than `path_max_length_km` from My, previously checked calls stay checked). Nothing is written before the outer OK; Clear already edits the draft. The contract between `OptionsDlg` and `AppState`:
  - `OptionsDlg` owns `watchlist_dlg: Option<WatchlistDlg>`, built like `AppState::open_watchlist_dlg` (`app/dialogs.rs:27-41`) from `draft.watchlist`, and `stations_request: Option<Option<GRect>>`, set on Manage to the draft's area when `draft.location_restrict_to_area`, else `None`.
  - `pub(crate) fn take_stations_request(&mut self) -> Option<Option<GRect>>`; `ui/dialogs/mod.rs` drains it into `services.load_stations(area)`.
  - `app/mod.rs:990-994` delivers `ServiceEvent::Stations(list)` to `self.watchlist_dlg` and, while it is open, to `OptionsDlg::set_watchlist_stations(&mut self, list: Vec<Station>)`, which forwards to its child's `set_all`.
  - The child's OK sets `watchlist_result: Option<Vec<(String, String)>>`; `pub(crate) fn take_watchlist_result(&mut self) -> Option<Vec<(String, String)>>` is drained in `ui/dialogs/mod.rs`, which sets `dlg.draft.watchlist.0 = state.watchlist_items(&dlg.draft, &entries)` and sorts it. `AppState::watchlist_items(&self, s: &Settings, entries: &[(String, String)]) -> Vec<WatchlistItem>` is the merge body of `apply_watchlist` (`app/dialogs.rs:330-360`), now reading My position, `path_max_length_km` and the checked calls from `s` and positions from `services.station_position`. `apply_watchlist` calls it with `&self.settings`, unchanged in behaviour.
  - The child is drawn as an `egui::Modal` on top of the Options modal (like `map::OverlayFileDlg`, `map.rs:782`), because a plain `egui::Window` sits under the modal backdrop and gets no clicks. Add `pub fn show_modal(ctx: &egui::Context, dlg: &mut WatchlistDlg) -> DlgResult` next to `watchlist::show`, sharing the body; the main window keeps `show`.
- Misc.: `label143`, `groupBox15` "Open Directories" with `btn_Options_Open_AirScoutDirectory` (the executable's directory) and `btn_Options_Open_TmpDirectory` (`<data_dir>/Tmp`, created on demand) through Task 4's `take_open_dir_request`; per Decision 4 the Log and Plugin buttons are omitted and allowlisted. `pb_Donate` (Decision 13) is a button at its rect labelled "Donate" that opens `gui.donate_url` (new field, default `"http://www.airscout.eu/downloads/donate.html"`, `Settings.settings:317-319`; left out of the hand-written `GuiSettings` `Debug`, like the other URL fields, `gui.rs:171-238`) with `ctx.open_url` on click. `pictureBox4` stays empty space (D-007). `groupBox35` from Task 1.

- [ ] **Step 1 — Write the failing tests.** `watchlist_misc_match_designer` (`assert_subtree` for both pages with the D-NNN entries). `manage_requests_stations` asserts one `load_stations` call on Manage and that a delivered `Stations` list reaches the child. `manage_child_takes_clicks` clicks a button of the child while the Options modal is open and asserts the click lands. `manage_edits_draft_only` opens Manage, adds TE2ST in the child, confirms, and asserts the draft has TE2ST while `AppState.settings` is unchanged until outer OK, and unchanged after outer Cancel. `manage_and_clear_follow_sync`. `open_tmp_requests_directory` and `open_program_directory` assert the requested paths. `donate_opens_url_on_click_only` asserts no `OpenUrl` command before the click and exactly one after. `max_count_keeps_stored_value` stores 200 000 (above the C# 1000 and today's 100 000) and asserts it is unchanged after OK. `donate_url_not_in_debug` asserts `format!("{:?}", gui)` does not contain the URL. Update `ui_options_4a.rs:165,171` from `"Clear watchlist"` to the Designer text `"Clear Watchlist"`.
- [ ] **Step 2 — Run** `cargo test -p airscout --locked --test gui_optionsdlg --test ui_options_4a`. Expect FAIL.
- [ ] **Step 3 — Implement** as above. Append both pages to `PORTED_BODIES`. Set `btn_Options_Watchlist_Manage`, `tab_Options_Misc`, `label143`, `groupBox15`, `groupBox35`, `cb_Options_NewsFeed`, `btn_Options_Open_TmpDirectory`, `btn_Options_Open_AirScoutDirectory` and (Decision 13 option 1) `pb_Donate` to `ok`; `btn_Options_Open_LogDirectory` keeps `missing` with "Omitted by Decision 4 (D-NNN, allowlisted)".
- [ ] **Step 4 — Run** the Step 2 command and the per-task gates. Expect PASS.
- [ ] **Step 5 — Commit** with `git commit -S -m "feat(gui): restore the Options Watchlist and Misc pages"`.

### Task 11 — Info page and whole-window fidelity

**Files**

- Modify `crates/airscout/src/ui/options/{info,fields,mod}.rs`, `crates/airscout/tests/gui_optionsdlg.rs`, `docs/gui-reference/OptionsDlg.allow.json`, `docs/gui-reference/gaps.md`, `docs/gui-deviations.md`, `docs/superpowers/plans/2026-11-26-gui-1to1-windows-outline.md`.
- Test `crates/airscout/tests/{gui_optionsdlg,gui_fidelity,maintenance_ui}.rs`.

**Interfaces**

- Info (Decision 13): every Designer label at its rect with the text the C# shows at runtime (`tab_Options_Info_Enter`, `OptionsDlg.cs:3089-3118`): `lbl_Options_Version` = `"Version: " + env!("CARGO_PKG_VERSION")`, `lbl_Options_Elevation_SRTM3` = `"3arsec (90m x 90m) Elevation Data from  SRTM - Project"` (runtime text differs from the Designer), links on the C# character ranges opening their C# URLs with `ctx.open_url` on click, and `lbl_Options_Map` per Decision 13. `btn_Options_License` opens the existing license window. The Rust-only port block (name "AirScout-RS", "License: GPL-3.0-only", the port credit and the NOTICE scroll area) follows the original controls.
- Remove `fields::num`, `num_step` and `text` once no caller remains (they clamp stored values on display).
- `whole_options_matches_reference` replaces `whole_options_phase_a_matches_reference`: `trace_options_pages(&OptionsTab::all().collect::<Vec<_>>(), size, ppp)` for each of `RENDER_SETTINGS`, compared with `compare` against the unprojected reference; `PORTED_BODIES`, `project_reference` and `project_trace` are deleted. `allowlist_only_deviations` stays.
- Fold 3A minors: `dialog_tracks_live_viewport` asserts at 900×600 that no `ScrollBar` is shown when the client fits; `planes_tab_draws_no_feed_info_paragraph` checks slots 1..=3.

- [ ] **Step 1 — Write the failing tests.** `info_matches_designer` asserts every label, the version text, the SRTM3 runtime text and that each link emits one `OpenUrl` only on click. `whole_options_matches_reference` as above. `no_options_page_makes_network_requests` enters all 19 pages with fake services and asserts zero network work. Update `maintenance_ui.rs:259` from `"Show license"` to the Designer text of `btn_Options_License`, `"Click here to see the complete license information."`.
- [ ] **Step 2 — Run** `cargo test -p airscout --locked --test gui_optionsdlg --test gui_fidelity --test maintenance_ui`. Expect FAIL.
- [ ] **Step 3 — Implement** the Info page and the gate. Add every remaining allow entry and deviation. Update `gaps.md` rows to `ok <path>:<line>` (`gaps.md:9-11` syntax) and its Summary table, the outline's OptionsDlg counts, and `docs/gui-deviations.md`. Review transient local renders of every 3B page at 1366×768, 900×600 and 2× (not committed); the owner still owes the 3A I3 render review at a screen.
- [ ] **Step 4 — Run** the Step 2 command, `cargo test --workspace --locked` and the final gates. Expect PASS.
- [ ] **Step 5 — Commit** with `git commit -S -m "test(gui): Options passes the whole-window fidelity check"`.

---

## Open owner decisions

All fourteen are decided: the owner approved every recommended option on 2026-11-28. Tasks reference the number.

### Decision 1 — Elevation page coverage maps (Task 2)

C#: `tab_Options_<M>_Enter` (`OptionsDlg.cs:1429-1450` and the four copies) starts `bw_<M>_MapUpdater`, which downloads the tile catalogue from the elevation server on every page entry; `_Leave` cancels it.

1. Draw the map inline in the Info group from locally cached tiles with the area rectangle on entry; download the catalogue only when the user clicks a Rust-only "Show coverage" button inside the Info group; cancel on Leave. **(Recommended)**
2. Port 1:1: download the catalogue on page entry (network on by default — contradicts the network-off rule).
3. Like 2, but only while `gui.elevation_download` is on.

**Approved: option 1 (recommended); owner 2026-11-28.**

### Decision 2 — "Keep downloaded elevation tiles" (Task 3)

C#: `Elevation_<M>_EnableCache` (GLOBE true, others false) keeps the downloaded square zip (`ElevationDatabaseUpdater.cs:74-108`); the Rust updater works in memory only.

1. Port with the C# defaults: keep `<SQUARE>.zip` per model, reuse it with `If-Modified-Since`, remove it when the box is off. GLOBE keeps its zips by default. **(Recommended)**
2. Port with every default off (deviation from the C# defaults; no new disk use for existing users).
3. Omit the five check boxes and allowlist them.

**Approved: option 1 (recommended); owner 2026-11-28.**

### Decision 3 — Opening directories (Tasks 4, 10)

C#: `Process.Start(directory)` from the nine database file-name labels and the Misc. buttons.

1. Open the directory in the platform file manager (`open`, `explorer`, `xdg-open`) with `std::process::Command`, the path as one argument, no shell, only on click; a missing directory gives a status message. **(Recommended)**
2. Show the path with a "Copy" action (clipboard) instead of opening it.
3. Omit the click actions and allowlist them.

**Approved: option 1 (recommended); owner 2026-11-28.**

### Decision 4 — Log and Plugin directory buttons (Task 10)

C#: `btn_Options_Open_LogDirectory`, `btn_Options_Open_PluginDirectory`.

1. Omit both and allowlist them: plugin download is a binding non-goal, and AirScout-RS writes no log directory (CleanupDlg has no Log entry either), so the button would open nothing. **(Recommended)**
2. Omit Plugin; keep Log and let it open `<data_dir>/Log`, created on demand (an empty folder today).

**Approved: option 1 (recommended); owner 2026-11-28.**

### Decision 5 — Map Data "Database Maintenance" button (Task 4)

C#: `btn_Options_Map_Database_Maintenance` has no Click handler — the button does nothing.

1. Open the existing database maintenance dialog for the map tile store (`DbId::MapTiles`), like the sibling rows. **(Recommended)**
2. Omit the button and allowlist it.
3. Make it run "Delete All Map Tiles".

**Approved: option 1 (recommended); owner 2026-11-28.**

### Decision 6 — Databases the C# Info box does not list (Task 4)

Rust has four more databases than `gb_Options_Database_Info` lists (aircraft positions, signals, ASTER3 and ASTER1 propagation), and the Rust-only elevation download switch and base URL.

1. A Rust-only group "Further Databases" below the Designer groups of the Database page, with the same row layout, plus the elevation download switch and base URL; `lbl_Options_Database_TotalSize` sums every listed database. **(Recommended)**
2. Grow `gb_Options_Database_Info` by four rows and move the groups below it down (geometry deviation).
3. Leave the four databases out of the page.

**Approved: option 1 (recommended); owner 2026-11-28.**

### Decision 7 — Callsign import (Task 5)

C#: `btn_Options_Import_Callsigns_Click` (`OptionsDlg.cs:3273-3299`) writes at once; `LocationFromTXT` stops at the first bad line and keeps what it parsed so far.

1. Write at once like the C# (an action button, like "Delete Single Station"); skip and count bad lines instead of stopping; 16 MiB cap; worker thread; file via the 3A Decision 7 picker. **(Recommended)**
2. As 1, but stage the import and write it on outer OK.
3. Port the stop-at-first-bad-line behaviour 1:1.

**Approved: option 1 (recommended); owner 2026-11-28.**

### Decision 8 — Path CSV export side effects (Task 6)

C#: `btn_Options_Path_Export_Click` (`OptionsDlg.cs:2071-2163`) calls `LocationFindOrUpdateOrCreate` (station DB writes) and sets `MyElevation`/`DXElevation` in the settings before exporting.

1. Export from the committed settings with read-only station resolution; no station DB or settings writes; the C# CSV format exactly. **(Recommended)**
2. Port the station DB and settings writes 1:1.

**Approved: option 1 (recommended); owner 2026-11-28.**

### Decision 9 — Track refresh rate (Task 8)

C#: `Track_Update` (default 1000 ms) is the pause before the tracking loop reopens its outputs after an error (`MapDlg.cs:8313-8315`). The port has no such loop: a failed output stays off until tracking restarts (stage-6 #177 kept the 1 s step).

1. Rebuild a failed output after `track.update_ms` while tracking stays active; the 1 s step is unchanged. **(Recommended)**
2. Omit the field and allowlist it (the port has no restart pause).

**Approved: option 1 (recommended); owner 2026-11-28.**

### Decision 10 — CAT poll interval (Task 9)

C#: `CAT_Poll` (default 100 ms) is the ScoutBase serial rig's status-poll interval (`CommWorker.cs:79`).

1. Add `cat.poll_ms` (100, 100..=10000) and throttle the native Hamlib engine's status reads to one per `poll_ms`; rigctld and OmniRig ignore it. **(Recommended)**
2. Omit the field and allowlist it (no Rust engine has a separate status poll).

**Approved: option 1 (recommended); owner 2026-11-28.**

### Decision 11 — CAT engine list and Rust-only CAT controls (Task 9)

C#: one `cb_Options_CAT_Rig` list of `[None]` + OmniRig rigs + ScoutBase serial rigs; the port has rigctld (Rust-only), native Hamlib and OmniRig.

1. One `cb_Options_CAT_Rig` list: `[None]`, `[OmniRig] Rig 1`..`4`, `[rigctld] Hamlib rigctld (TCP)`, `[Hamlib] native library`; the Serial Port Settings group always drawn; rigctld host/port and the Hamlib model in a Rust-only group after the originals; the rich-text areas describe the Rust engines. **(Recommended)**
2. Keep a separate Rust-only engine combo above `cb_Options_CAT_Rig`, which then lists only rigs.

**Approved: option 1 (recommended); owner 2026-11-28.**

### Decision 12 — Other Rust-only controls on 3B pages (Tasks 6, 7)

Today the Network page shows Rust-only security texts, the localhost link and the HTTP server state; the Path page shows `path_near_field_suppression_m` (a C# setting with no Options control).

1. Keep them after the original controls of their page, with one `D-NNN` per page. **(Recommended)**
2. Drop them from Options (the near-field value then needs a hand edit of `settings.toml`).

**Approved: option 1 (recommended); owner 2026-11-28.**

### Decision 13 — Info page credits and the Donate image (Tasks 10, 11)

C#: `lbl_Options_Map` credits "GMap.NET" (the port draws maps with walkers); `pb_Donate` is an image that opens `Donate_URL`.

1. Info: all C# texts and links at runtime values, except `lbl_Options_Map`, which credits walkers with a link to its repository (text allow); Rust-only port block after the originals. Donate: a "Donate" button at the `pb_Donate` rect opening `Donate_URL` on click (no bitmap, D-007). **(Recommended)**
2. As 1, but keep the GMap.NET credit verbatim.
3. As 1, but omit Donate and allowlist it.

**Approved: option 1 (recommended); owner 2026-11-28.**

### Decision 14 — Watchlist "Manage" write timing (Task 10)

C#: `btn_Options_Watchlist_Manage_Click` and `_Clear_Click` change `Properties.Settings.Default.Watchlist` at once.

1. Edit the Options draft; the watchlist changes on outer OK and Cancel drops it (like D-014/D-018; Clear already works this way). **(Recommended)**
2. Write through at once like the C#.

**Approved: option 1 (recommended); owner 2026-11-28.**

## New deviation entries (to add on implementation)

Each becomes a `D-NNN` entry (next free number from D-027, in task order) with `Approved: owner 2026-11-28` (all fourteen decisions were approved on that date; a difference not covered by a decision still needs its own owner approval before it ships), plus an `OptionsDlg.allow.json` entry where a control is omitted, added, moved or shows runtime text:

- Task 2: Rust-only "Show coverage" buttons (`extra` ×5) and the click-started catalogue (Decision 1).
- Task 4: Map Data maintenance wired (Decision 5); "Further Databases" group (`extra`, Decision 6); `lbl_Options_Database_TotalSize` (`text`, Designer `"xxx"`, like D-012). The file-name labels and size boxes have no Designer text (`null`), which the gate does not compare (`fidelity.rs:671-679`), so they need no allow entry.
- Task 5: skip-and-count import, including lines with an invalid call or locator (Decision 7); no allow entry.
- Task 6: export without side effects (Decision 8); near-field row (`extra`, Decision 12).
- Task 7: Network Rust-only block (`extra`, Decision 12).
- Task 8: DDE group disabled off Windows; read-only dial frequency; a `Failed` output retried after `Track_Update` while disabled outputs stay off (Decision 9).
- Task 9: merged rig list and Rust-only CAT group (`extra`, Decision 11); `poll_ms` Hamlib semantics (Decision 10); `label199` with its literal `&` (`text`, `UseMnemonic = false`).
- Task 10: Log/Plugin buttons (`missing`, Decision 4); Donate as a text button (Decision 13); Manage staged in the draft (Decision 14).
- Task 11: `lbl_Options_Version`, `lbl_Options_Elevation_SRTM3`, `lbl_Options_Map` (`text`); Rust-only port block (`extra`).

## Phase 3A backlog

Folded into this plan: Task 1 — duplicated General-entry check, departing check every frame, duplicated status message (Final minor), viewport clamp and stroke (`mod.rs:442-447`), comment wording (`general.rs:90`, `mod.rs:531-533`), the now-obsolete interim Elevation assertion (`gui_optionsdlg.rs:212-222`). Task 2 — `cached_tile_layer`/`MissingTiles` untested, `StoreFirst` log text. Task 5 — Final M4 (service layer imports `ui::options::stations`). Task 11 — `dialog_tracks_live_viewport` at 900×600 and ScrollBar absence, `planes_tab_draws_no_feed_info_paragraph` slot 3, and the render review (the 3A I3 review still needs the owner at a screen).

Not in 3B scope (3A pages; suggest a small follow-up plan): RichText `size(10.0)` / `.small()` on `lbl_Options_LocalObstructions`, `label48`, `cb_Options_SmallLettersForSubSquares`, the QRV captions and `label33`; `qrz_round_trip` drops its TempDir while the worker lives; `qrz_lookup` duplicates `as_net::read_response` and its error/cap branches are untested; `locator_max_length` not clamped on deserialize or web export; `station_location_write` trait default `Err` vs `qrv_write` `Ok(0)`; trace filename hex not uppercased, out-of-order trace delta, worker trace test without `tempfile`, no end-to-end plausibility warning test; no test of `gb_Map_Filter` with -1 or of `BackgroundService` forwarding the position lifetime; KeepHistory check box overhang (render review); `airport_marks`/`watch_marks` untested, translucent white gauge fill, `airports_requested` never reset; `OverlayKey` NaN comparison, JPEG/BMP/TIFF decode tests, `InsufficientMemory` message, `OverlayFileDlg` highlight; `gauge_width`/`label33` near-duplicate helpers; the resize handle adds only blank space.
