# GUI 1:1 — Phase 5 (remaining dialogs) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Rebuild the twenty remaining C# dialogs at their Designer layout on `ui::forms`, port the behaviour that is still missing (map provider terms, zoom and elevation on the station map, the horizon map view, the feed info and version groups, the Select button, the watchlist status strip), add `PercentageControl` as a reusable widget, and gate every dialog with the fidelity harness.

**Architecture:** One shared frame, `ui::forms::dialog::DesignerDialog`, draws every dialog as a modal egui window inside the main window. A key router in the same module owns Escape and Enter for the whole dialog stack, so only the top dialog reacts and only where the Designer sets `AcceptButton` or `CancelButton`. The dialog client is the Designer size, or the live size for the two anchored dialogs. Shared scaffolds land first, each in its own task with its own review gate: the frame and router, the fidelity adapters, pure extractions (`widgets::status_strip`, `widgets::percentage_field`, the shared `StationMap`), the analysis job ownership and the local elevation lookup. The dialog tasks then rebuild one window each on top of them. The dialog models stay where they are (`ui/dialogs/*.rs`, `src/cleanup.rs`, `app/*`).

**Tech Stack:** Rust, egui/eframe 0.37, egui_kittest 0.37, walkers 0.66, egui_plot, egui_extras (`TableBuilder`), chrono, SQLite and TOML through existing dependencies.

**Spec:** `docs/superpowers/specs/2026-11-26-gui-1to1-design.md` (§3 item 4: the remaining dialogs; "PlaneFeedSettingsDlg keeps the original single-feed form and is opened per slot"). Phase split: `docs/superpowers/plans/2026-11-26-gui-1to1-windows-outline.md` (Phase 5, lines 21-26 and 127-167). Template and reused pieces: `docs/superpowers/plans/2026-11-28-gui-1to1-phase4-firstrun-splash.md`. Reviews addressed by this revision: `.superpowers/sdd/2026-11-29-gui-1to1-phase5-remaining-dialogs/plan-review.md`, `plan-rereview.md` and `plan-rereview2.md` in the same directory.

**Base:** `main` at `f13e4e5` (Phase 4 merged and its approvals recorded). Branch `gui-1to1-phase5`.

## Global Constraints

- 1:1 with the C# Designer. Control sizes may grow to fit the egui text, but never shrink below the Designer size. The relative arrangement stays (D-004). The Designer `Font` is ignored and the egui default font is used; the Courier New boxes of `LicenseDlg` and `ElevationCopyrightDlg` included.
- Every difference from the C# needs a `D-NNN` entry in `docs/gui-deviations.md`. The next free number is **D-051**; the entries are numbered contiguously in task order (D-051 to D-063, list below). An entry dropped because the owner picks a 1:1 option is removed and the later numbers move down, so the range stays contiguous. Where a control is omitted, added or moved, or shows runtime text, the difference also needs an entry in the window's allowlist (`docs/gui-reference/<Window>.allow.json`). A difference not covered by an approved decision below needs its own owner approval before it ships.
- egui/eframe as today. No new crates, no new dependency edges, no new features. `Cargo.lock` stays exactly as merged on `main`: never edit it, never run `cargo update`. There is no native file or folder dialog (no `rfd`); Decision 4 covers this.
- `tests/golden/*.json`, `upstream_commit` and `docs/gui-reference/*.json` stay unchanged. The only exception is the new `docs/gui-reference/<Window>.allow.json` files this plan names.
- Upstream is pinned at `91b02cb7f4210f3cf1e2cb7c3666ce29b65e69c5` (`tools/fetch-upstream.sh`). C# paths below are relative to `target/upstream/AirScout/AirScout`. The licence is GPL-3.0-only. Texts copied from the upstream Designer and resx files are GPL like the rest, and NOTICE stays accurate.
- Designer strings are English. `\r\n` is normalised to `\n` before comparison and mnemonics are stripped. Upstream typos are kept ("Longiitude:", "Traftic Map", "obe obstruction", "zom levels", "occurencies", "auhor"). Runtime texts are recorded per control in the allowlist.
- Windows are resizable (D-005). Below the scaled Designer size a dialog client scrolls instead of clipping. Every dialog must be fully usable at 1366×768 and at 900×600; `MapStationDlg` (1008×729) and `LicenseDlg` (623×722) scroll there.
- Rust-only controls go after the original controls of their nearest container **in the comparison order** of `fidelity.rs` (rows of 10 pt by y, then x; `container_mismatches`, `fidelity.rs:475-550`): below the last original row, or right of the last original on that row. The layouts below are chosen so that no window needs a `$this` `moved` exception. No disabled shells and no no-op buttons; genuine capability or lifecycle guards stay (the C# disabled-until-loaded buttons of `WatchlistDlg` and `PlaneHistoryDlg` are such guards).
- Never port getkey, session keys, register, upload or plugin download (the U4 token print #342 included). `MapProviderDlg` stores no machine or user identity (Decision 2).
- **Network off by default.** Opening a dialog, typing, entering a field, moving the pointer or pressing a map makes no network request. A *network request* is any socket the app opens: tile HTTP, feeds, history and elevation downloads, news. A *local job* reads or writes only local files and databases (the station list of the watchlist, the plane lists of `PlaneHistoryDlg`, the station elevation grid, the point elevation lookups, the maintenance table reads). Local jobs may start on open, as in the C#; each dialog's expected local jobs are named in its task. Downloads, lookups and links happen only on an explicit click: the history download needs "Start" (`btn_History_Start`) and an accepted disclaimer. The three dialog maps are cache-only (Decision 10, recommended): with the cache cold they stay blank and open no socket. Requests use `as_net::user_agent()`. The greatmaps URL in the map provider text is plain text, not a link.
- No secrets, call signs, positions or email go into logs, `Debug` output, error texts or status texts that leave the UI. The feed settings dialog keeps its redacting `Debug` (`feed_settings.rs`). The horizon tooltip and the station readouts show positions only inside the dialog.
- Synthetic test data only: TE1ST, TE2ST, JO50AA, JO60AA, localhost.
- **Untouched means unwritten.** A stored setting is never rewritten by a widget, field or dialog the user did not edit. Each dialog keeps a per-field (or per-dialog) dirty flag; its commit writes only dirty fields, and Cancel or × writes nothing. Every number field keeps a stored out-of-range value until the user types: `widgets::number_field` clamps typed text only (`forms/widgets.rs:65-76`), and the same goes for `fields::whole_number` and `stations::station_coordinate`. A date field keeps the stored value, seconds included, until the user types. Normalisation (trim, floor, canonical tables, defaults for missing keys) applies to what a dialog uses or sends, not to what it stores back unedited. The tests assert this at the application boundary (the saved `Settings` or the Options draft), never only on the dialog state. New settings fields are `gui.map_provider_accepted` (Task 5) and `gui.horizon_plot_map` (Task 24). Both are additive and `#[serde(default)]`, and neither is added to `web_settings_json.rs`: `tests/web_api.rs` asserts exactly 45 keys.
- **Nothing outside the data directory is ever deleted** (binding owner rule). Cleanup never deletes the settings file; how "User Settings" behaves is owner Decision 7 (Tasks 9, 10): option 1 (recommended) "User Settings" writes the defaults through the normal atomic `Settings::save`, whose own temp file next to the settings file may be removed on a failed write (the same path every normal settings save uses today; no user file is deleted) (`as-settings/src/lib.rs:74-101,527-533`); option 2 the "User Settings" box is disabled with a note when the settings file lies outside the data dir. The history download stages its partial and unverified archive and its CSV in a per-run directory under `<data>/Tmp/HistoryStaging` and removes only there; it publishes into the chosen folder without replacing or removing any file there, the CSV included (Task 7). Every removal in the staging directory is checked immediately before it: the canonical path of the file lies inside the canonical data directory, and no component from the data directory down to the file is a symbolic link. A concurrent local process that swaps an ancestor of the data directory between that check and the removal is outside this app's threat model (a single local user, whose own data directory it is); this residual race is accepted and no new crate is added for it. The folder chooser (Task 8) creates and deletes nothing.
- No screenshots are committed. Geometry is checked with fit tests on the trace (Designer rects, containment, no wrap, no overlap) and on the painted text bounds (Task 2), never with pixel renders. Review transient local renders of every dialog at 1366×768, at 900×600 and at 2× pixels per point, and do not commit them.
- Cargo invocations use `CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0` and `--locked` wherever it is supported. In each task, export these three variables before the first Cargo command. `cargo fmt --all --check` does not accept `--locked`.
- Per-task gates are `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings` and `cargo test --workspace --locked`. The final gates (Task 25) add hamlib clippy, the Linux and windows-gnu Docker gates and green hosted CI, with the exact commands given there. Commits are signed through the Bitwarden SSH agent with `git commit -S`.
- Each task's Step 2 shows a **behavioural** red: the interfaces of Step 3a compile first (stubs returning the old behaviour), then the new tests fail on an assertion. A missing module or symbol is not an accepted red. Tests marked *(preservation)* pin existing behaviour and pass before and after the task.

## Review Focus

1. **No network on open.** Open every dialog through its normal opener with counting fake services and a localhost tile server configured as the map provider, the tile cache directory present and the tile store cold. Counted from the opener's action on, that opens zero sockets and makes zero network calls; only the local jobs named per route in Task 25 start; and each map dialog's probe shows that its map was painted with that provider, so a zero hit count is not a map that was never drawn. Only "Start" in the history download starts a download, and only after the disclaimer is accepted. Covered by Tasks 8, 20, 23, 24 and Task 25's `no_dialog_makes_network_requests`.
2. **Stored values survive an untouched dialog.** OK (or Start, or close) with nothing typed keeps every stored value, checked on the saved settings:
   - SetTime: an offline time with seconds (12:34:56), also after choosing online over an invalid offline text (Task 6).
   - HistoryFromURL: step width 120 and 0, a URL and directory with surrounding spaces (Task 8).
   - CrossingHistory: ambiguous gap 150 (range 0..100) (Task 19).
   - Options Map tab: provider "OCM Landscape" without a key, and "OpenTopoMap" while the terms are not accepted (Task 5).
   - PlaneFeedSettings: a stored table with a missing key, and an invalid stored table (Task 15).
   - MapStation: the elevation overlay toggled and then Cancel (Task 23).
   - Horizon: a conflicting stored pair `horizon_plot_map = true, horizon_plot_polar = true` (Task 24).
   - LocalObstructions: obstruction values (Task 11).
3. **Stacked modals.** A *routed* key (Escape for a `CancelButton`, Enter for an `AcceptButton`) reaches only the top dialog, and only when the dialog stack was the same in the pass before the press, the pass of the press and the pass after it, and none of these passes was a transition (a click, an answer, a dialog opening or closing, also one queued for the next pass): a key pressed while a dialog opens, closes or is reopened acts on nothing. While a popup is open neither key is routed. An egui modal that is not on the router (Options, the wizard) blocks routing while it is on top. Escape with an open drop-down closes only the drop-down; Enter in a multi-line editor is a newline; a backdrop click closes nothing except `ElevationCopyrightDlg`. Enter on a focused button is not a routed key: egui presses that button as its own click, in any pass, also one in which a dialog opens or closes, and that click is the dialog's own action. Covered by Task 1 (synthetic stacks and transitions) and Task 12 (`confirmation_over_maintenance_over_options`, the real Options → Maintenance → Confirmation route).
4. **Stale answers are dropped, live ones reach their owner.** An elevation answer for a position the user has left, including A → B → A, a released press and a closed and reopened dialog; the horizon station readout and the map tooltip are separate destinations (Tasks 21, 23, 24). Job events of a closed analysis dialog must not reach a dialog reopened later, for progress, payload, failure and export; closing a dialog cancels only its own running calculation, and an export it started finishes and reports in the app status (Task 16). A location list or a lookup failure for a call text that has changed since the drop-down, or for a closed dialog, is dropped; the failure of a confirmed Delete reaches the dialog that asked (Task 14).
5. **Destructive actions ask first and stay contained.** "Delete All", "View" (the CAUTION question) and "Delete" in `DeleteSingleStationDlg` each ask before they act (Tasks 12, 14). Cleanup deletes only direct children of the data directory, and "User Settings" follows Decision 7 (Task 9). The history download never removes or replaces a file in the chosen destination, the ZIP and the CSV alike, also when a file of the same name appears during the transfer, a copy fails or is cancelled, or another run is still writing it; its staging removals are contained (Task 7). Clear All in `LocalObstructionsDlg` writes zeros only through OK (Task 11).

---

## Scope and file structure

The scope is the `gaps.md` sections of the twenty windows and `PercentageControl`, joined to the Designer by control name. Phase 5 owns **20 missing rows**: CleanupDlg 2, DatabaseEditDlg 1, HistoryFromURLDlg 1, HorizonDlg 2, MapProviderDlg 2, MapStationDlg 7, PlaneFeedSettingsDlg 4 and WatchlistDlg 1 (`tsl_Watchlist_Main`), as in the outline table (`windows-outline.md:127-151`).

| Window | rows | ok | missing | not ported | Task |
|---|---|---|---|---|---|
| `LicenseDlg` | 1 | 1 | 0 | 0 | 4 |
| `ElevationCopyrightDlg` | 0 | 0 | 0 | 0 | 4 |
| `PlaneFeedDisclaimerDlg` | 2 | 2 | 0 | 0 | 4 |
| `PercentageControl` | 0 | 0 | 0 | 0 | 3 |
| `MapProviderDlg` | 2 | 0 | 2 | 0 | 5 |
| `SetTimeDlg` | 4 | 4 | 0 | 0 | 6 |
| `HistoryFromURLDlg` | 12 | 11 | 1 (`tb_History_Select`) | 0 | 8 |
| `CleanupDlg` | 10 | 7 | 2 (`cb_LogFiles`, `cb_ElevationFiles`) | 1 (`cb_PluginFiles`) | 10 |
| `LocalObstructionsDlg` | 4 | 4 | 0 | 0 | 11 |
| `DatabaseMaintenanceDlg` | 8 | 8 | 0 | 0 | 12 |
| `DatabaseEditDlg` | 5 | 4 | 1 (`dgv_Main`) | 0 | 13 |
| `DeleteSingleStationDlg` | 7 | 7 | 0 | 0 | 14 |
| `AircraftDatabaseMaintenanceDlg` | 7 | 7 | 0 | 0 | 12 (dead code) |
| `ScoutBaseDatabaseMaintenanceDlg` | 7 | 7 | 0 | 0 | 12 (dead code) |
| `PlaneFeedSettingsDlg` | 5 | 1 | 4 (`gb_Info`, `lbl_Info`, `gb_Version`, `lbl_Version`) | 0 | 15 |
| `WatchlistDlg` | 13 | 12 | 1 (`tsl_Watchlist_Main`) | 0 | 17 |
| `PlaneHistoryDlg` | 9 | 9 | 0 | 0 | 18 |
| `CrossingHistoryDlg` | 8 | 8 | 0 | 0 | 19 |
| `TrafficDlg` | 10 | 10 | 0 | 0 | 20 |
| `MapStationDlg` | 21 | 14 | 7 (`label18`, `tb_Zoom`, `btn_Zoom_Out`, `btn_Zoom_In`, `label1`, `tb_Elevation`, `label2`) | 0 | 23 |
| `HorizonDlg` | 28 | 26 | 2 (`rb_Horizon_Plot_Map`, `gm_Horizon`) | 0 | 24 |

An `ok` row only says that logic exists. Today every dialog is a heading plus an egui `Grid` or a vertical layout, and none follows the Designer. Every dialog is therefore rebuilt, including those with no missing row.

### Task order and review gates

| # | Task | Kind |
|---|---|---|
| 1 | Dialog frame and key router | shared scaffold |
| 2 | Fidelity adapters: root paths, runtime rects, mode states, painted text fit, harnesses | shared scaffold (tests) |
| 3 | Status strip, percentage field and module boundaries | pure extraction |
| 4 | License, Copyright and Disclaimer dialogs | dialogs |
| 5 | Map provider terms and the provider list | behaviour + dialog |
| 6 | SetTimeDlg and the shared `TimeField` | dialog + shared widget |
| 7 | History download staged under the data directory | behaviour (worker) |
| 8 | HistoryFromURLDlg, folder chooser and the disclaimer sequence | dialog + behaviour |
| 9 | Cleanup resets the settings by writing defaults | behaviour (worker) |
| 10 | CleanupDlg at the Designer layout | dialog |
| 11 | LocalObstructionsDlg | dialog |
| 12 | Maintenance confirmations on the router and DatabaseMaintenanceDlg | behaviour + dialog |
| 13 | DatabaseEditDlg with the view total | behaviour + dialog |
| 14 | DeleteSingleStationDlg with identified location queries | behaviour + dialog |
| 15 | PlaneFeedSettingsDlg | dialog + dirty rule |
| 16 | Analysis job ownership | behaviour (app) |
| 17 | WatchlistDlg | dialog |
| 18 | PlaneHistoryDlg | dialog |
| 19 | CrossingHistoryDlg | dialog |
| 20 | TrafficDlg with a live client and a cache-only map | dialog |
| 21 | Local point elevation and identified elevation requests | behaviour (services) |
| 22 | Shared `StationMap` moved out of the wizard | pure extraction |
| 23 | MapStationDlg on the shared station map | dialog + behaviour |
| 24 | HorizonDlg with the map view | dialog + behaviour |
| 25 | Coverage gate over settled interfaces, documents, final gates | gate |

Each task ends with its own commit and its own review gate. Task 25 adds no new interface; it only runs the adapters of Tasks 2-24 over all windows.

### C# behaviour that Phase 5 ports (evidence for the tasks)

**Openers** (all `ShowDialog`, so all modal):
- `CleanupDlg`: `MapDlg.cs:630-646` (`/CLEAN`; Abort exits with −1).
- `SetTimeDlg`: `MapDlg.cs:3529-3542` (a double-click on `tb_UTC`, PAUSE only).
- `WatchlistDlg`: `MapDlg.cs:6242-6275` and `OptionsDlg.cs:3175-3200`.
- Analysis dialogs: `HistoryFromURLDlg` `MapDlg.cs:6678-6686`, `TrafficDlg` `:6688-6692`, `CrossingHistoryDlg` `:6827-6837`, `PlaneHistoryDlg` `:6944-6948`.
- Options children:
  - `DeleteSingleStationDlg` `OptionsDlg.cs:410-414`;
  - `DatabaseMaintenanceDlg` `:416-475`;
  - `HorizonDlg` `:693`, `:851`;
  - `MapStationDlg` `:1131-1161`;
  - `LocalObstructionsDlg` `:1163-1180`;
  - `MapProviderDlg` `:1244-1277`;
  - `ElevationCopyrightDlg` `:1463-1469` and the copies at `:1581`, `:1699`, `:1819`, `:1938`;
  - `PlaneFeedDisclaimerDlg` `:2236-2260` (also `FirstRunWizard.cs:1445+`);
  - `PlaneFeedSettingsDlg` `:2383-2441` (the three slot handlers `btn_Options_PlaneFeed{1,2,3}_Settings_Click`);
  - `LicenseDlg` `:3152-3156`.
- `AircraftDatabaseMaintenanceDlg` and `ScoutBaseDatabaseMaintenanceDlg` are never instantiated: no `new …Dlg(` anywhere upstream.

**Form properties** from the Designers (`this.Text`, `AcceptButton`, `CancelButton`). In WinForms, Enter presses the `AcceptButton` and Escape presses the `CancelButton`; the × closes with `Cancel`. A focused button takes Enter itself.

| Window | Caption | Enter | Escape |
|---|---|---|---|
| `LicenseDlg` | "LicenseDlg" | — | — |
| `ElevationCopyrightDlg` | runtime "<M> Copyright Information" (`OptionsDlg.cs:1465`) | — | — |
| `PlaneFeedDisclaimerDlg` | "Plane Feed Disclaimer" | Accept | Decline |
| `MapProviderDlg` | "Map Provider - Term of Use" | Accept | Decline |
| `SetTimeDlg` | "SetTimeDlg" | OK | — |
| `HistoryFromURLDlg` | "Get Planes History From URL" | Start | Cancel |
| `CleanupDlg` | "AirScout Cleanup" | — | — |
| `LocalObstructionsDlg` | "LocalObstructions at" | OK | Cancel |
| `DatabaseMaintenanceDlg` | Designer placeholder "DatabaseMaintenanceDlg", replaced at runtime by `Database.Name` (`DatabaseMaintenanceDlg.cs:22-60`) | — | — |
| `DatabaseEditDlg` | "Edit Database" | — | — |
| `DeleteSingleStationDlg` | "Delete Single Station" | — | Cancel |
| `PlaneFeedSettingsDlg` | runtime feed `Name` (`OptionsDlg.cs:2383-2441`) | — | — |
| `WatchlistDlg` | "Manage Watchlist" | OK | Cancel |
| `PlaneHistoryDlg` | "PlaneHistoryDlg" | Export | Close |
| `CrossingHistoryDlg` | runtime "Path Crossing History: <My> >>> <DX>" (`CrossingHistoryDlg.cs:38-57`) | — | Back |
| `TrafficDlg` | "Show All Traffic" | Close | — |
| `MapStationDlg` | "MapStationDlg" | OK | Cancel |
| `HorizonDlg` | runtime "Radio Horizon of <call>" (`HorizonDlg.cs:77-133`) | — | — |

The Designer rects used below come from `docs/gui-reference/<Window>.json` (`[x,y] w×h`, client coordinates; children are relative to their parent).

### Files

- **New:**
  - `crates/airscout/src/ui/forms/dialog.rs`: the frame, the key router and the message box (Task 1).
  - `crates/airscout/src/ui/forms/time_field.rs`: the shared date and time text field (Task 6).
  - `crates/airscout/src/ui/station_map.rs`: the shared station map, moved from `wizard/user.rs` (Task 22).
  - `crates/airscout/src/ui/dialogs/{text_dlgs,map_provider,folder_dlg}.rs`.
- **Rebuilt in place:** `crates/airscout/src/ui/dialogs/{cleanup,set_time,disclaimer,feed_settings,db_maintenance,delete_station,history_url,obstructions,plane_history,watchlist,crossing_history,traffic,horizon,map_station}.rs`.
- **Widened or rewired:**
  - `crates/airscout/src/ui/forms/{mod,widgets,trace}.rs`;
  - `crates/airscout/src/ui/dialogs/wizard/{frame,user,mod}.rs`;
  - `crates/airscout/src/ui/options/{mod,map,info,fields}.rs`;
  - `crates/airscout/src/ui/analysis.rs`;
  - `crates/airscout/src/app/{shell,dialogs,history,maintenance,mod,services_trait,services_api}.rs`;
  - `crates/airscout/src/{services,cleanup,history_download,maintenance}.rs`;
  - `crates/as-settings/src/gui.rs`.
- **Tests:**
  - `crates/airscout/tests/gui_ref/{dialog,shell,adapters}.rs` (new, declared in `gui_ref/mod.rs`) and `gui_ref/fidelity.rs` (adapters, Task 2);
  - new test files: `gui_dialogframe.rs`, `gui_textdlgs.rs`, `gui_mapproviderdlg.rs`, `gui_timedlgs.rs`, `gui_cleanupdlg.rs`, `gui_obstructionsdlg.rs`, `gui_databasedlgs.rs`, `gui_feedsettingsdlg.rs`, `gui_analysisjobs.rs`, `gui_watchlistdlg.rs`, `gui_planehistorydlg.rs`, `gui_crossinghistorydlg.rs`, `gui_trafficdlg.rs`, `gui_mapstationdlg.rs`, `gui_horizondlg.rs`, `gui_dialogs.rs`;
  - existing tests that use the old headings, buttons or fields are adapted in the task that changes them: `cleanup.rs`, `ui_feeds.rs`, `history_download.rs`, `crossing_history.rs`, `horizon.rs`, `traffic.rs`, `ui_stations.rs`, `maintenance_ui.rs`, `maintenance.rs`, `gui_optionsdlg.rs`, `gui_firstrunwizard.rs`, `gui_forms.rs`, `ui_analysis.rs`, `ui_multi.rs`, `app.rs`, `wizard.rs`, `tiles.rs`.
- **Docs:**
  - `docs/gui-reference/<Window>.allow.json` for each window that needs one;
  - `docs/gui-deviations.md`;
  - `docs/gui-reference/gaps.md`;
  - `docs/superpowers/plans/2026-11-26-gui-1to1-windows-outline.md`.

**Test reach.** Integration tests see only `pub` items. Each dialog's state and its `show` are `pub` on `airscout::ui::dialogs::*`, except where a task names another path: `DatabaseEditDlg` (the private `ViewState`/`show_view` of `db_maintenance.rs`) is reached only by driving the shell (Task 13). Hooks that exist only for tests are `#[doc(hidden)] pub fn`, like `OptionsDlg::coverage_has_tile_layer` (`options/mod.rs:724`). Rules that touch only `pub(crate)` items are unit tests in their module. Flows that go through the app (openers, service calls, job and service events) are tested through the real app frame (`AirScoutApp::for_test` and `frame`, `app/shell.rs:25-35,129`) with a public fake `Services`, the normal openers and events sent through `AppState::on_event` (`app/mod.rs:928`) or the `for_test` channel (`tests/gui_ref/shell.rs`, Task 2), not through state-only constructors.

---

### Task 1 — Dialog frame and key router

**Files**
- Create `crates/airscout/src/ui/forms/dialog.rs` (`pub mod dialog;` in `forms/mod.rs`).
- Modify `crates/airscout/src/ui/forms/widgets.rs` (single-line text fields register with the router), `docs/gui-deviations.md`.
- Test: create `crates/airscout/tests/gui_dialogframe.rs`.

**Interfaces** (`ui/forms/dialog.rs`)
- `pub struct DialogInput { pub close: bool, pub escape: bool, pub enter: bool }`.
  - `close`: the caption × was clicked, or the backdrop was clicked while `close_on_click_outside(true)`.
  - `escape`: Escape was routed to this dialog (rules below) and the dialog has a `CancelButton`.
  - `enter`: Enter was routed to this dialog and the dialog has an `AcceptButton`.
- `pub struct DialogClient { pub rect: Rect, pub designer: Vec2 }`. `rect` is the client the body draws in: at least `designer`, and the live resized size when `live_client(true)`.
- `#[doc(hidden)] pub struct DialogFrameInfo { pub outer: Rect, pub scroll_viewport: Rect, pub client: Rect, pub viewport: Rect }` and `#[doc(hidden)] pub fn last_frame(ctx: &egui::Context, id: &str) -> Option<DialogFrameInfo>`. `outer` is the modal frame, `scroll_viewport` the visible part of the scroll area, `client` the client rect, `viewport` `ctx.content_rect()`. Stored in context temp memory each pass, so tests measure the frame without changing any dialog's return type.
- `pub struct DesignerDialog<'a>`:
  - `pub fn new(id: &'a str, caption: &'a str, designer: Vec2) -> Self`.
  - `pub fn accept_button(self, yes: bool) -> Self` and `pub fn cancel_button(self, yes: bool) -> Self` (default `false`): whether the form has an `AcceptButton` or `CancelButton` (key table).
  - `pub fn close_on_click_outside(self, yes: bool) -> Self` (default `false`: a WinForms modal ignores clicks outside it).
  - `pub fn live_client(self, yes: bool) -> Self` (default `false`).
  - `pub fn show<R>(self, ctx: &egui::Context, body: impl FnOnce(&mut Ui, &DialogClient) -> R) -> (R, DialogInput)`.
- The body of `show` generalises the Options frame (`options/mod.rs:807-833`):
  - an `egui::Modal` with `Id::new(id)`, whose max size is bounded by the live viewport every pass;
  - a fixed caption row: `ui.heading(caption)` with a right-aligned "×" button (hover "Close"), untraced chrome like the wizard title;
  - `ScrollArea::both().id_salt((id, "scroll"))`;
  - `egui::Resize` with `default_size` and `min_size` = `designer`;
  - the client: `allocate_exact_size(designer)` by default; with `live_client(true)`, `allocate_exact_size(ui.available_size().max(designer))`, so dragging the Resize handle grows the client the body sees;
  - `trace::record_window(ui, client.rect)`, then `body(ui, &client)`.
  - `show` never calls `ModalResponse::should_close()`: its backdrop branch always closes and its Escape test reads the previous frame's top layer (egui `containers/modal.rs:84-88,151-162`).
- **Key router** (one per context, in temp memory). egui's `Memory::top_modal_layer` only records the modals *drawn* in the last pass, before the app has acted on a click (egui `containers/modal.rs:84`, `memory/mod.rs:652`), so the router does not decide on drawn layers alone. It also tracks logical transitions, and it decides a key only after the pass that follows the press:
  - Install: the first `DesignerDialog::show` or `message_box` call on a context installs one `ctx.on_begin_pass("dialog_router", ..)` callback (egui `context.rs:2355`; idempotent through a temp-memory flag). At the begin of pass P the callback closes the record of pass P−1. `ctx.memory(|m| m.top_modal_layer())` is then the top drawn modal of pass P−1 (egui `memory/mod.rs:1021-1024`); that covers every egui modal, also those not on the router (the Options and wizard frames, plain `egui::Modal`s).
  - Registration: every `DesignerDialog::show` and `message_box` records `(id, LayerId of its Modal area, accept, cancel, takes_keys)` for the current pass, in draw order; `message_box` has `takes_keys = false`. `pub fn note_single_line(ctx: &egui::Context, id: egui::Id)` records a focusable single-line field; every forms single-line text widget calls it. A multi-line `TextEdit` never calls it.
  - The record of pass P: `stack(P)`, the ordered registered `(id, layer)` list, with a foreign marker on top when egui's top modal layer of P is not the last registered layer; and `transition(P)`, true when any of these happened in P: a pointer button was pressed or released (this covers every button click, also one that queues a dialog for the next pass, closes the top one, or closes and reopens one under the same id); a widget was clicked by keyboard (egui's key-to-click on a focused button); the frame gave `close` (×, backdrop) or a delivered key; a `message_box` returned an answer; or `pub fn note_transition(ctx: &egui::Context)` was called (for a dialog opened or closed by anything that is not input of that pass; Phase 5 needs it nowhere, since every such dialog appearing changes `stack`).
  - Capture, at the begin of pass N (the press is in pass N's input). Let `top` be the top of `stack(N−1)`. Nothing is captured, and both keys stay in the input for the layer's own handling, when `top` is foreign or absent (Options, the wizard, another egui modal, no modal) or when a popup is open (`egui::Popup::is_any_open(ctx)`, which at the begin of pass N reflects pass N−1): an open popup owns both Escape and Enter, also one that closes in pass N. Otherwise:
    - Escape is consumed (`consume_key(Modifiers::NONE, Key::Escape)`) and captured as `(Escape, top, N)`.
    - Enter is consumed and captured as `(Enter, top, N)` when no widget has focus or the focused id was noted by `note_single_line` in pass N−1. Enter on a focused button is not consumed, so egui's own key-to-click (`egui/src/context.rs:1761`) presses only that button; that is the button's own click, not a routed key, and pass N is a transition.
    - A capture calls `ctx.request_repaint()`, so the next passes run.
  - Delivery, at the begin of pass N+2, when the records of N and N+1 are closed: a captured `(key, layer, N)` is delivered to `layer` only when `stack(N−1) == stack(N) == stack(N+1)` with `layer` on top of all three, `transition(N)` and `transition(N+1)` are both false, and no popup is open. Otherwise it is dropped. So a key acts on nothing when, around its press, a dialog opened (also one queued by a click and first drawn one pass later), closed, was reopened under the same id, answered, or a popup opened; a dialog under another one never gets a key. A dialog that an asynchronous event opens after pass N+1 appears over a key that was already decided, as with a key pressed just before that dialog appears.
  - `DesignerDialog::show` gives `escape` (with a `CancelButton`) or `enter` (with an `AcceptButton`) in the pass in which its layer receives a delivered key. `message_box` never acts on a delivered key (Decision 6). A delivered key whose dialog is not drawn in that pass lapses.
  - A backdrop click gives `close` only with `close_on_click_outside(true)`.
- `pub enum MsgButtons { Ok, YesNo }`, `pub enum MsgAnswer { Ok, Yes, No }` and `pub fn message_box(ctx: &egui::Context, id: &str, title: &str, text: &str, buttons: MsgButtons) -> Option<MsgAnswer>`: a modal on the same router, title as heading, the text wrapped, the buttons centred. It has no ×. Escape and Enter are never routed to it (Decision 6: a Win32 `MB_YESNO` has no Cancel, and Enter must not delete); a focused button still takes Enter through egui. A backdrop click does nothing.

- [ ] **Step 1 — Write the failing tests** in `gui_dialogframe.rs`. They draw synthetic `DesignerDialog`s through `egui_kittest::Harness` (no production dialog yet):
  - `escape_goes_only_to_the_top_dialog`: A (cancel) under B (cancel), both open for two passes. One Escape gives B `escape` exactly once, in the second pass after the press, and A none.
  - `key_in_the_opening_pass_is_dropped`: A (cancel) is top; in the pass of an Escape press a click in A opens B (cancel) in the same pass. Neither gets `escape` in that pass or the next three; a new Escape three passes later goes to B.
  - `key_with_a_deferred_opener_is_dropped`: A (cancel) is top; in the pass of an Escape press a click in A only queues B, which is first drawn in the next pass. Neither A nor B gets `escape` in the next three passes.
  - `key_in_the_closing_pass_is_dropped`: B (cancel) over A (cancel); in the pass of an Escape press a click on a button of B closes B. A gets no `escape` in that pass or the next three.
  - `key_while_the_same_layer_reopens_is_dropped`: B (cancel) over A; in the pass of an Escape press a click on B's button closes B and opens a new B under the same id. Neither B gets `escape` in the next three passes; a later Escape goes to the new B once.
  - `key_while_an_event_opens_a_dialog_is_dropped`: A (cancel) is top; in the pass after an Escape press, with no input, the test opens B (cancel) as a job event would. Neither gets `escape`.
  - `double_escape_acts_once`: B over A; Escape in two consecutive passes: B gets `escape` once and A none.
  - `enter_on_focused_button_in_the_opening_pass`: A (accept) with a focused button "Open B". Enter clicks it once, B opens, and neither A nor B gets `enter`.
  - `enter_on_focused_button_in_the_closing_pass`: B (accept) with a focused button "Close" over A (accept). Enter closes B once; A gets no `enter`.
  - `enter_with_nothing_focused_in_the_closing_pass_is_dropped`: B (accept) over A (accept), nothing focused; in the pass of an Enter press a click closes B. A gets no `enter`.
  - `foreign_modal_on_top_blocks_routing`: a plain `egui::Modal` over A. Escape and Enter give A nothing, and the plain modal's `should_close()` still sees the Escape (the key stays in the input).
  - `escape_with_open_popup_closes_only_the_popup`: a `ComboBox` in A is open. Escape closes the popup (`ComboBox::is_open` false) and A gets no `escape`.
  - `enter_while_a_popup_closes_is_not_routed`: A (accept) with an open `ComboBox`; in the pass of an Enter press, with nothing focused, the popup closes (a click on one of its entries). A gets no `enter` in the next three passes.
  - `enter_on_focused_button_presses_only_that_button`: A (accept) with a focused second button. Enter clicks that button once and A gets no `enter`.
  - `enter_in_multiline_editor_is_a_newline`: the editor text gains `\n`, A gets no `enter`.
  - `enter_in_single_line_field_is_accept`: a forms single-line field has focus; A gets `enter`.
  - `backdrop_click_closes_nothing_unless_enabled`: A default ignores a backdrop click; C with `close_on_click_outside(true)` gets `close`.
  - `close_button_gives_close`: the × gives `close` on a dialog with neither button.
  - `message_box_ignores_escape_enter_and_backdrop`: a YesNo box over A. Escape, Enter (nothing focused) and a backdrop click leave it open and give A nothing; a click on "No" gives `Some(MsgAnswer::No)` once.
  - `live_client_follows_the_resize_handle`: with `live_client(true)` a drag of the Resize corner by (+100, +80) grows `last_frame(..).client` by that much; without it the client stays `designer`.
  - `frame_fits_the_viewport`: at 900×600 a 1008×729 dialog has `outer` inside `viewport`, and `scroll_viewport` is smaller than `client`.
- [ ] **Step 2 — Run** `cargo test -p airscout --locked --test gui_dialogframe` after Step 3a. Expect FAIL on the routing and client assertions.
- [ ] **Step 3a — Interfaces.** Add the module with the signatures above (`note_transition` and `note_single_line` included) and a stub router that delivers every key at once to the top dialog of the previous pass (the old behaviour of `ModalResponse::should_close`).
- [ ] **Step 3b — Implement** the router and the frame as specified. Add D-051 (Decision 1).
- [ ] **Step 4 — Run** the Step 2 command and the per-task gates. Expect PASS.
- [ ] **Step 5 — Commit** with `git commit -S -m "feat(gui): designer dialog frame with a stack-wide key router"`.

### Task 2 — Fidelity adapters

**Files**
- Modify `crates/airscout/src/ui/forms/trace.rs` (painted text fit), `crates/airscout/src/ui/forms/widgets.rs` and `crates/airscout/src/ui/options/fields.rs:311` (`fitted_wrapped_label` records its fit), `crates/airscout/src/tiles.rs` (map probe), `crates/airscout/src/app/mod.rs` (tile provider override), `crates/airscout/src/ui/options/mod.rs:464` and `crates/airscout/src/app/dialogs.rs` (`OptionsDlg::with_tile_provider`, passed when Options opens; read by the station map from Task 23 on), `crates/airscout/src/app/shell.rs:300-360` (`RootApp::frame`), `crates/airscout/tests/gui_ref/{mod,fidelity}.rs`.
- Create `crates/airscout/tests/gui_ref/{dialog,shell,adapters}.rs`.
- Test: `crates/airscout/tests/gui_fidelity.rs` (adapter cases), `gui_optionsdlg.rs` and `gui_firstrunwizard.rs` unchanged and passing.

**Interfaces**
- `trace.rs`:
  - `pub struct Fit { pub name: String, pub painted: Rect, pub rows: usize, pub elided: bool, pub hover: Option<String> }`.
  - `pub fn record_fit(ui: &egui::Ui, name: &str, painted: Rect, rows: usize, elided: bool, hover: Option<&str>)` and `pub fn take_fits(ctx: &egui::Context) -> Vec<Fit>`, in their own temp vector; `Entry` stays unchanged.
  - `label`, `label_truncated`, `button`, `checkbox`, `radio`, the `group_box` title and `fitted_wrapped_label` record the rect of the galley they painted, its row count, whether it was elided, and their hover text. A trace rect stays the requested allocation (`trace.rs:27-34`).
- `fidelity.rs`:
  - `assert_designer_rects` accepts root controls: for a control whose Designer parent is `$this`, the entry path must be empty (as `trace::record_window` and `compare` expect, `trace.rs:79-84`, `fidelity.rs:558-572`), and the parent rect is the `$this` container entry. Nested controls keep today's rule (`path.last() == parent`). A control with a null Designer location or size panics with "`<name>` has no Designer rect; use assert_runtime_rect" instead of unwrapping (`fidelity.rs:1124-1155`).
  - `pub fn assert_runtime_rect(trace: &[Entry], name: &str, path: &[&str], expected: Rect)`: drawn once, at `path`, at `expected` within 0.5 pt. Used for status labels (null Designer location), Rust-only controls and runtime-placed groups.
  - `pub fn assert_window_in_state(window: &str, trace: &[Entry], hidden: &[&str])`: `assert_window` for a state in which the named checked controls are hidden at runtime (Horizon Map mode). Each named control must be absent; its `Missing` mismatch is expected; every other mismatch fails as in `assert_window`.
- `gui_ref/dialog.rs`:
  - `pub const RENDER_SETTINGS: [(Vec2, f32); 3]` = 1366×768 @1, 900×600 @1, 900×600 @2.
  - `pub fn dialog_harness<S: 'static>(state: S, size: Vec2, ppp: f32, draw: impl FnMut(&egui::Context, &mut S) + 'static) -> Harness<'static, S>`.
  - `pub fn settled<S>(h: &mut Harness<'static, S>) -> (Vec<Entry>, Vec<Fit>)`: runs until stable, then the last pass's trace and fits.
  - `pub fn rect_of(t: &[Entry], name: &str) -> Rect`, `pub fn inside(inner: Rect, outer: Rect) -> bool`.
  - `pub fn drag<S>(h: &mut Harness<'static, S>, from: Pos2, to: Pos2)`: pointer down, moves, up (the `gui_splash.rs:106` event pattern).
  - `pub fn fit_failures(window: &str, trace: &[Entry], fits: &[Fit], overlap_exceptions: &[(&str, &str)]) -> Vec<String>`. Rules: `painted` lies inside its entry rect; `rows == 1` unless the Designer control is at least two text lines high (height ≥ 26 pt) or is a wrapped label by design; an elided text has `hover == Some(full text)`; no two sibling rects overlap by more than 1 pt unless the pair is in `overlap_exceptions`.
- `gui_ref/adapters.rs`: `pub struct DialogObservation { pub window: &'static str, pub trace: Vec<Entry>, pub fits: Vec<Fit>, pub frame: DialogFrameInfo }` and the type `pub type Adapter = fn(size: Vec2, ppp: f32) -> DialogObservation`. Each dialog task adds `pub fn observe_<window>(size: Vec2, ppp: f32) -> DialogObservation`, which builds the dialog's harness its own way (its own state type) and returns the common observation. This replaces one `fn(&mut Harness)` table over a single state type.
- App seams (`#[doc(hidden)]`):
  - `AppState::tile_provider_override: Option<TileProvider>`. `pub fn dialog_tile_provider(&self) -> TileProvider` returns it, else `tiles::provider_by_name(&settings.gui.map_provider, key)`. Every dialog map takes its provider from here at open: Traffic and Horizon from `AppState`, MapStation through `OptionsDlg::with_tile_provider(p)` when Options opens. No dialog has its own `set_tile_provider` hook.
  - `tiles::MapProbe { pub name: String, pub url: String, pub cached_only: bool }`, `pub fn record_map_probe(ctx: &egui::Context, name: &str, provider: &TileProvider, cached_only: bool)` and `pub fn take_map_probes(ctx: &egui::Context) -> Vec<MapProbe>`. Every dialog map calls `record_map_probe` in each pass in which it calls walkers' `Map::show`. `cached_only` is true for a layer built by `tiles::cached_tile_layer`.
  - `RootApp::frame(&mut self, ui: &mut Ui) -> Option<CleanupOutcome>`: the body of `RootApp::ui` (`app/shell.rs:331-360`) without `std::process::exit`; `ui` calls it and exits on `Abort` as today. This puts the startup Cleanup on a drawable test path.
- `gui_ref/shell.rs`:
  - `pub struct CountingServices` implementing `airscout::app::Services`: records every call with its arguments into a shared `Rc<RefCell<Calls>>`. `Calls::network()` counts the calls listed in `pub const NETWORK: &[&str]`: `start_feed`, `check_news`, `request_qrz_lookup`, `start_background`, `restart_background`, `start_integrations`, `set_web_settings`, `run_analysis` with `AnalysisJob::Download(_)`, and `run_maintenance` with a job that downloads (`MaintenanceJob::Coverage` and the elevation downloads), classified by an exhaustive `match` over `MaintenanceJob` and `AnalysisJob` without a wildcard arm, so a new variant must be classified. `Calls::local_jobs()` lists the other job calls (`run_analysis`, `run_maintenance`, `load_stations`, `request_options_station_details`, and `request_point_elevation` once Task 21 adds it) in order.
  - `Calls::mark(&mut self)` and `Calls::since_mark(&self) -> Calls`: the action boundary. A route counts only the calls after its opener's action, so the setup (opening Options, which reads the database sizes and station details) is not counted.
  - `pub struct Shell { pub harness: Harness<'static, AirScoutApp>, pub calls: Rc<RefCell<Calls>>, pub events: Sender<ServiceEvent>, pub data_dir: TempDir }` and `pub fn shell(settings: Settings, size: Vec2) -> Shell`: an `AirScoutApp::for_test` around an `AppState` with `CountingServices`, a temp data directory with its tile cache directory, a cold `tiles::open_store` as `map_store`, drawn with `AirScoutApp::frame`. So the openers and the job and service events run their normal code, the dialogs and the analysis panel included.
  - `CountingServices` records the job id with each `run_maintenance` and `run_analysis` call, and `Calls::last_maintenance(&self, f: impl Fn(&MaintenanceJob) -> bool) -> Option<u64>` returns the id of the last matching job. `Shell::answer(&mut self, id: u64, event: JobEvent)` sends `ServiceEvent::Job { id, event }` through `events` and runs the harness until it settles. Fakes only record: every job a route depends on is answered this way, never assumed.
  - `Shell::open_options(&mut self, tab: OptionsTab)`: the common setup of every route through Options. It opens Options through `AppState::open_options_dlg`, whose opener queues `run_maintenance(Sizes)` (`app/dialogs.rs:47-69`, `request_sizes`), answers that job with a synthetic `JobEvent::Sizes`, which ends it and frees the maintenance slot (`app/maintenance.rs:86-98` refuses every other job while `maint.running` is set; any non-progress event of the running job clears it, `:430-434`), switches to `tab`, and runs until settled, so the requests the tab makes on entry (the station details of the Stations tab) are part of the setup. A route calls `calls.mark()` only after it.
  - `pub fn root_shell(settings_path: PathBuf, data_dir: PathBuf, size: Vec2) -> Harness<'static, RootApp>`: `RootApp::with_cleanup` drawn with `RootApp::frame`. It reaches the startup path only; the Cleanup worker runner is tested on a dialog harness (Task 10), because `RootApp::cleanup` is private (`app/shell.rs:300`).
  - `pub struct TileServer { pub url: String, pub hits: Arc<AtomicUsize> }` and `pub fn tile_server() -> TileServer`: a `TcpListener` on `127.0.0.1:0` that counts accepted connections and answers 404, with `url` = `http://127.0.0.1:<port>/{z}/{x}/{y}.png`. `TileServer::provider(&self) -> TileProvider` names it, for `tile_provider_override`.

- [ ] **Step 1 — Write the failing tests** in `gui_fidelity.rs`:
  - `designer_rects_accept_root_child_and_docked`: a trace of `PlaneFeedSettingsDlg` with `gb_Properties` at the root (empty path), `pg_Main` docked Fill inside it, and `lbl_Info` inside `gb_Info` passes.
  - `designer_rects_reject_wrong_root_path`: the same root control with path `["$this"]` fails.
  - `null_location_points_to_runtime_rect`: `assert_designer_rects("WatchlistDlg", .., &["tsl_Watchlist_Main"])` panics with the "use assert_runtime_rect" message; `assert_runtime_rect` passes for it.
  - `window_in_state_expects_only_the_hidden_controls`: a Horizon trace without `gb_Elevation` and `gb_Distance` passes `assert_window_in_state(.., &["gb_Elevation", "gb_Distance"])` and fails when `gb_Parameter` is also missing.
  - `fit_failures_report_wrap_elide_and_overlap`: synthetic fits for a wrapped one-line label, an elided label without hover, and two overlapping buttons give three failures; an elided label with its full hover gives none.
  - `tile_server_counts_connections`: a positive control that builds `tiles::tile_layer` for the `TileServer` provider in a harness, runs frames for up to 2 s, and sees at least one hit. It proves the counter that later tasks expect to stay at zero.
  - `map_probe_names_the_provider`: a harness map that calls `record_map_probe` gives one probe with the `TileServer` URL; `take_map_probes` empties the list.
  - `calls_since_mark_counts_only_the_action`: two `load_stations` calls, `mark`, one `run_analysis(PlaneLists)`: `since_mark().local_jobs()` holds only the last call; `network()` of a `start_feed` after the mark is 1.
  - `shell_draws_the_app_frame`: `shell(..)` with default settings runs 3 passes without panicking and its `data_dir` holds the tile cache directory.
  - `open_options_frees_the_maintenance_slot`: after `open_options(OptionsTab::Database)`, `state.maint.running` is `None` and the calls hold one `Sizes` job; after `mark()` the Stations maintenance button queues exactly `run_maintenance(Tables(Stations))` (not refused as "a maintenance job is running"). After `open_options(OptionsTab::Stations)` the tab's station details request lies before a following `mark()`, and 5 more passes add no call after it.
  - `root_shell_draws_cleanup`: the root shell shows the "AirScout Cleanup" caption text and returns `None` from `frame` until a button is pressed.
  - *(preservation)* `gui_optionsdlg.rs` and `gui_firstrunwizard.rs` run unchanged.
- [ ] **Step 2 — Run** `cargo test -p airscout --locked --test gui_fidelity --test gui_optionsdlg --test gui_firstrunwizard --test cleanup` after Step 3a. Expect FAIL on the root-path, null-location, state, fit, probe and mark assertions.
- [ ] **Step 3a — Interfaces.** Add the signatures with stubs.
- [ ] **Step 3b — Implement** as specified.
- [ ] **Step 4 — Run** the Step 2 command and the per-task gates. Expect PASS.
- [ ] **Step 5 — Commit** with `git commit -S -m "test(gui): fidelity adapters for root paths, runtime rects, states and painted text fit"`.

### Task 3 — Status strip, percentage field and module boundaries

A pure extraction: no visible behaviour changes.

**Files**
- Modify `crates/airscout/src/ui/forms/widgets.rs`, `crates/airscout/src/ui/dialogs/wizard/frame.rs:174-188`, `crates/airscout/src/ui/options/map.rs:108,620,707-730`, `crates/airscout/src/ui/options/mod.rs:9-12`.
- Test: `crates/airscout/tests/gui_forms.rs`; `gui_firstrunwizard.rs` and `gui_optionsdlg.rs` unchanged.

**Interfaces**
- `widgets::status_strip(ui: &mut Ui, strip: &str, label: &str, text: &str, rect: Rect)`. The body moves from `wizard/frame.rs:175-188`: the top hline, `trace::scope(strip)`, `label_truncated(label)` at `rect.min + (4, 2.5)`, 17 pt high, and the full text as hover text when it is not empty. The wizard calls it with `("ss_Main", "tsl_Status", &st.status, ss)`. A dialog places the strip docked Bottom at `[0, h−22] w×22` of its client.
- `PercentageControl` (`PercentageControl.cs:19-23`, `Text = Value.ToString("0%")`):
  - `pub fn percentage_field(ui: &mut Ui, name: &str, value: &mut f32, rect: Rect) -> Response`, moved from `options/map.rs:707`, now drawn through the two functions below: it shows `percent_text(*value)`, and a typed text is parsed by `parse_percent`. The parse result is clamped to `0..=1` in `f64` before the conversion to `f32`, so a huge finite number cannot overflow; a typed text that does not parse leaves `*value` unchanged. An untouched field never writes `*value`, also when the stored value lies outside the range. Options `ud_Options_Map_Opacity` (`map.rs:108`) and `pc_Options_UserSupplied_Opacity` (`map.rs:620`) call it.
  - `pub fn percent_text(v: f32) -> String` = `format!("{}%", (f64::from(v) * 100.0).round())`: in `f64`, as the widget formats today (`map.rs:720-722` widens the value before multiplying), so values near a half percent render as today. Rust `round` rounds half away from zero, like .NET's "0%".
  - `pub fn parse_percent(text: &str) -> Option<f64>`: today's interpretation, unchanged (`map.rs:722-727`): trimmed; with a `%` suffix the number before it divided by 100 ("30%" and "30 %" give 0.3); without it the bare number is the fraction ("0.3" gives 0.3, "30" gives 30.0, which the field then clamps to 1.0). A non-finite result ("NaN", "inf", "1e400") and anything that does not parse give `None`.
- Module boundaries for the dialog tasks: `options/mod.rs` declares `pub(crate) mod fields;` and `pub(crate) mod info;` (today private, `options/mod.rs:9-12`). The members the dialogs use are `pub(crate)`: `fields::fitted_wrapped_label`, `fields::whole_number`, `info::LICENSE` (already `pub`). `stations` is already `pub mod`. The settings type is `as_settings::GuiSettings` (re-exported at `as-settings/src/lib.rs:21` from the private `gui` module, `gui.rs:87`); the anchoring function is `forms::geometry::anchored`.

- [ ] **Step 1 — Write the failing tests** in `gui_forms.rs`:
  - `percent_text_rounds_like_dotnet`: `percent_text(0.3) == "30%"`, `percent_text(0.125) == "13%"`, `percent_text(1.0) == "100%"`, and the half-percent boundary `percent_text(0.285) == "28%"` (the `f32` 0.285 is 0.28499999…; an `f32` product would round to 29).
  - `parse_percent_keeps_todays_forms`: "30%" and "30 %" give `Some(0.3)`, "0.3" gives `Some(0.3)`, "30" gives `Some(30.0)`; "abc", "NaN", "inf" and "1e400" give `None`.
  - `percentage_field_edits_through_the_parser`: in a harness, typing "45%" into the field sets the model to 0.45; typing the bare "30" sets 1.0 (today's fraction reading, clamped); typing "1e39" sets 1.0 without overflow; typing "x" leaves the value; a stored 1.7 shown untouched stays 1.7.
  - *(preservation)* the wizard status strip and both Options opacity controls keep their traces (`gui_firstrunwizard.rs`, `gui_optionsdlg.rs`); `options_map_opacity_bare_number_is_a_fraction` in `gui_optionsdlg.rs` types "30" into `ud_Options_Map_Opacity` through the Options dialog and saves 1.0, before and after the move.
- [ ] **Step 2 — Run** `cargo test -p airscout --locked --test gui_forms --test gui_firstrunwizard --test gui_optionsdlg` after Step 3a. Expect FAIL in `percent_text_rounds_like_dotnet`, `parse_percent_keeps_todays_forms` and `percentage_field_edits_through_the_parser` on their assertions, because the Step 3a stubs return `String::new()` and `None`; the preservation cases pass.
- [ ] **Step 3a — Interfaces.** Add `status_strip`, `percentage_field`, `percent_text` and `parse_percent` with stubs (`percent_text` returns `String::new()`, `parse_percent` returns `None`), widen the modules, and leave the old drawing code in place.
- [ ] **Step 3b — Implement** by moving today's code into the new functions with its behaviour unchanged, and point the wizard and both Options controls at them. Under `## PercentageControl` in `gaps.md`, add the note "Reusable `widgets::percentage_field`".
- [ ] **Step 4 — Run** the Step 2 command and the per-task gates. Expect PASS.
- [ ] **Step 5 — Commit** with `git commit -S -m "refactor(gui): shared status strip and percentage field"`.

### Task 4 — License, Copyright and Disclaimer dialogs

**Files**
- Create `crates/airscout/src/ui/dialogs/text_dlgs.rs` (`pub mod text_dlgs;` in `dialogs/mod.rs`).
- Modify `crates/airscout/src/ui/options/mod.rs:1113-1122,1249-1270`, `crates/airscout/src/ui/dialogs/disclaimer.rs`, `docs/gui-deviations.md`, `docs/gui-reference/gaps.md`.
- Test: create `crates/airscout/tests/gui_textdlgs.rs`; add `observe_license_dlg`, `observe_elevation_copyright_dlg`, `observe_plane_feed_disclaimer_dlg` to `gui_ref/adapters.rs`; modify `ui_feeds.rs`, `gui_optionsdlg.rs`, `maintenance_ui.rs`, `gui_firstrunwizard.rs` where they look for the old "License" heading, the `text_window` Close button or the "Disclaimer: …" heading.

**Interfaces**
- `text_dlgs.rs`:
  - `pub fn license(ctx: &egui::Context) -> bool` returns true when closed. Caption "LicenseDlg", client 623×722 (`LicenseDlg.Designer.cs`). `rtb_License` `[12,12]` 599×659: a read-only scroll box with `options::info::LICENSE` (the C# reads the `license` file, `LicenseDlg.cs:19-33`). `btn_Options_License_OK` "Close" `[266,687]` 75×23 closes; so does the ×. No Accept or Cancel button.
  - `pub fn elevation_copyright(ctx: &egui::Context, model: ElevationModel) -> bool`. Caption `format!("{} Copyright Information", model.dir_name())` (`OptionsDlg.cs:1465`), client 1077×253. `rtb_Copyright` docked Fill: read-only, no border, `model.copyright()`, each line centred (`ElevationCopyrightDlg.cs:19-29`). No buttons; `close_on_click_outside(true)`, because the C# `Leave` closes it.
  - The read-only rich-text boxes are recorded with `trace::scope(name, rect)`. They are not checked kinds.
- `OptionsDlg::show_texts` (`options/mod.rs:1113-1122`) calls these two dialogs, and `text_window` (`:1249`) is removed.
- `DisclaimerDlg::show` on the frame (accept and cancel buttons set):
  - `pub caption: String`, default "Plane Feed Disclaimer" (Task 8 sets another caption). Client 482×288.
  - `tb_DisclaimerText` `[12,12]` 454×210: read-only scroll box on `visuals.extreme_bg_color` (C# `BackColor = White`, `PlaneFeedDisclaimerDlg.Designer.cs:56-67`).
  - `btn_DeepLinkDlg_Accept` "Accept" `[135,253]` and `btn_DeepLinkDlg_Decline` "Decline" `[231,253]`, both 75×23.
  - Enter means Accept; Escape and × mean Decline. The feed name is no longer shown, as in the C#.

- [ ] **Step 1 — Write the failing tests** in `gui_textdlgs.rs`:
  - `license_dlg_matches_designer`: at every `RENDER_SETTINGS`, `assert_window("LicenseDlg", ..)`, `assert_designer_rects` for `rtb_License` and `btn_Options_License_OK`, `fit_failures` empty, the caption "LicenseDlg" shown; at 900×600 `btn_Options_License_OK` is reachable by scrolling (`scroll_to_me`, then its rect lies inside `last_frame(..).scroll_viewport`).
  - `license_close_and_keys`: Close returns true and so does ×; Escape and Enter leave it open.
  - `copyright_dlg_matches_designer`: `assert_window("ElevationCopyrightDlg", ..)`; the `rtb_Copyright` trace rect equals the client; the caption is "GLOBE Copyright Information"; the first line of `ElevationModel::Globe.copyright()` is shown.
  - `copyright_closes_on_click_outside`: a backdrop click closes it; Escape does not.
  - `disclaimer_dlg_matches_designer`: `assert_window("PlaneFeedDisclaimerDlg", ..)`, `assert_designer_rects` for its three controls, caption "Plane Feed Disclaimer".
  - `disclaimer_keys`: Enter gives `Accept`; Escape and × give `Decline`; a backdrop click gives `Open`.
  - `options_license_button_opens_the_dialog`: through `AppState::open_options_dlg`, the License button shows "LicenseDlg" and Close returns to Options.
- [ ] **Step 2 — Run** `cargo test -p airscout --locked --test gui_textdlgs --test ui_feeds --test gui_optionsdlg --test gui_firstrunwizard --test maintenance_ui` after Step 3a. Expect FAIL on captions, rects and keys.
- [ ] **Step 3a — Interfaces.** Add `text_dlgs.rs` with the signatures; they still draw the old text window.
- [ ] **Step 3b — Implement.** Add D-052 (dialog runtime texts), starting with the `ElevationCopyrightDlg` caption; later tasks extend it. Repoint the `LicenseDlg` and `PlaneFeedDisclaimerDlg` rows of `gaps.md`.
- [ ] **Step 4 — Run** the Step 2 command and the per-task gates. Expect PASS.
- [ ] **Step 5 — Commit** with `git commit -S -m "feat(gui): license, copyright and disclaimer dialogs on the designer frame"`.

### Task 5 — Map provider terms and the provider list

**Files**
- Create `crates/airscout/src/ui/dialogs/map_provider.rs` and `docs/gui-reference/MapProviderDlg.allow.json`.
- Modify `crates/as-settings/src/gui.rs:88,219,260` (the new field next to `map_provider`, in the redacting `Debug`), `crates/airscout/src/ui/options/{map,mod}.rs`, `docs/gui-deviations.md`.
- Test: create `crates/airscout/tests/gui_mapproviderdlg.rs`; add `observe_map_provider_dlg`; modify `gui_optionsdlg.rs`.

**C# behaviour.**
- Entering the Map tab lists all providers when `Map_Provider_Accepted` is set, and otherwise only "None" and "OpenStreetMap"; then it selects the stored provider (`OptionsDlg.cs:1194-1210`).
- Every drop-down of `cb_Options_Map_Provider` while the terms are not accepted shows `MapProviderDlg` from the combo's `DropDown` handler, and the list then drops down (`:1244-1277`). On OK it stores a string built from the Windows `ProductId`, the UTC time and the Windows user name, and loads the full list. On Cancel it stores "" and the short list stays the data source.
- The dialog: `richTextBox1` `[12,12]` 454×210, read-only, white. Its resx text is the Great Maps terms, quoted in Decision 2. `btn_MapProviderDlg_Accept` "Accept" `[148,258]` and `btn_MapProviderDlg_Decline` "Decline" `[246,258]` are 75×23 (`MapProviderDlg.Designer.cs:52-75`).

**Interfaces**
- `GuiSettings::map_provider_accepted: bool`, `#[serde(default)]` (false).
- `map_provider.rs`:
  - `pub const TERMS: &str`: the resx text verbatim.
  - `pub enum MapProviderResult { Open, Accept, Decline }`.
  - `pub fn show(ctx: &egui::Context) -> MapProviderResult`: caption "Map Provider - Term of Use", accept and cancel buttons. Enter means Accept; Escape and × mean Decline.
  - Decision 2 adds the Rust-only `lbl_MapProviderDlg_Port` at `[12,287]` 454×24 (wrapped small label, below the buttons so it trails the originals) with "AirScout-RS draws its maps with the walkers library, not with Great Maps." The client grows from 478×293 to 478×317.
- `options/map.rs`:
  - `pub(crate) fn provider_choices(accepted: bool, stored: &str, all: &[TileProvider]) -> Vec<String>`. Accepted: all names, plus `stored` when it is not among them. Not accepted: "OpenStreetMap", plus `stored` when it is non-empty and differs. A stored name that `tiles::providers` does not know (such as `tiles::THUNDERFOREST_NAME` without a key) is listed and stays selected; the map falls back as `provider_by_name` does today.
  - The reset of an unknown provider to `list[0]` (`map.rs:68-74`) goes.
  - The combo's opening click while `!draft.gui.map_provider_accepted` does not open the list; it sets `OptionsDlg::map_provider_dlg = true`. On the dialog's answer the combo popup opens with `egui::Popup::open_id(ctx, combo_id.with("popup"))`, the id egui's `ComboBox` uses for its popup (egui `containers/combo_box.rs:326-334`). After Accept it lists `provider_choices(true, ..)`; after Decline `provider_choices(false, ..)`, so the short list stays reachable. Every later opening click while not accepted shows the terms again.
  - Accept sets `draft.gui.map_provider_accepted = true`, written on the outer OK like every Options edit. Decline changes nothing.
- Test hooks on `OptionsDlg`: `#[doc(hidden)] pub fn map_provider_choices(&self) -> Vec<String>`, `#[doc(hidden)] pub fn map_provider_dlg_open(&self) -> bool`, `#[doc(hidden)] pub fn map_provider_combo_id(&self) -> egui::Id`.

- [ ] **Step 1 — Write the failing tests** in `gui_mapproviderdlg.rs`:
  - `map_provider_dlg_matches_designer`: at every `RENDER_SETTINGS`, `assert_window("MapProviderDlg", ..)` with the allowlist, `assert_designer_rects` for its three Designer controls, `assert_runtime_rect` for `lbl_MapProviderDlg_Port`, `fit_failures` empty.
  - `map_provider_keys`: Enter gives Accept; Escape and × give Decline.
  - `provider_list_is_short_until_accepted`: with a Thunderforest key set, not accepted, stored "OpenStreetMap": the choices are `["OpenStreetMap"]`. Accepted: the names of `tiles::providers(key)` in order.
  - `every_dropdown_shows_the_terms_until_accepted`: on the Map tab, a click on the combo opens the dialog and no list. Decline: the popup opens with the short list (`ComboBox::is_open`), and choosing "OpenStreetMap" in it works; the next click opens the dialog again. Accept: the popup opens with the full list; the next click opens the list directly.
  - `unknown_stored_provider_survives_the_map_tab`: stored `THUNDERFOREST_NAME`, no key, not accepted. Open Options, enter the Map tab, run 5 passes, press OK: the saved `map_provider` is unchanged and the combo shows it. (Fails today: `map.rs:68-74` resets it.)
  - `restricted_known_provider_survives_the_map_tab`: the same with stored "OpenTopoMap" (known, outside the short list).
  - `accept_stores_only_the_flag`: the saved settings after Accept and OK differ from those before only in `gui.map_provider_accepted`.
  - `old_settings_load_with_flag_false`: a TOML without the key loads with `false`.
- [ ] **Step 2 — Run** `cargo test -p airscout --locked --test gui_mapproviderdlg --test gui_optionsdlg --test web_api` after Step 3a. Expect FAIL in the survival, list and drop-down cases.
- [ ] **Step 3a — Interfaces.** Add the field, the module and the hooks; the combo keeps today's behaviour.
- [ ] **Step 3b — Implement.** Add `lbl_MapProviderDlg_Port` `extra` (D-053) to `MapProviderDlg.allow.json`. Add D-053 (Decision 2). Set both `gaps.md` rows to `ok ui/dialogs/map_provider.rs:<line>`.
- [ ] **Step 4 — Run** the Step 2 command and the per-task gates. Expect PASS.
- [ ] **Step 5 — Commit** with `git commit -S -m "feat(gui): map provider terms dialog and the accepted provider list"`.

### Task 6 — SetTimeDlg and the shared TimeField

**Files**
- Create `crates/airscout/src/ui/forms/time_field.rs` (`pub mod time_field;` in `forms/mod.rs`).
- Modify `crates/airscout/src/ui/dialogs/{set_time,mod}.rs`, `docs/gui-deviations.md`.
- Test: create `crates/airscout/tests/gui_timedlgs.rs`; add `observe_set_time_dlg`; modify `app.rs`.

**Interfaces**
- `time_field.rs` (Decision 3), used by Tasks 6, 8 and 20:
  - `pub struct TimeField { stored: DateTime<Utc>, text: String, edited: bool, format: &'static str }`.
  - `pub fn new(stored: DateTime<Utc>, format: &'static str) -> Self`; `text` starts as `stored.format(format)`.
  - `pub fn value(&self) -> Option<DateTime<Utc>>`: `Some(stored)` while not edited (seconds kept); the parsed text when edited (seconds 0; a date-only format gives 00:00:00); `None` when edited text does not parse.
  - `pub fn edited(&self) -> bool`.
  - `pub fn show(&mut self, ui: &mut Ui, name: &str, rect: Rect, enabled: bool) -> Response`: a single-line forms text field (registers with the router), traced as `Kind::Text`; edited text that does not parse shows the hover "Enter the time as <format in C# notation>".
  - Formats: `pub const MINUTES: &str = "%Y-%m-%d %H:%M"` (C# "yyyy-MM-dd HH:mm"), `pub const DATE: &str = "%Y-%m-%d"`.
- **`SetTimeDlg`** (caption "SetTimeDlg", client 392×174, accept button only):
  - `label1` `[52,9]` 292×45, wrapped through `fields::fitted_wrapped_label`.
  - `cb_Time_Online` `[70,66]` 229×17.
  - `dtp_SetTimeDlg_Start` `[129,98]` 125×20: a `TimeField` with `MINUTES` (`SetTimeDlg.Designer.cs:49-56`), disabled while `cb_Time_Online` is checked (`SetTimeDlg.cs:14-23`). `FORMAT` in `set_time.rs` goes.
  - `btn_SetTimeDlg_OK` `[108,133]` and `btn_SetTimeDlg_Cancel` `[189,133]`, both 75×23.
  - Keys: Enter means OK; Escape does nothing; × means Cancel.
  - OK: online checked gives `Ok(true, stored offline)` whatever the disabled field holds. Offline gives `Ok(false, field.value())`. Offline with `value() == None` disables OK (a genuine guard: a C# `DateTimePicker` cannot hold an invalid value).

- [ ] **Step 1 — Write the failing tests** in `gui_timedlgs.rs`:
  - `set_time_dlg_matches_designer`: `assert_window("SetTimeDlg", ..)`, `assert_designer_rects` for all five controls, `fit_failures` empty, at every `RENDER_SETTINGS`.
  - `set_time_field_disabled_while_online`.
  - `set_time_ok_without_edit_keeps_seconds`: stored 2026-11-29 12:34:56, offline. Through `AppState` (`apply_time`), OK keeps 12:34:56; the field shows "2026-11-29 12:34".
  - `set_time_edit_parses_csharp_format`: "2026-11-29 13:05" gives 13:05:00; "29.11.2026" disables OK.
  - `set_time_online_ok_ignores_invalid_offline_text`: type "x", check online, OK: the result is `Ok(true, 12:34:56)` and OK was enabled.
  - `set_time_keys`: Enter gives Ok; Escape stays `Open`; × gives Cancel.
  - `time_field_date_format_is_midnight`: `TimeField::new(t, DATE)` edited to "2026-11-30" gives 2026-11-30 00:00:00.
- [ ] **Step 2 — Run** `cargo test -p airscout --locked --test gui_timedlgs --test app` after Step 3a. Expect FAIL on seconds, format and online cases.
- [ ] **Step 3a — Interfaces.** Add `TimeField` with the signatures; `SetTimeDlg` still uses its old field.
- [ ] **Step 3b — Implement.** Add D-054 (Decision 3). Repoint the `SetTimeDlg` rows.
- [ ] **Step 4 — Run** the Step 2 command and the per-task gates. Expect PASS.
- [ ] **Step 5 — Commit** with `git commit -S -m "feat(gui): set time dialog at the designer layout with a shared time field"`.

### Task 7 — History download staged under the data directory

The worker today writes `<stem>.zip.part` into the chosen directory and removes it there itself (`download`, `history_download.rs:283-307`), removes a fresh unreadable `<stem>.zip` there (`:415-425`), and creates `<stem>.csv` there with `File::create`, which truncates an existing file and follows a final symlink, and then re-reads that shared CSV for the import (`:437-445,477-490`). With a folder chooser that may be anywhere, that breaks the deletion rule (Decision 4), and two runs for one date share the CSV.

**Files**
- Modify `crates/airscout/src/history_download.rs`.
- Test: `crates/airscout/tests/history_download.rs`; unit tests in `history_download.rs`.

**Interfaces**
- `pub struct Staging { pub dir: PathBuf }` and `pub fn stage(data_dir: &Path) -> Result<Staging, String>`: a fresh per-run directory `<data>/Tmp/HistoryStaging/<pid>-<n>` (`n` from a process-wide counter), made with `create_dir` (never reused: it fails when the name exists, and the next `n` is tried). Overlapping runs, such as a cancelled run whose thread is still ending and its successor, therefore never share a file. It refuses (no download starts, status "cannot stage the download: <reason>") when `<data>/Tmp`, `HistoryStaging` or the run directory is a symbolic link or not a directory, or when the canonical run directory is not inside the canonical data directory.
- **Contained removal** (Global Constraints; the residual race is accepted there). `Staging` owns every removal of the run; no other code of the worker calls `remove_file`:
  - `fn remove_own(&self, name: &str) -> Result<(), String>` removes `<run dir>/<name>` only after checking, immediately before the call: the canonical run directory lies inside the canonical data directory, and `symlink_metadata` of `<data>/Tmp`, `HistoryStaging`, the run directory and the file shows no symbolic link (the file is a regular file). On a mismatch nothing is removed and it returns "staging changed: <path>, nothing removed".
  - `pub fn finish(self) -> Result<(), String>`: removes the run's own file names (`<stem>.zip.part`, `<stem>.zip`, `<stem>.csv`, each through `remove_own`) and then the run directory with `remove_dir` (never recursive, so a directory that holds anything else stays), with the same check before `remove_dir`. A run directory that was replaced by another real directory inside the data directory therefore loses at most files of the run's own names, which the deletion rule allows. `run_inner` calls it on every exit, success, failure and cancel; a `finish` error is reported in the run's terminal event: `Done("<text>; staging left in place: <reason>")`, `Failed("<error>; staging left in place: <reason>")`, or for a cancelled run `Failed("cancelled; staging left in place: <reason>")`.
  - `Drop` (a panic or an exit that skipped `finish`) does the same best-effort and reports nothing but a log warning; it never panics.
  - `download` loses its own `remove_file(part)` on error and cancel; it renames `.part` to `<stem>.zip` inside the run directory on success and otherwise leaves `.part` for `finish`. The unreadable fresh archive is removed through `remove_own`.
- Space: before the transfer, `disk.available` is read for the run directory and for `req.dir`; each must hold at least `MIN_FREE_BYTES`, else "Not enough disk space to run this operation." and no request. Before a copy to another device (below), `req.dir` must also hold the archive's size.
- `run_inner` keeps its signature. The `.part` file, the downloaded `<stem>.zip` and the CSV live in the run directory. The archive is opened and checked there.
- **Publication** without replacement, for the archive and for the CSV: `fn publish(staged: &Path, dest: &Path, ctx: &JobCtx) -> Result<Published, String>` with `enum Published { Linked, Copied, AlreadyThere }`:
  1. `std::fs::hard_link(staged, dest)`: atomic, fails with `AlreadyExists` instead of replacing. Success gives `Linked`.
  2. `AlreadyExists` (a file of that name appeared during the transfer): the file in `req.dir` is kept untouched and used under the existing-file rule below; the staged copy goes with the run directory. Gives `AlreadyThere`.
  3. Any other error (another device, a file system without hard links): a copy into `dest`, opened with `OpenOptions::new().write(true).create_new(true)`, which also fails rather than replace; `AlreadyExists` here is case 2. The copy runs in chunks of at most 1 MiB and checks `ctx.cancelled()` before each chunk, then calls `sync_all`. While it writes, the run holds an exclusive `File::lock` on `dest` (std, Rust 1.89 and later; the CI image is `rust:1.95`) and an entry for `dest` in a process-wide `PUBLISHING: Mutex<HashSet<PathBuf>>`, inserted before `create_new` and removed after the lock is released, which covers the moment between creation and lock. Success gives `Copied`.
  4. A write error, a failed `sync_all` or a cancel during the copy ends the run with "the copy to <dest> did not complete: <reason>; the file is kept and checked again on the next start" (cancel: reason "cancelled"). The file, which this run created, is never removed. A later start applies the existing-file rule to it: a readable archive (a copy whose bytes were all written before `sync_all` failed) is used, an unreadable one (a copy cut short, which lacks the ZIP central directory) is reported for removal. The message therefore never asks to remove a file the next start would accept.
- The "already there" decision is made twice: before the transfer (as today, no request when `<stem>.zip` exists in `req.dir`) and again by `publish`.
- **Existing-file rule** (for the archive in `req.dir`, also one left by a failed copy): first, when `dest` is in `PUBLISHING` or `File::try_lock_shared` on it reports `WouldBlock`, the run ends with "another download is still writing <dest>; wait for it to finish, then start again", reads nothing and keeps the file. Otherwise it is opened: unreadable gives "<stem>.zip in <dir> is not a readable zip archive; remove it, then start again", and the file is kept. A leftover `<stem>.zip.part` in `req.dir` from an older version is left alone.
- **CSV**: written into the run directory as `<stem>.csv` and imported from there, so every run imports its own output, also when two runs for one date overlap. After the import it is published to `req.dir/<stem>.csv` with `publish` (no replacement, no symlink followed: `hard_link` and `create_new` both fail on an existing name, a dangling symlink included). When a `<stem>.csv` already exists there it is kept untouched and the run's `Done` text adds "; <stem>.csv in <dir> already existed and was kept". In `req.dir` the worker only creates files; it never removes, renames, truncates or rewrites one there.
- Test seam: `pub(crate) fn publish_with(staged: &Path, dest: &Path, ctx: &JobCtx, io: PublishIo) -> Result<Published, String>`, where `PublishIo` holds the `link`, the per-chunk `write` and the `sync` as closures; `publish` passes `std::fs::hard_link`, `Write::write_all` and `File::sync_all`. The implementer shapes the struct; the tests below fix the behaviour.

- [ ] **Step 1 — Write the failing tests** in `tests/history_download.rs` (localhost test server, synthetic archive), and unit tests in the module for the seams:
  - `partial_download_lives_in_staging`: destination in a second temp directory outside the data dir. While the server stalls, no `.part` file exists in the destination and one exists in a run directory under `<data>/Tmp/HistoryStaging`. After cancel the destination is unchanged and `HistoryStaging` holds no run directory.
  - `invalid_archive_is_removed_only_from_staging`: the server sends bytes that are no ZIP. The destination is unchanged; `HistoryStaging` holds no run directory.
  - `valid_archive_moves_to_destination`: the destination holds `<stem>.zip` and `<stem>.csv`; `HistoryStaging` holds no run directory.
  - `archive_appearing_during_the_transfer_is_kept`: while the server stalls the test writes a different valid archive as `<stem>.zip` into the destination; after the transfer that file's bytes are unchanged and the CSV is built from it.
  - `overlapping_runs_stage_apart`: two runs against two stalling servers at once: two distinct run directories exist; cancelling one leaves the other's `.part` file.
  - `existing_csv_is_kept`: the destination holds a `<stem>.csv` with other bytes, and in a second case a `<stem>.csv` symlink to a file outside both directories (`#[cfg(unix)]`). After a successful run the file's bytes (and the link and its target) are unchanged, the positions of this run's archive are imported, and `Done` names the kept CSV.
  - `two_runs_for_one_date_import_their_own_csv`: two runs for the same date overlap (both stall, then end in turn). Each imports from its own run directory (its progress text "Importing <path>" names a path under its own run directory); the destination CSV is created by the first, kept by the second, whose `Done` names it, and its bytes are those of the first.
  - `space_is_checked_at_staging_and_destination`: a fake `DiskSpace` low only for the data directory, and separately only for the destination: each run fails with the space message and the server counts 0 connections.
  - `staging_refused_when_tmp_is_a_symlink` (`#[cfg(unix)]`): `<data>/Tmp` links to another temp dir. The run fails with the staging error, makes no request (the server counts 0 connections) and removes nothing in the link target.
  - `staging_replaced_after_creation_removes_nothing_outside` (`#[cfg(unix)]`, deterministic): while the server stalls (the run directory and its `.part` exist), the test renames `<data>/Tmp` to `<data>/Tmp.old` and makes `<data>/Tmp` a symlink to an outside directory that holds `HistoryStaging/<the run's name>/<stem>.zip.part` as a sentinel. Cancel: the sentinel and its directories are unchanged, and the run's `Failed` text contains "staging changed".
  - `destination_through_a_symlinked_ancestor_keeps_its_files` (`#[cfg(unix)]`): the destination is reached through a symlinked parent and holds `2017-07-01.zip.part`. After a failed and a successful run that file is still there.
  - Unit `cross_device_publish_copies_without_clobber`: `link` returns an `io::ErrorKind::Other` error; `dest` absent gives `Copied` with equal bytes; `dest` present gives `AlreadyThere` and `dest` unchanged.
  - Unit `cancel_during_the_copy_stops_and_keeps_the_file`: `write` cancels the `JobCtx` after the first chunk of a 3 MiB archive: no further chunk is written, the error names `dest` and "did not complete: cancelled", and `dest` holds exactly the first chunk.
  - Unit `failed_copy_is_checked_again_on_the_next_start`: `write` fails after 10 bytes: the error names `dest`, does not say "remove it", and the file keeps its 10 bytes; a following `run_inner` for the same date fails with "not a readable zip archive; remove it" and keeps the file.
  - Unit `failed_sync_leaves_a_usable_archive`: all chunks are written and `sync` fails: the error says "did not complete" and not "remove it"; a following `run_inner` uses the archive and imports it.
  - Unit `reader_waits_for_a_running_copy`: while a copy is held in `write` (a barrier), a second `run_inner` for the same destination ends with "another download is still writing", reads nothing and leaves the file; after the copy ends a third run uses the archive.
  - Unit `staging_removes_only_its_own_names`: `finish` on a run directory that also holds a foreign file `x` removes the run's own names, keeps `x` and the directory, and returns an error naming the kept directory.
  - *(preservation)* the existing download, resume and CSV cases.
- [ ] **Step 2 — Run** `cargo test -p airscout --locked --lib history_download` and `cargo test -p airscout --locked --test history_download` after Step 3a. Expect FAIL on the staging, CSV and publication assertions in both targets.
- [ ] **Step 3a — Interfaces.** Add `Staging`, `stage`, `finish`, `Published`, `publish`, `PublishIo` and `publish_with`; `publish_with` renames as today, `finish` removes nothing, and `run_inner` does not stage yet.
- [ ] **Step 3b — Implement** as specified.
- [ ] **Step 4 — Run** the Step 2 commands and the per-task gates. Expect PASS.
- [ ] **Step 5 — Commit** with `git commit -S -m "fix(history): stage history downloads inside the data directory"`.

### Task 8 — HistoryFromURLDlg, folder chooser and the disclaimer sequence

**Files**
- Create `crates/airscout/src/ui/dialogs/folder_dlg.rs` and `docs/gui-reference/HistoryFromURLDlg.allow.json` (only if Step 3b needs entries).
- Modify `crates/airscout/src/ui/dialogs/{history_url,mod}.rs`, `crates/airscout/src/ui/analysis.rs:256,788-822`, `docs/gui-deviations.md`.
- Test: modify `crates/airscout/tests/gui_timedlgs.rs` (history cases), `history_download.rs` and `app.rs`; add `observe_history_from_url_dlg`.

**Interfaces**
- **`HistoryUrlDlg`** (caption "Get Planes History From URL", client 577×280, accept and cancel buttons; `HistoryFromURLDlg.Designer.cs`):
  - `label3` `[12,9]` and `label4` `[12,61]`, both 523×52, wrapped.
  - `label1` "Download from:" `[28,128]` with `tb_History_URL` `[115,125]` 420×20.
  - `label5` "Directory:" `[28,154]` with `tb_History_Directory` `[115,151]` 308×20, read-only (`:157-164`).
  - `tb_History_Select` "Select" `[429,149]` 106×23.
  - `label2` "Date:" `[28,183]` with `dtp_History_Date` `[115,177]` 100×20, a `TimeField` with `DATE`.
  - `label6` "Date:" `[28,207]`: the upstream slip next to the step width, kept. `ud_History_Stepwidth` `[115,207]` 100×20 through `widgets::number_field` with range `1..=60` (`:136-153`; today `1..=1440`).
  - `btn_History_Start` `[183,245]` and `btn_History_Cancel` `[317,245]`, both 106×23.
  - Keys: Enter means Start; Escape and × mean Cancel.
- **Untouched fields** (Global Constraints): `new` keeps the stored values as they are (no `max(1)`, no trim). `pub struct HistoryEdits { pub url: bool, pub dir: bool, pub date: bool, pub step: bool }` is set by edits. `pub date: TimeField` (with `time_field::DATE`) replaces the `date: String`. `store` writes only the edited fields, plus `history_disclaimer_accepted` when it changed.
- **Result and request** (unchanged contract): `HistoryUrlResult` keeps its unit variant `Start` (`Open`, `Cancel`, `Start`). `HistoryUrlDlg::request(&self, data_dir: &Path, s: &Settings) -> Result<DownloadRequest, String>` keeps its signature and caller (`url_dialog`, `ui/analysis.rs:788-822`), which builds the request from the data directory and the app settings (the active filter, `Filter::from_settings`) after Start and keeps today's error path (`dlg.error`, "a job is running"). Inside `request`: the trimmed URL and directory (empty directory: `<data>/Tmp/History`, as today), `step_min.max(1)`, and `self.date.value()` converted with `.date_naive()` to the request's `NaiveDate`; `None` gives `Err("date must be YYYY-MM-DD")` as today.
- **Disclaimer sequence** (Decision 5): opening the dialog shows no disclaimer. Start (click, or Enter delivered as `AcceptButton`) while `!accepted` opens the disclaimer, captioned "Get Planes History From URL - Disclaimer", stacked over the dialog. Accept sets `accepted = true` and completes that one Start: `show` returns `HistoryUrlResult::Start` exactly once, in the pass of the Accept. Decline closes the disclaimer, leaves `accepted` false and starts nothing; the dialog stays open and Start shows the disclaimer again. Start with `accepted` true returns `Start` at once. Start is disabled while the URL is empty or `date.value()` is `None`.
- **`folder_dlg.rs`** (Decision 4; `tb_History_Select_Click` opens a `FolderBrowserDialog`, `HistoryFromURLDlg.cs:23-31`):
  - `pub struct FolderDlg { pub current: PathBuf, pub entries: Vec<String>, pub error: Option<String> }`.
  - `pub fn new(start: &Path) -> Self` lists the subdirectories of `start`, sorted by name; when `start` is missing it lists its nearest existing ancestor.
  - `pub fn enter(&mut self, name: &str)`, `pub fn up(&mut self)`.
  - `pub enum FolderResult { Open, Select(PathBuf), Cancel }`.
  - `pub fn show(&mut self, ctx: &egui::Context) -> FolderResult`: a Rust-only `DesignerDialog` "Select Folder" (480×360, cancel button): the current path (read-only), the list with ".." first (a double-click enters a folder), and "Select" and "Cancel". It only reads directory names; it creates and deletes nothing.
  - The start folder is the stored directory, else `<data>/Tmp/History`, else the data directory. Select sets `HistoryUrlDlg::dir` and `edits.dir`.

- [ ] **Step 1 — Write the failing tests** in `gui_timedlgs.rs`:
  - `history_url_dlg_matches_designer`: `assert_window("HistoryFromURLDlg", ..)`, `assert_designer_rects` for all thirteen controls, `fit_failures` empty, at every `RENDER_SETTINGS`.
  - `history_step_range_is_designer`: typing 61 stores 60.
  - `history_untouched_start_keeps_the_settings`: stored step 120, URL `" http://localhost/x "`, directory `" /d "`, accepted. Start through `AppState`: the saved `analysis` equals the stored one; the request has step 120, URL `http://localhost/x` and directory `/d`. With stored step 0 the request has step 1 and the saved step stays 0.
  - `history_directory_is_read_only_and_select_picks_a_folder`: in a temp data dir with `Tmp/History/a` and `Tmp/History/b`, Select lists `..`, `a`, `b`. Entering `b` and choosing Select sets the directory to `<tmp>/Tmp/History/b`. The text box takes no typing. The folder chooser creates no directory (the tree is unchanged).
  - `history_unaccepted_open_shows_no_disclaimer_and_starts_nothing`: shell harness, counting services. Open and type: no disclaimer, zero jobs.
  - `history_start_asks_then_starts_once`: Start shows the disclaimer and no job. Decline: no job, `accepted` false, the dialog open; Start again shows the disclaimer. Accept: exactly one `AnalysisJob::Download` job; 10 more passes add none; the saved `history_disclaimer_accepted` is true.
  - `history_enter_on_start_does_not_accept_the_disclaimer`: Enter (Start) opens the disclaimer; in that pass and the next it is not accepted; a later Enter accepts it and starts one job.
  - `history_request_uses_the_app_filter_and_date`: accepted, stored date 2017-07-01, a non-default plane filter in the app settings; Start gives one `Download` job whose request has date 2017-07-01 and `Filter::from_settings` of the app settings; with no data directory the dialog shows "No data directory" and starts nothing.
  - *(preservation)* `history_accepted_start_runs_once`: accepted, Start gives one job, Enter gives one job.
  - Adapt `history_download.rs` and `app.rs` to the step range and the read-only directory.
- [ ] **Step 2 — Run** `cargo test -p airscout --locked --test gui_timedlgs --test history_download --test app` after Step 3a. Expect FAIL on the disclaimer, untouched-field and layout cases.
- [ ] **Step 3a — Interfaces.** Add `HistoryEdits`, the `TimeField` date and `folder_dlg.rs`, still opening the disclaimer at construction.
- [ ] **Step 3b — Implement.** Add D-055 (Decision 4) and D-056 (Decision 5). Set `tb_History_Select` to `ok ui/dialogs/history_url.rs:<line>` and repoint the other rows.
- [ ] **Step 4 — Run** the Step 2 command and the per-task gates. Expect PASS.
- [ ] **Step 5 — Commit** with `git commit -S -m "feat(gui): history download dialog, folder chooser and the start disclaimer"`.

### Task 9 — Cleanup resets the settings by writing defaults

The settings live in the OS config directory and the data in the OS data directory (`as-settings/src/lib.rs:470-478`, `app/mod.rs:158-167`); they can differ. Today `refusal` exempts `settings_path` and `run` deletes it (`cleanup.rs:58-129`). Decision 7 replaces that delete. The worker caller is `CleanupDlg::apply` in `src/cleanup.rs:180-197`: it snapshots the targets on the first attempt, so a Retry runs the same targets, and spawns `run(&targets, &data_dir, &settings_path)`.

**Files**
- Modify `crates/airscout/src/cleanup.rs` (the functions and `CleanupDlg::apply`).
- Test: `crates/airscout/tests/cleanup.rs`.

**Interfaces** (Decision 7 option 1, recommended)
- `pub struct CleanupPlan { pub reset_settings: bool, pub targets: Vec<PathBuf> }` and `pub fn plan(c: &CleanupChoice, data_dir: &Path) -> CleanupPlan`: `reset_settings = c.settings`; `targets` holds no settings path any more, and every target is a direct child of `data_dir`. `targets(..)` becomes private to `plan`.
- `pub fn refusal(t: &Path, data_dir: &Path) -> Option<String>`: refuses everything that is not a direct child of a safe data directory; no exemption.
- `pub fn reset_settings(settings_path: &Path) -> Result<(), String>`: writes `Settings::default()` through `Settings::save`, the normal atomic save of every Options OK. It writes a fresh `.airscout-settings.<pid>.<n>.tmp` with `create_new` next to the settings file and renames it over the file; on a failed write, sync or rename it removes that temp file of its own (`as-settings/src/lib.rs:74-101`). No user file is deleted. It refuses, writing nothing, when the path is a directory ("<path>: is a directory, not reset") or a symbolic link ("<path>: is a symbolic link, not reset"). The written defaults have `first_run: true` (`as-settings/src/lib.rs:456`), so the next start runs the wizard, as after the C# delete.
- `pub fn run(plan: &CleanupPlan, data_dir: &Path, settings_path: &Path) -> Result<(), Vec<String>>`, the argument order of today's `run`: `reset_settings` when `plan.reset_settings`, then the targets, each through `refusal` and `remove_one` (`remove_one` loses its `is_settings` parameter).
- `CleanupDlg::apply`: on the first attempt (no errors yet) it stores `self.plan = plan(&self.choice, &self.data_dir)`; a Retry runs the stored plan unchanged, the reset choice included, also when a box was toggled after the failure. The worker thread calls `run(&plan, &data_dir, &settings_path)`.
- Option 2 instead: `pub fn settings_inside(settings_path: &Path, data_dir: &Path) -> bool` (canonical paths); when false, `cb_UserSettings` is drawn disabled with the hover note "The settings file lies outside the data directory and is not reset here.", `plan` sets `reset_settings = false`, and the Option 1 tests below run with the settings file inside the data directory.

- [ ] **Step 1 — Change and add the tests** in `cleanup.rs`:
  - The existing exemption cases change with the behaviour: `refusal(s, d, s).is_none()` (`cleanup.rs:190`) becomes `refusal(s, d).is_some()`; `relative_data_dir_refuses_all_targets_but_settings` becomes `relative_data_dir_refuses_all_targets`; `settings_directory_is_refused` becomes `settings_directory_is_not_reset`.
  - `settings_reset_writes_defaults_outside_the_data_dir`: settings in a second temp dir with a non-default value and a neighbour file `other.toml`. After `run` the file exists, loads as `Settings::default()` with `first_run` true, `other.toml` is unchanged, and the directory listing holds the same names as before (no temp file left).
  - `failed_settings_reset_deletes_no_user_file` (`#[cfg(unix)]`): the settings directory is made read-only (mode 0o500), so the temp file cannot be created. `run` returns an error naming the settings path; the settings file's bytes and the directory listing are unchanged.
  - `settings_symlink_is_not_reset` (`#[cfg(unix)]`): the link and its target are unchanged; the error names the link.
  - `plan_never_leaves_the_data_dir`: for every choice, each target's parent is the data dir, and `reset_settings == choice.settings`.
  - *(preservation)* the remaining data-directory cases.
- [ ] **Step 2 — Run** `cargo test -p airscout --locked --test cleanup` after Step 3a. Expect FAIL in the reset and refusal cases.
- [ ] **Step 3a — Interfaces.** Add `CleanupPlan`, `plan` and the new `run` and `refusal` signatures, and move `CleanupDlg::apply` to them; `reset_settings` still deletes.
- [ ] **Step 3b — Implement** as specified.
- [ ] **Step 4 — Run** the Step 2 command and the per-task gates. Expect PASS.
- [ ] **Step 5 — Commit** with `git commit -S -m "fix(cleanup): reset the settings by writing defaults, delete only inside the data directory"`.

### Task 10 — CleanupDlg at the Designer layout

**Files**
- Modify `crates/airscout/src/ui/dialogs/cleanup.rs`, `crates/airscout/src/app/shell.rs:295-360` (the Cleanup root draws through the frame), `crates/airscout/src/cleanup.rs` (the failure text and a test runner hook only), `docs/gui-deviations.md`.
- Create `docs/gui-reference/CleanupDlg.allow.json`.
- Test: create `crates/airscout/tests/gui_cleanupdlg.rs`; add `observe_cleanup_dlg`.

**C# behaviour.**
- `CleanupDlg.cs:25-33` appends `"  [" + dir + "]"` to the Log, Elevation and Tmp boxes, and the dialog result defaults to Abort.
- Lines 42-104 delete the chosen parts. A failure shows `MessageBox(ex.Message, dir)`.
- After a failure, `btn_OK` reads "Retry" (lines 106-119).

**Interfaces** (caption "AirScout Cleanup", Designer client 624×317; `pub fn show(ctx: &egui::Context, dlg: &mut CleanupDlg)`):
- `label1` `[38,22]` 501×48 with its two lines.
- `cb_UserSettings` `[42,87]` 107×20 ("User Settings": resets them, Task 9), `cb_AirScout_Database` `[42,110]` 305×20, `cb_ScoutBase_Database` `[42,133]` 400×20.
- `cb_TmpFiles` `[42,205]` 112×20 (grows) with the runtime text `"Tmp Directory  [<data>/Tmp]"`.
- `btn_OK` "Continue" `[152,276]` and `btn_Cancel` "Cancel" `[323,276]`, both 114×29. `btn_OK` reads "Retry" after a failure.
- Decision 7: `cb_LogFiles` and `cb_ElevationFiles` are omitted and `cb_PluginFiles` is not ported. The Rust-only controls trail the originals in comparison order; the client grows to 624×370:
  - `btn_Cleanup_ContinueAnyway` (today's text) `[466,276]` 114×29, on the button row right of `btn_Cancel` (437 + 29 pt Designer gap), shown only after a failure;
  - `cb_Cleanup_Tiles` (today's tile-cache box and text) `[42,317]` 229×20;
  - `lbl_Cleanup_Status` `[42,340]` 540×18: "Deleting..." while running, and the C# message box texts on one line, `"<dir>: <error>"` (Decision 6).
- No Accept or Cancel button, so Escape and Enter do nothing. The × maps to `CleanupDlg::close` (Abort, exit −1), as today.
- Test hook: `#[doc(hidden)] pub fn set_runner(&mut self, runner: fn(&CleanupPlan, &Path, &Path) -> Result<(), Vec<String>>)`, default `cleanup::run`: the Task 9 signature and argument order (plan, data dir, settings path). `apply` calls the runner with the stored plan.
- The dialog is drawn by the startup shell (`RootApp::frame`, Task 2). `RootApp::cleanup` is private (`app/shell.rs:300`), so the tests split by reach: the layout, text and runner cases draw a public `airscout::cleanup::CleanupDlg` through `ui::dialogs::cleanup::show` on `dialog_harness` and call `set_runner` on that state (the injected runner is a plain `fn`, so it records into a test `static Mutex<Vec<CleanupPlan>>`); the startup cases (caption, keys, × → Abort) use `root_shell` with the real runner and an empty choice.

- [ ] **Step 1 — Write the failing tests** in `gui_cleanupdlg.rs`:
  - `cleanup_dlg_matches_designer`: `assert_window("CleanupDlg", ..)` with the allowlist, `assert_designer_rects` for the seven drawn Designer controls, `fit_failures` empty, at every `RENDER_SETTINGS`. In the default state `assert_runtime_rect` for the two Rust-only controls drawn there (`cb_Cleanup_Tiles`, `lbl_Cleanup_Status`, the latter empty) and `btn_Cleanup_ContinueAnyway` absent from the trace; in the failure state `assert_runtime_rect` for all three.
  - `cleanup_tmp_shows_its_directory`: the `cb_TmpFiles` text ends with `"  [<tmp>/Tmp]"`.
  - `cleanup_failure_shows_retry_and_message` (dialog harness): an injected runner returns `Err(vec!["<tmp>/Tmp: denied"])`. `btn_OK` reads "Retry", `lbl_Cleanup_Status` starts with the Tmp path, `btn_Cleanup_ContinueAnyway` is shown.
  - `retry_runs_the_first_plan` (dialog harness): the injected runner records each plan it gets and fails the first time. Tick Tmp, Continue, untick Tmp and tick User Settings, Retry: both recorded plans are equal, and both hold the Tmp target and `reset_settings == false`.
  - `cleanup_keys_do_nothing` and `cleanup_close_aborts` (through `root_shell`: the caption "AirScout Cleanup" is shown, Escape and Enter leave `frame` returning `None`, and × makes it return `Some(CleanupOutcome::Abort)`).
- [ ] **Step 2 — Run** `cargo test -p airscout --locked --test gui_cleanupdlg --test cleanup` after Step 3a. Expect FAIL on layout and texts.
- [ ] **Step 3a — Interfaces.** Add the runner hook and the frame call with today's layout.
- [ ] **Step 3b — Implement.** `CleanupDlg.allow.json`: `cb_LogFiles`, `cb_ElevationFiles` and `cb_PluginFiles` `missing` (D-057); `cb_TmpFiles` and `btn_OK` `text` (D-052; "Retry" after a failure); `cb_Cleanup_Tiles`, `lbl_Cleanup_Status` and `btn_Cleanup_ContinueAnyway` `extra` (D-057). Add D-057 (Decision 7) and D-058 (Decision 6). Extend D-052. Repoint the `gaps.md` rows; `cb_LogFiles` and `cb_ElevationFiles` stay `missing` with "D-057".
- [ ] **Step 4 — Run** the Step 2 command and the per-task gates. Expect PASS.
- [ ] **Step 5 — Commit** with `git commit -S -m "feat(gui): cleanup dialog at the designer layout"`.

### Task 11 — LocalObstructionsDlg

**Files**
- Modify `crates/airscout/src/ui/dialogs/obstructions.rs`, `docs/gui-reference/gaps.md`.
- Test: create `crates/airscout/tests/gui_obstructionsdlg.rs`; add `observe_local_obstructions_dlg`.

**C# behaviour.** `btn_ClearAll` has `DialogResult = OK` (`Designer.cs:77`), so Clear All zeroes every row (`LocalObstructionsDlg.cs:17-31`) and closes the dialog with OK. The caller then stores the zeros (`OptionsDlg.cs:1163-1180`).

**Interfaces** (caption "LocalObstructions at", client 325×621, accept and cancel buttons):
- `dgv_Main` docked Top 325×468: a `TableBuilder` with the headers "Bearing [deg]" (read-only), "Distance [m]" and "Height [m]" (`dc_Bearing`, `dc_Distance`, `dc_Height`), and 360 rows.
- `label1` `[12,484]` 295×75, wrapped, its typo kept.
- `btn_ClearAll` "Clear All" `[12,576]` 111×23, `btn_Cancel` `[151,576]` 75×23, `btn_OK` `[232,576]` 75×23.
- Clear All zeroes the rows and returns `DlgResult::Ok` (1:1). Today the dialog stays open.
- Keys: Enter means OK; Escape and × mean Cancel. Each cell is a number field: a stored value is kept until typed.

- [ ] **Step 1 — Write the failing tests** in `gui_obstructionsdlg.rs`:
  - `obstructions_dlg_matches_designer`: `assert_window("LocalObstructionsDlg", ..)`, `assert_designer_rects` for `dgv_Main`, `label1` and the three buttons, the three header texts, `fit_failures` empty.
  - `clear_all_closes_with_zeros`: the result is `Ok` and `result()` is all zero.
  - *(preservation)* `cancel_keeps_stored_values`.
  - `ok_without_edit_keeps_stored_values`: through the Options caller, OK with nothing typed leaves the draft's obstructions equal.
  - `obstruction_keys`.
- [ ] **Step 2 — Run** `cargo test -p airscout --locked --test gui_obstructionsdlg` after Step 3a. Expect FAIL on layout and Clear All.
- [ ] **Step 3a — Interfaces.** Draw through the frame with today's layout.
- [ ] **Step 3b — Implement.** Repoint the rows.
- [ ] **Step 4 — Run** the Step 2 command and the per-task gates. Expect PASS.
- [ ] **Step 5 — Commit** with `git commit -S -m "feat(gui): local obstructions dialog at the designer layout"`.

### Task 12 — Maintenance confirmations on the router and DatabaseMaintenanceDlg

**Files**
- Modify `crates/airscout/src/ui/dialogs/db_maintenance.rs:126-300` (dialog and `confirmation`), `crates/airscout/src/ui/options/mod.rs` (the Options maintenance questions use `message_box`), `docs/gui-deviations.md`.
- Create `docs/gui-reference/DatabaseMaintenanceDlg.allow.json`.
- Test: create `crates/airscout/tests/gui_databasedlgs.rs`; add `observe_database_maintenance_dlg`; modify `maintenance_ui.rs`.

**C# behaviour.**
- `DatabaseMaintenanceDlg.cs:22-60`: Title is `Database.Name` and `lbl_Description` is `Description`. Each table is one `lv_Tables` row with name, description, row count, "Delete All" and "View".
- Lines 61-70: "Do you really want to delete all entries of table X?", YesNo, "Delete All Entries".
- Lines 71-130: the CAUTION YesNo, then `DatabaseEditDlg` with all non-BLOB columns of all rows. There is no close button.

**Interfaces**
- `confirmation(ctx, state)` (`db_maintenance.rs:270-299`) draws the question with `forms::dialog::message_box(ctx, "maint_confirm", title, &text, MsgButtons::YesNo)`, using `MaintenanceJob::confirmation` (`crates/airscout/src/maintenance.rs:226-254`). Yes runs `confirm_maintenance`, No runs `cancel_confirmation`; nothing else closes it.
- **`DbMaintDlg::show`** (caption `db.label()`, client 784×361, no buttons):
  - `groupBox1` "Tables" `[12,6]` 760×148, holding `lv_Tables` `[6,19]` 748×114. Its header row records the `ColumnHeader` texts "TableName", "Description", "Entries", "Action 1" and "Action 2" (`trace::record(.., Kind::Text, ..)` per header). The column widths are the `ch_*.Width` values of `DatabaseMaintenanceDlg.Designer.cs`.
  - One row per table: name, description, entries, and the buttons "Delete All" and "View".
  - `lbl_Description` `[18,157]` 754×144 shows `db.description()` (runtime text).
  - `ss_Main`/`tsl_Status` (`widgets::status_strip`) shows the progress and error texts that are inline labels today.
  - The Rust Close buttons go. The × returns `DbAction::Close`. The `should_close()` call (`db_maintenance.rs:162`) goes.
- `AircraftDatabaseMaintenanceDlg` and `ScoutBaseDatabaseMaintenanceDlg` are not drawn (Decision 8). Their `gaps.md` rows become `not ported: dead code` with D-059.

- [ ] **Step 1 — Write the failing tests** in `gui_databasedlgs.rs` (synthetic tables `Stations` and `Test`; rows with TE1ST/JO50AA):
  - `db_maintenance_dlg_matches_designer`: `assert_window("DatabaseMaintenanceDlg", ..)`, `assert_designer_rects` for `groupBox1`, `lv_Tables` and `lbl_Description`, `assert_runtime_rect` for `tsl_Status`, the five headers recorded, the caption `DbId::Station.label()`, `fit_failures` empty.
  - `db_maintenance_has_no_close_button`: there is no "Close" button and × gives `DbAction::Close`.
  - *(preservation)* `delete_all_asks_with_csharp_text` and `view_asks_caution_first`.
  - `confirmation_over_maintenance_over_options`: the real route on `shell(..)`: `Shell::open_options(OptionsTab::Database)` (which answers the opener's `Sizes` job, Task 2), `calls.mark()`, the Stations maintenance button. That opener queues exactly one local job, `run_maintenance(Tables(DbId::Stations))` (`app/maintenance.rs:145-154`), and no network call. Deliver its answer with `Shell::answer(calls.last_maintenance(is Tables).unwrap(), JobEvent::Tables(DbId::Stations, <Stations and Test rows>))`, so the rows and their "Delete All" buttons are drawn; then "Delete All" on the `Test` row. Assert:
    - in the pass of the "Delete All" click an Escape closes nothing, also in the next three passes;
    - Escape, Enter with nothing focused, and a backdrop click leave Options, the maintenance dialog and the question open, and queue no job;
    - an open Options drop-down under the stack is not reachable (the backdrop of the question takes the click);
    - focus "No" (Tab), Enter: the question closes once, no job is queued, both dialogs stay;
    - again "Delete All", click Yes: exactly one `ClearTable` job; the maintenance dialog and Options stay open;
    - the × of the maintenance dialog closes only it.
  - Adapt `maintenance_ui.rs` (no Close button; status in the strip).
- [ ] **Step 2 — Run** `cargo test -p airscout --locked --test gui_databasedlgs --test maintenance_ui` after Step 3a. Expect FAIL on the stack and layout assertions.
- [ ] **Step 3a — Interfaces.** Route the question through `message_box` with `should_close` still honoured by a temporary wrapper.
- [ ] **Step 3b — Implement.** Allow entries: `lbl_Description` and `tsl_Status` `text` (D-052). Add D-059 (Decision 8). Extend D-052 and D-058. Repoint the rows; set the 14 dead-code rows to `not ported: dead code`.
- [ ] **Step 4 — Run** the Step 2 command and the per-task gates. Expect PASS.
- [ ] **Step 5 — Commit** with `git commit -S -m "feat(gui): database maintenance dialog and router-owned confirmations"`.

### Task 13 — DatabaseEditDlg with the view total

**Files**
- Modify `crates/as-db/src/maintenance.rs` (`view_snapshot`), `crates/airscout/src/maintenance.rs:441-445` (`view`), `crates/airscout/src/jobs.rs` (`JobEvent::View`), `crates/airscout/src/app/maintenance.rs:421-424`, `crates/airscout/src/ui/dialogs/db_maintenance.rs:175-240` (`ViewState`, `show_view`), `docs/gui-deviations.md`, `docs/gui-reference/gaps.md`.
- Create `docs/gui-reference/DatabaseEditDlg.allow.json`.
- Test: `crates/as-db/src/maintenance.rs` unit tests, `crates/airscout/tests/maintenance_jobs.rs` (next to `view_is_limited_and_read_only`, `:340`), `crates/airscout/tests/gui_databasedlgs.rs`; add `observe_database_edit_dlg`. Modify `crates/airscout/tests/maintenance_ui.rs` in this task's commit: its `JobEvent::View { columns, rows }` literal (`:101-107`) gains `total: 1`, or the target no longer compiles; grep the tests for other `JobEvent::View {` literals and update them in the same commit.

**C# behaviour.** `DatabaseEditDlg`: `AllowUserToAddRows` and `AllowUserToDeleteRows` are false and `EditMode = EditProgrammatically` (`Designer.cs:72-77`), so no cell can be edited by the user. `CellValidating` (`DatabaseEditDlg.cs:118-129`) assigns the current time to the in-memory `LastUpdated` cell of the current row when the current cell is validated; the grid is never written back to the database, so this makes no durable write. FindNext is case-insensitive and goes row by row from the cell after the current one (`:35-88`). At the end it asks "Reached the end of table.\nNo (more) occurencies found for: X\n\nContinue search at the beginning of table?" (YesNo, "Find Next"), or says "No occurencies found for: X". F3 searches from every control (`:94-116`).

**Interfaces**
- `pub struct ViewSnapshot { pub columns: Vec<String>, pub rows: Vec<Vec<String>>, pub total: u64 }` and `pub fn view_snapshot(conn: &Connection, table: &str, limit: usize) -> Result<ViewSnapshot>` in `as-db/src/maintenance.rs`: one deferred read transaction (`conn.unchecked_transaction()`, committed after both reads) around the `COUNT(*)` of `row_count` and the capped `select_non_blob`, so both see one snapshot even when a background writer commits in between. `fn view_snapshot_with(conn, table, limit, between: impl FnOnce())` runs `between` after the count; `view_snapshot` passes `|| {}`.
- `JobEvent::View { columns, rows, total: u64 }`, filled by the `view` job from `view_snapshot(.., VIEW_LIMIT)`. `ViewState::total: u64`.
- Route (Test reach): the dialog is reached only through the shell. `observe_database_edit_dlg` opens the Stations maintenance dialog as in Task 12 (`Shell::open_options`, then the button), answers its `Tables` job, clicks "View" on a row, clicks Yes on the CAUTION question, and answers the `run_maintenance(View(..))` job it then finds with `Calls::last_maintenance` with a `JobEvent::View`, so the view opens.
- **`show_view`** (caption "Edit Database", client 1008×361, no buttons):
  - `dgv_Main` docked Fill 1008×285: a read-only `TableBuilder` grid with the current cell highlighted and scrolled into view. The in-memory `LastUpdated` stamp is not reproduced: it is invisible until a save the C# never makes.
  - `pa_Buttons` docked Bottom 1008×54, holding `label1` "Find in any column:" `[12,18]`, `tb_Search` `[116,15]` 143×20 and `btn_FindNext` "Find next (F3)" `[275,13]` 75×23.
  - `ss_Main`/`tsl_Status`.
  - `find_next` stays case-insensitive. F3 anywhere in the dialog runs it.
  - Decision 6: a wrap continues at once and sets `tsl_Status` to "Reached the end of table. Continued search at the beginning of table." No hit sets "No occurencies found for: X".
  - Decision 8: when `total > rows.len()`, `tsl_Status` starts with "Showing the first 10000 of <total> rows." (Rust-only text).

- [ ] **Step 1 — Write the failing tests:**
  - In `as-db/src/maintenance.rs`: `view_snapshot_is_one_read`: a WAL database file with 3 rows; `view_snapshot_with(.., between)` where `between` inserts a row through a second connection and commits: `total == 3` and `rows.len() == 3`.
  - In `maintenance_jobs.rs`, next to `view_is_limited_and_read_only`: `view_reports_the_total`: a temp table of 10 000 rows gives `rows.len() == 10000, total == 10000`; 10 001 rows give `rows.len() == 10000, total == 10001`.
  - In `gui_databasedlgs.rs` (the route above):
    - `database_edit_dlg_matches_designer` (`assert_window("DatabaseEditDlg", ..)`, rects, `fit_failures`).
    - `database_edit_grid_is_read_only`: the only text input is `tb_Search`.
    - `find_next_wraps_and_reports`, `find_next_none_reports`, `f3_finds_from_any_control`.
    - `view_limit_note_through_the_job`: deliver both job results of the case above through `AppState::on_event`; 10 000 shows no note, 10 001 shows "Showing the first 10000 of 10001 rows.".
    - `view_route_queues_one_local_job`: after `calls.mark()` before the "View" click, the route queues exactly one `run_maintenance(View(DbId::Stations, <table>))`, and only after Yes; no network call.
- [ ] **Step 2 — Run** `cargo test -p as-db --locked --lib maintenance` and `cargo test -p airscout --locked --test gui_databasedlgs --test maintenance_jobs --test maintenance_ui` after Step 3a. Expect FAIL on the snapshot, the total and the layout.
- [ ] **Step 3a — Interfaces.** Add `ViewSnapshot`, `view_snapshot` and `view_snapshot_with` as two plain reads without the transaction, and the `total` field, set to `rows.len()`.
- [ ] **Step 3b — Implement.** Allow entry `tsl_Status` `text` (D-052). Extend D-059. Set the `dgv_Main` row to `ok …` and replace its note with "Read-only, as `EditProgrammatically`; the in-memory `LastUpdated` stamp of `CellValidating` is never saved by the C#, so it is not reproduced."
- [ ] **Step 4 — Run** the Step 2 command and the per-task gates. Expect PASS.
- [ ] **Step 5 — Commit** with `git commit -S -m "feat(gui): database edit dialog with the view total"`.

### Task 14 — DeleteSingleStationDlg with identified location queries

**Files**
- Modify `crates/airscout/src/ui/dialogs/delete_station.rs`, `crates/airscout/src/app/maintenance.rs:24-45,108-160,400-430` (`dlg_seq`, `request_locations`, the `Locations` and `Failed` routing), `docs/gui-deviations.md`.
- Create `docs/gui-reference/DeleteSingleStationDlg.allow.json` (only if Step 3b needs entries).
- Test: `crates/airscout/tests/gui_databasedlgs.rs`; add `observe_delete_single_station_dlg`.

**C# behaviour.** `cb_Call` text is upper-cased and trimmed as typed (`DeleteSingleStationDlg.cs:22-35`). Opening the drop-down with at least 2 characters runs `LocationGetAll("%text%")` and fills `cb_Call` with the calls and `cb_Locator` with all locators (`:53-69`). `btn_Delete` (Tomato, bold white) has no Click handler and no `DialogResult`: in the C# it does nothing. The port's delete question has no C# analogue, since the upstream button is unwired.

**Interfaces**
- `request_maintenance(&mut self, job) -> Result<(), String>` keeps its signature and its confirmation contract (`app/maintenance.rs:108-120`: a job with a question only queues it; `confirm_maintenance` starts it). Delete Station and every other caller stay on it.
- `pub fn request_locations(&mut self, pattern: String) -> Result<u64, String>`: the immediate location lookup, which has no question. It starts `MaintenanceJob::Locations(pattern)` through `start_maintenance` and returns its id (`MAINT_ID_BASE + seq`), or `Err` with the `maintenance_blocked` reason (`:86-98`).
- `MaintState::dlg_seq: u64` (new), bumped by `open_delete_station`; the new dialog's `instance` takes it.
- `DeleteStationDlg` (caption "Delete Single Station", client 485×220, cancel button):
  - `label1` `[12,19]` 464×92 with `HELP`.
  - `label2` "Call:" `[22,135]` with `cb_Call` `[55,132]` 121×21, an editable combo: text plus a drop-down button. The Rust-only "Matches" combo goes into it.
  - `label3` "Locator:" `[223,135]` with `cb_Locator` `[279,132]` 121×21.
  - `btn_Delete` `[55,173]` 121×35 on Tomato with bold white text, and `btn_Cancel` `[279,173]` 121×35.
  - `pub instance: u64` (from `MaintState::dlg_seq` at open) and `revision: u64`, bumped by every edit of the call text. An edit also clears the wanted and the pending query, the matches and the selected locator.
  - `pub fn dropdown_query(&mut self) -> Option<String>`: `Some("%TEXT%")` once when the drop-down opens with at least 2 characters; the dialog then holds it as `wanted: Option<(String, u64)>` (pattern, revision). `wanted_query` (query while typing) goes.
  - Launch (in `delete_station::show`, which holds `&mut AppState`): while `wanted` is set for the current revision and `state.maint.running` is `None`, call `request_locations`. `Ok(id)` moves it to `pending = Some((id, revision))`. `Err(e)` sets `dlg.error = Some(e)` and drops `wanted`. While another maintenance job occupies the slot (`maint.running` is `Some`), `wanted` stays and the launch is tried again in the next pass; an edit of the call text drops it.
  - `pub fn set_locations(&mut self, job_id: u64, v: Vec<(String, String)>) -> bool` accepts only when `pending == Some((job_id, current revision))`, then clears `pending`. `pub fn lookup_failed(&mut self, job_id: u64, e: String) -> bool`: the same check; on a match `dlg.error = Some(e)` and `pending` is cleared, otherwise the failure is dropped for the dialog (the app status still shows it, as today).
  - Confirmed deletion: `DeleteStationDlg::delete_job: Option<u64>`. Delete queues `MaintenanceJob::DeleteStation` through `request_maintenance`, which only asks; on Yes, `confirm_maintenance` (signature unchanged) starts it, and when the started job is a `DeleteStation` and the station dialog is open, the app stores its id (`MAINT_ID_BASE + seq`, the `maint.running` just set) in that dialog's `delete_job`. `pub fn delete_finished(&mut self, job_id: u64) -> bool` and `pub fn delete_failed(&mut self, job_id: u64, e: String) -> bool` accept only `delete_job == Some(job_id)` and clear it; `delete_finished` then runs today's `deleted()`, `delete_failed` sets `dlg.error = Some(e)`.
  - Routing in `on_maint_event` (every event carries its job id): `Locations` goes to `set_locations`; `Failed` goes to `lookup_failed` when the id is the pending lookup, to `delete_failed` when it is `delete_job`, and to neither otherwise; `Done` reaches `delete_finished` only for `delete_job`. Today's unconditional `d.error = Some(..)` for every failure and `d.deleted()` for every `Done` (`app/maintenance.rs:398-411`) go. The app status and the maintenance dialog's own failure handling (`d.fail`) stay as today. With no open station dialog these events are dropped for it. A reopened dialog has a new instance, no pending query and no `delete_job`, so an old answer or failure never matches.
  - Decision 8: `cb_Locator` lists the locators of the selected call; Delete works and asks first (`MaintenanceJob::DeleteStation`, `message_box`).
  - Keys: Escape and × mean Cancel.

- [ ] **Step 1 — Write the failing tests** in `gui_databasedlgs.rs`:
  - `delete_station_dlg_matches_designer` (`assert_window("DeleteSingleStationDlg", ..)`, rects, `fit_failures`).
  - `delete_station_queries_on_dropdown_only`: typing "te1" queries nothing and the field shows "TE1". Opening the drop-down asks for `%TE1%` once.
  - `edited_call_drops_the_answer`: drop-down, then type "X", then deliver the answer: no matches.
  - `closed_dialog_drops_the_answer`: drop-down, close, reopen, deliver the old answer: no matches.
  - `stale_failure_is_dropped`: drop-down, type "X", deliver `Failed("locked")` for the old id: `dlg.error` stays `None`; a failure for the current pending id shows "locked".
  - `busy_slot_retries_the_lookup`: with `state.maint.running = Some(<other id>)`, open the drop-down: no `Locations` job and no error; after the other job's `Done`, the next pass queues exactly one `Locations("%TE1%")`.
  - *(preservation)* `delete_asks_first`: Delete shows "Do you really want to delete TE1ST JO50AA from the station database?" (today's `MaintenanceJob::confirmation` text, now in `message_box`); only Yes queues `DeleteStation`.
  - `confirmed_delete_failure_reaches_the_dialog`: with no lookup pending, Delete, Yes, then `Failed("locked")` for the `DeleteStation` id (from `Calls::last_maintenance`): `dlg.error == Some("locked")`; the same failure for the id of an unrelated job (a `Sizes` job answered with `Failed`) leaves `dlg.error` as it was.
  - `confirmed_delete_done_clears_the_dialog`: `Done` for the `DeleteStation` id runs `deleted()` (the selected locator is cleared and the call is queried again on the next drop-down); a `Done` of another maintenance job does not.
- [ ] **Step 2 — Run** `cargo test -p airscout --locked --test gui_databasedlgs` after Step 3a. Expect FAIL on the query, stale and retry cases.
- [ ] **Step 3a — Interfaces.** Add `request_locations`, `dlg_seq`, `delete_job` and the dialog signatures; the dialog still queries while typing, `lookup_failed` and `delete_failed` always accept, and `delete_job` is never set.
- [ ] **Step 3b — Implement.** Extend D-059. Repoint the rows.
- [ ] **Step 4 — Run** the Step 2 command and the per-task gates. Expect PASS.
- [ ] **Step 5 — Commit** with `git commit -S -m "feat(gui): delete single station dialog with drop-down queries"`.

### Task 15 — PlaneFeedSettingsDlg

**Files**
- Modify `crates/airscout/src/ui/dialogs/feed_settings.rs`, `crates/airscout/src/ui/options/mod.rs:1172-1182` (caller), `docs/gui-deviations.md`.
- Create `docs/gui-reference/PlaneFeedSettingsDlg.allow.json`.
- Test: create `crates/airscout/tests/gui_feedsettingsdlg.rs`; add `observe_plane_feed_settings_dlg`; modify `ui_feeds.rs`.

**C# behaviour** (`OptionsDlg.cs:2383-2441`, one handler per slot). Text is the feed `Name`, `lbl_Info` is `Info`, `lbl_Version` is `Version`, and `pg_Main` is the feed's `GetSettings()` object. The dialog has no buttons; after it closes, `SaveSettings()` always runs. `FixedToolWindow`.

**Interfaces** (caption = feed name, client 784×441, growing in height for the Rust-only row, Decision 9):
- `gb_Properties` "Settings" `[12,9]` 413×420. `pg_Main` is docked Fill in it (`[3,16]` 407×401): today's key/value grid.
- `gb_Info` "Info" `[431,9]` 341×350. `lbl_Info` is docked Fill and shows `PlaneFeed::info()` wrapped.
- `gb_Version` "Version" `[431,365]` 341×61. `lbl_Version` is docked Fill and shows `env!("CARGO_PKG_VERSION")`, because the feeds are built into AirScout-RS.
- The Rust-only row `[12,447]`, below the groups (so it trails them), with the client height growing to 479:
  - `cb_FeedSettings_ShowSecrets` "Show credentials" `[12,449]`;
  - `lbl_FeedSettings_Note` `[160,449]` 360×19: today's URL credential note, or the `try_ok` error;
  - `btn_FeedSettings_OK` `[535,447]`, `btn_FeedSettings_Default` `[616,447]` and `btn_FeedSettings_Cancel` `[697,447]`, each 75×23.
- **Dirty rule:** `FeedSettingsDlg::edited: bool`, set by any value edit and by Default. `pub enum FeedSettingsResult { Open, Ok(Table), Unchanged, Cancel }`. OK while not edited returns `Unchanged`, and the caller leaves `draft.feed_settings` as stored: a missing key, a defaulted value or an invalid stored table stays exactly as it was. OK when edited runs `try_ok` (normalise, canonical table) as today. The construction-time message "Stored settings are invalid and replaced by defaults" (`feed_settings.rs:53-58`) becomes "Stored settings are invalid; OK after an edit replaces them with these values."
- Keys: no Accept or Cancel button, so Escape and Enter do nothing. × means Cancel.
- `FeedSettingsDlg::new` gains no parameters; it reads the info through the feed registry it already uses (`as_feeds::PlaneFeed::info`).

- [ ] **Step 1 — Write the failing tests** in `gui_feedsettingsdlg.rs`:
  - `feed_settings_dlg_matches_designer`: `assert_window("PlaneFeedSettingsDlg", ..)` with the allowlist, `assert_designer_rects` for the three groups and their docked labels, `assert_runtime_rect` for the five Rust-only controls, `fit_failures` empty.
  - `feed_settings_shows_info_and_version`: the `lbl_Info` text equals the feed's `info()`; `lbl_Version` equals the crate version; the caption is the feed name.
  - `untouched_ok_keeps_the_stored_table`: through Options (slot button, OK, Options OK), a stored table missing one key and, separately, an invalid stored table are saved unchanged.
  - `edited_ok_stores_the_canonical_table`: change one value, OK, Options OK: the saved table is the canonical one with the change.
  - *(preservation)* `feed_settings_debug_redacts`.
  - `feed_settings_close_cancels`.
  - Adapt `ui_feeds.rs`.
- [ ] **Step 2 — Run** `cargo test -p airscout --locked --test gui_feedsettingsdlg --test ui_feeds` after Step 3a. Expect FAIL on the untouched case and the layout.
- [ ] **Step 3a — Interfaces.** Add `edited` and `Unchanged`; OK still returns `Ok` always.
- [ ] **Step 3b — Implement.** Allow entries: `lbl_Info` and `lbl_Version` `text` (D-052); the five Rust-only controls `extra` (D-060). Add D-060 (Decision 9). Set the four rows to ok.
- [ ] **Step 4 — Run** the Step 2 command and the per-task gates. Expect PASS.
- [ ] **Step 5 — Commit** with `git commit -S -m "feat(gui): plane feed settings dialog with info and version groups"`.

### Task 16 — Analysis job ownership

Today the plane and crossing dialogs record only their first job id and not the export id (`ui/analysis.rs:505-532`, `crossing_history.rs:221-237`); Traffic checks the id only for routes and failures, and generic `Progress`/`Done` go to the app status (`app/history.rs:166-224`).

**Files**
- Modify `crates/airscout/src/app/mod.rs` (the `job_owner` field of `AppState` and its initialisation to `JobOwner::App` in every constructor, `for_test` included), `crates/airscout/src/app/history.rs:114-230` (the direct history load included), `crates/airscout/src/ui/analysis.rs:80-100,496-540` (`dlg_seq`, the Plane launches and close), `crates/airscout/src/ui/dialogs/crossing_history.rs:200-240` (the Crossing calculation and export launches, the close, owner fields and status), `crates/airscout/src/ui/dialogs/{plane_history,traffic}.rs` (owner fields, status, the Traffic launch and close; no layout).
- Test: create `crates/airscout/tests/gui_analysisjobs.rs`; modify `ui_analysis.rs`.

**Interfaces**
- `pub enum JobOwner { App, Plane { instance: u64 }, Crossing { instance: u64 }, Traffic { instance: u64 } }` and `AppState::job_owner: JobOwner`, the owner of the running job `self.job_id`.
- Every place that sets `self.job_id` also sets `job_owner`: `start_history_load` (`app/history.rs:115-125`, which starts its job without `run_analysis_job`), `stop_history`, `cancel_job` and `run_analysis_job` set `JobOwner::App`; `pub fn run_owned_job(&mut self, job: AnalysisJob, owner: JobOwner) -> u64` sets the given owner and returns the new id. `run_analysis_job` keeps its signature and means `App`.
- `AnalysisUi::dlg_seq: u64` (new) is bumped at each open of the three dialogs. Each dialog has `pub instance: u64` (that seq), `pub job_id: u64` and `pub status: String`. Every launch from a dialog goes through `run_owned_job` and stores the id in `job_id`: Plane lists and Plane export (`ui/analysis.rs:496-532`), Crossing calculation and Crossing export (`crossing_history.rs:211-238`), Traffic show.
- `pub fn owns_running_job(&self, owner: JobOwner, job_id: u64) -> bool` = `self.job_owner == owner && self.job_id == job_id`.
- Routing in `on_job_event`: the `id >= MAINT_ID_BASE` dispatch to `on_maint_event` (`app/history.rs:167-169`) stays first, before any owner check, so maintenance events never meet the analysis ownership. Then, for `id == self.job_id` (other ids are dropped, as today):
  - the owner is a dialog that is open with the same `instance` and `job_id`: `Progress`, `Done` and `Failed` texts go to `dlg.status`; `state.status` is unchanged. Payloads (`PlaneLists`, `Crossings`, `Routes`) and the failure handlers keep updating the dialog's own readiness flags as today (`d.set_lists`, `d.set_result`, `d.fail`, `traffic::on_routes`, `traffic::on_failed`, `app/history.rs:180-215`);
  - the owner is a dialog that is no longer open with that instance: texts and payloads are dropped;
  - owner `App`: today's behaviour;
  - in every case `Done` and `Failed` still run today's terminal handling (`history.busy`, `loading`, the reload), and then retire the owner: `job_owner = App`. A finished job has no dialog owner any more.
- Close of a dialog, replacing today's `waiting()` / `running` / `idle` checks, which cancel the calculations and let a running export finish (`ui/analysis.rs:519-524`, `crossing_history.rs:204-208`):
  - the dialog's running job is a calculation (Plane lists, Crossing calculation, Traffic show) and `state.owns_running_job(<its owner>, dlg.job_id)`: `state.cancel_job(dlg.job_id)`, as the C# `FormClosing` does;
  - the dialog's running job is an export (Plane export, Crossing export) it owns: the export is detached, not cancelled. `job_owner` becomes `App`, so its remaining `Progress`, `Done` (with the written path) and `Failed` reach `state.status`, as before this task. The export's writer (`exports.rs:241`, `write_tmp`) therefore never meets a cancel caused by a close, and an existing export file is replaced only by a complete export, as today. `history.busy` stays set until the export's terminal event, so a reopened dialog cannot start a second job that writes the same name meanwhile (today's `analysis_enabled` guards);
  - otherwise (after `Done` or `Failed`, or when a newer job of another owner runs) nothing happens. Closing an old dialog never touches a newer job of another owner.

- [ ] **Step 1 — Write the failing tests** in `gui_analysisjobs.rs` (shell harness, `CountingServices`, events through `AppState::on_event`):
  - `plane_progress_goes_to_the_dialog`: open Plane History; deliver `Progress("x")` for its job: `dlg.status == "x"`, `state.status` unchanged.
  - `plane_export_reports_in_the_dialog`: after lists, Export; the export id is the dialog's `job_id`; its `Done` reaches `dlg.status`, and `history.busy` is released.
  - `crossing_failure_goes_to_the_dialog_and_releases_busy`.
  - `traffic_progress_and_done_go_to_the_dialog`.
  - `crossing_export_reports_in_the_dialog`: after a result, Export through the dialog; exactly one `ExportCrossings` job, whose id is the dialog's `job_id`; its `Progress` and `Done` reach `dlg.status` and leave `state.status` unchanged.
  - *(preservation: today's `waiting()`, `running` and `idle` guards; the owner check must keep them)* `closing_after_done_cancels_nothing`: for each dialog, its last job (Plane export, Crossing export, Traffic show) delivers `Done`; close: zero `cancel_analysis` calls and `job_id` unchanged.
  - *(preservation, as above)* `closing_an_old_dialog_leaves_the_newer_job`: Plane History open with its lists done; `state.start_history_load()` starts an App job; close the dialog: zero `cancel_analysis` calls, and that job's `Progress("p")` still sets `state.status` to "p".
  - `history_load_is_app_owned`: after `start_history_load`, `job_owner == JobOwner::App`, and its `Progress` goes to `state.status` with a Plane History dialog open.
  - *(preservation)* `delayed_payload_of_a_closed_dialog_is_dropped`: open Plane History, close it while `PlaneLists` runs, reopen; deliver the old `PlaneLists`: the new dialog has no lists.
  - `old_done_after_reopen_leaves_the_new_status` *(preservation, passes today)*.
  - `closing_a_running_job_cancels_it`: one `cancel_analysis` call; a later `Progress` for the old id changes neither status.
  - `closing_during_an_export_detaches_it` *(preservation of today's close guards, for both exports)*: `<data>/Tmp` holds a file of the export's name with old bytes; Export; close the dialog while the export runs: zero `cancel_analysis` calls, `job_owner == JobOwner::App`, the export's `Progress` and `Done("… <path>")` reach `state.status`, and reopening the dialog while it runs shows Export disabled. The old file is unchanged by the close: no cancel reaches the writer, and `write_tmp` itself is not changed by this task, so a finished export replaces it completely, as today.
  - `maintenance_events_bypass_the_owner`: with a Plane History dialog owning a running job, a maintenance job's `Done` (id from `MAINT_ID_BASE`) reaches the maintenance handling and leaves `dlg.status` and `job_owner` unchanged.
- [ ] **Step 2 — Run** `cargo test -p airscout --locked --test gui_analysisjobs --test ui_analysis` after Step 3a. Expect FAIL on the routing cases.
- [ ] **Step 3a — Interfaces.** Add `JobOwner`, `run_owned_job`, `owns_running_job`, `dlg_seq` and the fields; routing and the close checks unchanged.
- [ ] **Step 3b — Implement** the routing.
- [ ] **Step 4 — Run** the Step 2 command and the per-task gates. Expect PASS.
- [ ] **Step 5 — Commit** with `git commit -S -m "fix(analysis): analysis jobs report to the dialog that started them"`.

### Task 17 — WatchlistDlg

**Files**
- Modify `crates/airscout/src/ui/dialogs/{watchlist,mod}.rs`, `crates/airscout/src/ui/options/mod.rs:531-572,1069` (the nested watchlist), `docs/gui-deviations.md`.
- Create `docs/gui-reference/WatchlistDlg.allow.json`.
- Test: create `crates/airscout/tests/gui_watchlistdlg.rs`; add `observe_watchlist_dlg`; modify `ui_multi.rs`, `gui_optionsdlg.rs`.

**C# behaviour** (`WatchlistDlg.cs`): two `DataTable`s with the columns "Call" and "Locator", sorted by Call (`:21-30`). `Shown` starts the fill (`:37-41`), which honours `Location_RestrictToAreaOfInterest` (`:43-73`). Add, Remove and RemoveAll (`:96-163`). The filters are `LIKE 'text%'`, case-insensitive (`:165-180`). Status: "Lists are being populated. Please wait..." while filling, then "Ready." The arrow buttons and OK are enabled once the lists are filled (`:182-215`; disabled in the Designer). A double-click adds or removes a row (`:217-255`). The grids are read-only, full-row select, with no row headers (`Designer.cs:170-194`).

**Interfaces** (caption "Manage Watchlist", client 484×457, accept and cancel buttons):
- `label1` `[43,13]` 406×16.
- `label2` "Available Callsigns" `[15,42]` and `label3` "Selected Callsigns" `[288,42]`, both 180×25.
- `tb_Watchlist_Callsigns` `[15,75]` and `tb_Watchlist_Selected` `[288,75]`, both 180×20.
- `dgv_Watchlist_Callsigns` `[15,101]` and `dgv_Watchlist_Selected` `[288,101]`, both 180×280: `TableBuilder` grids with the headers "Call" and "Locator", multi-select, where a double-click moves a row.
- `btn_Watchlist_Add` ">" `[207,176]`, `btn_Watchlist_Remove` "<" `[207,226]` and `btn_Watchlist_RemoveAll` "<<" `[207,274]`, each 70×30.
- `btn_Watchlist_OK` `[153,402]` and `btn_Watchlist_Cancel` `[245,402]`, both 75×23.
- `ss_Watchlist_Main`/`tsl_Watchlist_Main` with `pub fn status(&self) -> &'static str`: "Lists are being populated. Please wait..." while `all` is `None`, "Ready." after `set_all`. Add runs synchronously, so the C# "Adding callsigns to list. Please wait..." never shows (D-052).
- The three arrows and OK are disabled while `all` is `None`.
- The filter is a case-insensitive prefix on Call.
- `show` and `show_modal` (`watchlist.rs:128,139`) merge into one `pub fn show(ctx, dlg) -> DlgResult` on the frame. The Options call (`options/mod.rs:572`) and the main call (`dialogs/mod.rs:29`) use it.
- Keys: Enter means OK when enabled; Escape and × mean Cancel.
- Local jobs on open: from Options, one `load_stations` through the app (`options/mod.rs:531-567`, `ui/dialogs/mod.rs:36-40`), as today; from the main window, the same one `load_stations`.

- [ ] **Step 1 — Write the failing tests** in `gui_watchlistdlg.rs`:
  - `watchlist_dlg_matches_designer`: `assert_window("WatchlistDlg", ..)`, `assert_designer_rects` for the thirteen controls that have Designer rects and `assert_runtime_rect` for `tsl_Watchlist_Main`, `fit_failures` empty, at every `RENDER_SETTINGS`.
  - `watchlist_disabled_until_loaded`: before `set_all` the arrows and OK are disabled and the status is "Lists are being populated. Please wait..."; after it they are enabled and the status is "Ready.".
  - *(preservation)* `watchlist_filter_is_case_insensitive_prefix`: "te" matches TE1ST and TE2ST, not XTE1.
  - `double_click_moves_a_row`.
  - `watchlist_keys`.
  - `watchlist_from_options_is_nested`: through `AppState::open_options_dlg`, the Watchlist Manage button opens it, the expected local list request is made once and no network call; OK writes the draft only (D-040); Escape closes only the watchlist.
- [ ] **Step 2 — Run** `cargo test -p airscout --locked --test gui_watchlistdlg --test ui_multi --test gui_optionsdlg` after Step 3a. Expect FAIL on the status, guard and layout cases.
- [ ] **Step 3a — Interfaces.** Merge the two `show` variants with today's layout.
- [ ] **Step 3b — Implement.** Allow entry `tsl_Watchlist_Main` `text` (D-052). Extend D-052. Set `tsl_Watchlist_Main` to ok and repoint the rows.
- [ ] **Step 4 — Run** the Step 2 command and the per-task gates. Expect PASS.
- [ ] **Step 5 — Commit** with `git commit -S -m "feat(gui): watchlist dialog with its status strip"`.

### Task 18 — PlaneHistoryDlg

**Files**
- Modify `crates/airscout/src/ui/dialogs/plane_history.rs`, `docs/gui-deviations.md`.
- Create `docs/gui-reference/PlaneHistoryDlg.allow.json`.
- Test: create `crates/airscout/tests/gui_planehistorydlg.rs`; add `observe_plane_history_dlg`; modify `ui_analysis.rs`.

**C# behaviour** (`PlaneHistoryDlg.cs`): Load disables the combos and Export and starts the fill (`:46-54`): "Collecting data, please wait...", then "Ready." or "Cancelled." and enable (`:156-220`). Typing in one combo clears the other (`:56-64`). Export: "Getting positions...", then the save, then "Ready." (`:66-154`).

**Interfaces** (caption "PlaneHistoryDlg", client 352×262; modal under Decision 1; accept and cancel buttons):
- `label4` `[18,9]` 312×65, wrapped.
- `label1` "Hex:" `[77,97]` with `cb_Hex` `[118,94]` 121×24; `label3` "or" `[164,128]`; `label2` "Call:" `[77,152]` with `cb_Call` `[118,152]` 121×24. Both combos use the existing `combo()` helper.
- `btn_Export` `[118,199]` and `btn_Close` `[185,199]`, both 54×23.
- `ss_Main`/`tsl_Status` showing `PlaneHistoryDlg::status` (Task 16): "Collecting data, please wait...", "Ready.", "Cancelled.", and for Export "Getting positions...", then "Ready. Saved as <path>." (Decision 4).
- The Rust-only "Range…" label goes: it is not in the C#.
- The combos and Export are disabled until the lists arrive.
- Keys: Enter means Export; Escape and × mean Close.
- Local job on open: one `AnalysisJob::PlaneLists` (`ui/analysis.rs:496-508`), as in the C# Load.

- [ ] **Step 1 — Write the failing tests** in `gui_planehistorydlg.rs`:
  - `plane_history_dlg_matches_designer`: `assert_window`, rects, `assert_runtime_rect` for `tsl_Status`, `fit_failures` empty.
  - `plane_history_open_starts_only_its_lists`: shell harness: opening starts exactly one `PlaneLists` and no network call.
  - `plane_history_disabled_until_lists`.
  - *(preservation)* `typing_one_combo_clears_the_other`.
  - `plane_history_status_texts`.
  - `export_reports_the_path`.
- [ ] **Step 2 — Run** `cargo test -p airscout --locked --test gui_planehistorydlg --test ui_analysis` after Step 3a. Expect FAIL on the layout and texts.
- [ ] **Step 3a — Interfaces.** Draw through the frame with today's layout.
- [ ] **Step 3b — Implement.** Allow entry `tsl_Status` `text` (D-052). Extend D-052 and D-055. Repoint the rows.
- [ ] **Step 4 — Run** the Step 2 command and the per-task gates. Expect PASS.
- [ ] **Step 5 — Commit** with `git commit -S -m "feat(gui): plane history dialog with its status strip"`.

### Task 19 — CrossingHistoryDlg

**Files**
- Modify `crates/airscout/src/ui/dialogs/crossing_history.rs`, `crates/airscout/src/ui/analysis.rs:154-155,404,426`, `docs/gui-deviations.md`.
- Create `docs/gui-reference/CrossingHistoryDlg.allow.json`.
- Test: create `crates/airscout/tests/gui_crossinghistorydlg.rs`; add `observe_crossing_history_dlg`; modify `crossing_history.rs`.

**Interfaces** (caption `"Path Crossing History: {my} >>> {dx}"`, client 893×538; modal; cancel button):
- `ss_Main`/`tsl_Main` docked Bottom.
- `panel1` docked Bottom 893×100.
- `ch_Crossing_History` docked Fill 893×416: today's `egui_plot` bars, Count_Lo blue and Count_Hi red (`CrossingHistoryDlg.cs:278-300`).
- In `panel1`:
  - `cb_Analysis_CrossingHistory_WithSignlaLevel` `[12,21]` 258×17;
  - `label1` `[9,51]` 276×13;
  - `ud_Analysis_AmbiguousGap` `[318,49]` 60×20 with range `0..=100` (the WinForms default, `Designer.cs:113-118`); a stored value is kept until typed, and an untouched Calculate does not write it back;
  - `label2` "secs." `[393,51]`;
  - `btn_History_Calculate` `[616,41]` 75×23;
  - `btn_History_Export` `[697,41]` 92×23, disabled until a result exists (`:38-57`);
  - `btn_History_Cancel` "Back" `[795,41]` 75×23.
- `status` (Task 16) starts with "Press Calculate to start..." and takes the dialog job's texts (`CrossingHistoryDlg.cs:59-218`).
- The Rust-only "Range … step" label goes.
- Keys: Escape and × mean Back.

- [ ] **Step 1 — Write the failing tests** in `gui_crossinghistorydlg.rs`:
  - `crossing_history_dlg_matches_designer`: `assert_window("CrossingHistoryDlg", ..)`; the `panel1` children at their Designer rects; the chart fills the space above `panel1`; `fit_failures` empty.
  - `crossing_history_caption_names_the_path` (TE1ST >>> TE2ST).
  - `crossing_gap_keeps_stored_value`: a stored 150 is shown, and Calculate without typing leaves the saved 150; typing 120 stores 100.
  - `crossing_export_disabled_until_result`.
  - Adapt `crossing_history.rs`.
- [ ] **Step 2 — Run** `cargo test -p airscout --locked --test gui_crossinghistorydlg --test crossing_history` after Step 3a. Expect FAIL on the layout and the gap.
- [ ] **Step 3a — Interfaces.** Draw through the frame with today's layout.
- [ ] **Step 3b — Implement.** Allow entry `tsl_Main` `text` (D-052). Extend D-052, D-055 and D-058. Repoint the rows.
- [ ] **Step 4 — Run** the Step 2 command and the per-task gates. Expect PASS.
- [ ] **Step 5 — Commit** with `git commit -S -m "feat(gui): crossing history dialog at the designer layout"`.

### Task 20 — TrafficDlg with a live client and a cache-only map

**Files**
- Modify `crates/airscout/src/ui/dialogs/traffic.rs` (map at `:147`), `crates/airscout/src/ui/analysis.rs` (the opener passes `dialog_tile_provider()`), `docs/gui-deviations.md`.
- Create `docs/gui-reference/TrafficDlg.allow.json`.
- Test: create `crates/airscout/tests/gui_trafficdlg.rs`; add `observe_traffic_dlg`; modify `traffic.rs`.

**Interfaces** (caption "Show All Traffic", modal, accept button only, `live_client(true)`):
- Decision 11 (recommended): the client is 832×577, 8 pt taller than the Designer 832×569, so the status strip starts at y 555, where `groupBox2` ends (`TrafficDlg.json`: `groupBox2` `[12,500]` 808×55, `ss_Main` `[0,547]`).
- `groupBox1` "Traftic Map" `[12,12]` 808×482, anchored on all sides, with `gm_Options_Traffic` docked Fill. Zoom 6, the area as a magenta 3 pt rectangle and the fit to the area ±1° (`TrafficDlg.cs:27-69`). Its tiles come from `tiles::cached_tile_layer` for the configured provider and the app's tile store (Decision 10): with no store there is no layer; a cache miss stays blank.
- `groupBox2` "Traffic Data" `[12,500]` 808×55, anchored Bottom, Left and Right. It holds:
  - `label1` "From:" `[14,22]` with `dtp_Options_Traffic_Start` `[55,18]` 128×20;
  - `label2` "To:" `[226,22]` with `dtp_Options_Traffic_Stop` `[258,18]` 131×20 (`TimeField` with `MINUTES`, Task 6);
  - `label3` "Opacity[%]:" `[415,22]` with `ud_Opacity` `[481,18]` 53×20 (range `10..=100`, default 10);
  - `btn_Options_Traffic_Show` `[630,19]` and `btn_Options_Traffic_Close` `[711,19]`, both 75×23 and anchored Top and Right.
- `ss_Main` docked Bottom at `[0, h−22] w×22` of the live client: `widgets::status_strip(ui, "ss_Main", "tsl_Main", &dlg.status, rect)`.
- The anchors come through `forms::geometry::anchored` on `DialogClient::rect`, with `designer_parent` = `TRAFFIC_BASELINE: Vec2 = vec2(832.0, 577.0)`, the approved initial layout of Decision 11, not the Designer 832×569: `anchored` keeps the far margin measured from the baseline it is given (`geometry.rs:127-178`), and against 569 `groupBox2` would land at y 508 and end 8 pt inside the strip. With the 577 baseline the Designer locations stay as they are: at 832×577 `groupBox1` is `[12,12]` 808×482, `groupBox2` `[12,500]` 808×55 (ending at y 555) and `ss_Main` `[0,555]` 832×22. Growing the client grows `groupBox1` and keeps `groupBox2` and `ss_Main` at their distance from the bottom. The Decision 11 option 2 variant uses the Designer 832×569 instead and lists the overlap pair in `FIT_EXCEPTIONS` (Task 25).
- `status` (Task 16) starts with "Press Show to start calculation." and shows "Calculating <hex> [i of n]" (`TrafficDlg.cs:101-143`).
- Keys: Enter means Close (`AcceptButton`, `Designer.cs:221`); × means Close, which cancels the job (`:163-170`).
- The provider is `AppState::dialog_tile_provider()` at open (Task 2); the map calls `tiles::record_map_probe(ctx, "gm_Options_Traffic", ..)`.

- [ ] **Step 1 — Write the failing tests** in `gui_trafficdlg.rs`:
  - `traffic_dlg_matches_designer`: `assert_window("TrafficDlg", ..)`, rects, `assert_runtime_rect` for `ss_Main` at `[0,555] 832×22`, and `fit_failures` empty with no overlap exception, at every `RENDER_SETTINGS`.
  - `traffic_initial_layout_is_the_approved_baseline`: at the initial client 832×577, `assert_runtime_rect` gives `groupBox1` `[12,12]` 808×482, `groupBox2` `[12,500]` 808×55 and `ss_Main` `[0,555]` 832×22; `groupBox2` and `ss_Main` do not overlap.
  - `traffic_resize_handle_moves_the_anchored_groups`: drag the Resize corner by (+120, +90): `groupBox1` grows by exactly that much; `groupBox2` ends 22 pt above the client bottom and `ss_Main` is its bottom 22 pt; the buttons keep their distance to the right edge.
  - `traffic_map_opens_no_socket`: on `shell(..)` with `tile_provider_override = Some(tile_server.provider())`, the tile cache directory present and a cold store, open Traffic through its normal opener (the analysis panel button), run frames for 2 s and pan the map: `take_map_probes` holds a `gm_Options_Traffic` probe with the `TileServer` URL and `cached_only == true` in the last pass, and `hits == 0`.
  - `traffic_status_texts`.
  - `traffic_enter_closes`.
  - Adapt `traffic.rs`.
- [ ] **Step 2 — Run** `cargo test -p airscout --locked --test gui_trafficdlg --test traffic` after Step 3a. Expect FAIL in `traffic_map_opens_no_socket` (today no probe and `tiles::tile_layer`), the baseline, the resize case and the layout.
- [ ] **Step 3a — Interfaces.** Draw through the frame with today's layout and map.
- [ ] **Step 3b — Implement.** Allow entry `tsl_Main` `text` (D-052). Add D-061 (Decision 10) and D-062 (Decision 11). Extend D-052 and D-054. Repoint the rows.
- [ ] **Step 4 — Run** the Step 2 command and the per-task gates. Expect PASS.
- [ ] **Step 5 — Commit** with `git commit -S -m "feat(gui): traffic dialog with anchors and a cache-only map"`.

### Task 21 — Local point elevation and identified elevation requests

`ground_elevation_with` moves on only while the value is `ELV_MISSING`; a missing tile yields `Ok(TILE_MISSING)` and stops the walk at 0 (`services.rs:470-500`, `as-elevation/src/store.rs:303-328`, `model.rs:4-6`). The C# station and horizon lookups treat a missing tile as missing data and try the next model (`MapStationDlg.cs:75-91`, `HorizonDlg.cs:536-560`). The global callers keep their behaviour.

**Files**
- Modify `crates/airscout/src/services.rs:178-240,465-500` (`ServiceEvent::PointElevation`, `point_elevation_with`), `crates/airscout/src/app/{services_trait,services_api,mod}.rs`, `crates/airscout/tests/gui_ref/shell.rs` (`CountingServices` records the new call).
- Test: `services.rs` unit tests; `crates/airscout/tests/services.rs`.

**Interfaces**
- `pub(crate) fn point_elevation_with(enabled: &ElevationEnabled, order: &[ElevationModel], lookup: impl FnMut(ElevationModel) -> Result<i16, ElevationError>) -> f64`: skips disabled models; `Err`, `ELV_MISSING` and `TILE_MISSING` all mean "try the next"; the first other value is the answer; when all miss, 0.0. `ground_elevation_with` is unchanged.
- `pub struct ElevationQuery { pub seq: u64, pub lat: f64, pub lon: f64, pub enabled: ElevationEnabled, pub order: Vec<ElevationModel> }` and `pub struct ElevationAnswer { pub seq: u64, pub m: f64 }` (in `app/mod.rs`).
- `Services::request_point_elevation(&mut self, q: ElevationQuery)`: the same asynchronous pattern as `request_ground_elevations` (`services_trait.rs:153-156`, `services_api.rs:231-240`). The real services look the point up on a worker thread with `point_elevation_with` and `store.elevation(m, lat, lon, false)`, a read of the local elevation store only that never downloads, and answer with `ServiceEvent::PointElevation(ElevationAnswer)`. It never blocks the UI thread. The default answers nothing.
- `pub struct ElevationRequests` (in `app/mod.rs`), owned by each dialog that asks. It stamps its own seqs from a process-wide `static NEXT_ELEVATION_SEQ: AtomicU64` (starting at 1), so no layer needs `AppState` to stamp a request, the Options child included, and an answer for a closed and reopened dialog or for another dialog never matches:
  - `pub fn ask(&mut self, lat: f64, lon: f64, enabled: ElevationEnabled, order: &[ElevationModel]) -> u64`: records a new pending query with a fresh seq and returns it.
  - `pub fn take(&mut self) -> Option<ElevationQuery>`: the pending query, once.
  - `pub fn accept(&mut self, a: &ElevationAnswer) -> Option<f64>`: `Some` only for the seq of the latest `ask`, once.
  - `pub fn clear(&mut self)`: drops the pending query and the latest seq (release, close).
- `AppState::on_point_elevation(&mut self, a: ElevationAnswer)`, called from the `ServiceEvent` match of `on_event` (`app/mod.rs:928-1050`): offers the answer to every `ElevationRequests` an open dialog owns (Task 23: the Options station map's one; Task 24: the horizon dialog's two, one per consumer); only the one whose latest seq matches takes it, so one request state never serves two consumers. In this task it offers to none.
- Callers pass the `ElevationEnabled` of the settings they edit: the Options draft for dialogs opened from Options (`app/dialogs.rs:311` included), the app settings otherwise.

- [ ] **Step 1 — Write the failing tests:**
  - Unit, `services.rs`: `point_elevation_falls_through_tile_missing` (SRTM1 `Ok(TILE_MISSING)`, SRTM3 `Ok(123)` → 123.0), `point_elevation_falls_through_errors`, `point_elevation_skips_disabled_models`, `point_elevation_without_models_is_zero`; *(preservation)* the existing `ground_elevation_with` cases (`services.rs:865-900`).
  - `tests/services.rs`: `elevation_requests_drop_stale_answers`: ask A, B, A (seqs a1, b, a2); answers a1 and b give `None`, a2 gives the value, a repeated a2 gives `None`; after `clear` an answer a2 gives `None`.
  - `tests/services.rs`: `elevation_seqs_never_repeat_across_owners`: two `ElevationRequests` asking in turn get distinct seqs, and each accepts only its own answer.
  - `tests/services.rs`: `real_services_answer_point_elevation_off_thread`: real services over a temp data directory with no elevation database; `request_point_elevation` returns at once, and `ServiceEvent::PointElevation` with the same seq and `m == 0.0` arrives on the event channel within 2 s.
- [ ] **Step 2 — Run** `cargo test -p airscout --locked --lib services` and `cargo test -p airscout --locked --test services` after Step 3a. Expect FAIL in the fall-through, stale, seq and answer cases.
- [ ] **Step 3a — Interfaces.** Add the signatures; `point_elevation_with` delegates to `ground_elevation_with`, `ask` returns 0, `accept` accepts every answer, the real `request_point_elevation` answers nothing.
- [ ] **Step 3b — Implement** as specified.
- [ ] **Step 4 — Run** the Step 2 commands and the per-task gates. Expect PASS.
- [ ] **Step 5 — Commit** with `git commit -S -m "feat(services): local point elevation with identified requests"`.

### Task 22 — Shared StationMap moved out of the wizard

A pure extraction: the wizard behaves as today and stays cache-only.

**Files**
- Create `crates/airscout/src/ui/station_map.rs` (`pub(crate) mod station_map;` in `ui/mod.rs`).
- Modify `crates/airscout/src/ui/dialogs/wizard/user.rs:60-470` (`UserMap` moves out; the page keeps its layout), `crates/airscout/src/ui/dialogs/wizard/mod.rs:26,168,242` (the type, construction and the coverage hook).
- Test: `crates/airscout/tests/gui_firstrunwizard.rs` (`wizard_maps_build_no_online_layer`, `:3081-3150`); `wizard.rs` unchanged.

**Interfaces** (`station_map.rs`)
- `pub(crate) struct StationMap`: today's `UserMap` (`wizard/user.rs:67-220`) with its fields, zoom steps, held position, scale bars, needle drag and recentre, unchanged in behaviour. `pub(crate) fn new() -> Self`.
- `pub(crate) fn show(&mut self, ui: &mut Ui, name: &str, rect: Rect, provider: &TileProvider, store: Option<&Arc<TileStore>>, call: &str, opacity: f32) -> NeedleDrag`, the body of today's `map(ui, rect, st)` (`user.rs:461-560`) with its inputs as parameters: `call` replaces `st.draft.my_call` (the valid-call check `callsign::check(call)` moves inside), `opacity` replaces `st.draft.gui.map_opacity`. It builds its layer only with `tiles::cached_tile_layer` (only with a store), as the wizard does today (D-046), and calls `tiles::record_map_probe(ctx, name, provider, true)`.
- `pub(crate) struct NeedleDrag` (today's struct, `user.rs:310-317`) with its fields made `pub(crate)`, as the wizard reads them today and MapStation reads them in Task 23: `started: bool`, `to: Option<GPoint>` (where a drag with a valid call moved the position), `tip: Option<String>` (the tooltip a running drag set), `stopped: bool`.
- The position and the view stay inside `StationMap` and are set and read through: `pub(crate) fn set_position(&mut self, pos: GPoint, square: Option<[f64; 4]>)` (the needle and the locator square), `pub(crate) fn recentre(&mut self, center: GPoint, zoom: f64)`, `pub(crate) fn zoom(&self) -> f64`, `pub(crate) fn zoom_in(&mut self)`, `pub(crate) fn zoom_out(&mut self)` (whole steps within `0..=20`), `pub(crate) fn center(&self) -> GPoint`, `pub(crate) fn dragging(&self) -> bool`, `pub(crate) fn has_tile_layer(&self) -> bool` (for the wizard's `coverage_has_tile_layer`).
- The wizard calls `StationMap::new()` and passes `tiles::provider_by_name(&s.gui.map_provider, key)`, `&st.draft.my_call` and `st.draft.gui.map_opacity`.

- [ ] **Step 1 — Change the guard test.** `wizard_maps_build_no_online_layer` adds `ui/station_map.rs` to its files and requires `cached_tile_layer` and no `tile_layer` identifier in it. `wizard/user.rs` must no longer contain `cached_tile_layer` itself, but must name `StationMap`.
- [ ] **Step 2 — Run** `cargo test -p airscout --locked --test gui_firstrunwizard --test wizard` after Step 3a. Expect FAIL in the guard (the module is still empty).
- [ ] **Step 3a — Interfaces.** Create `station_map.rs` with the signatures delegating to `UserMap`.
- [ ] **Step 3b — Implement** the move.
- [ ] **Step 4 — Run** the Step 2 command and the per-task gates. Expect PASS, with every wizard user-page test unchanged.
- [ ] **Step 5 — Commit** with `git commit -S -m "refactor(gui): shared station map moved out of the wizard"`.

### Task 23 — MapStationDlg on the shared station map

**Files**
- Modify `crates/airscout/src/ui/dialogs/map_station.rs` (map at `:206`), `crates/airscout/src/ui/options/mod.rs:70-79,1057-1072,1220-1246` (`ViewRequest::Elevation`, the open and `show_map`), `crates/airscout/src/app/maintenance.rs:226-249` (`on_view_request`), `crates/airscout/src/app/mod.rs` (`on_point_elevation`), `docs/gui-deviations.md`.
- Create `docs/gui-reference/MapStationDlg.allow.json` (only if Step 3b needs entries).
- Test: create `crates/airscout/tests/gui_mapstationdlg.rs`; add `observe_map_station_dlg`; modify `ui_stations.rs`.

**C# behaviour** (`MapStationDlg.cs`):
- The constructor sets the provider and zoom 1 (MinZoom 0, MaxZoom 20) and fills `tb_Locator` and `tb_Elevation` (`:32-62`), before Load.
- `GetElevation` tries SRTM1, then SRTM3, then GLOBE, each only when enabled, and gives 0 when all miss (`:75-91`).
- `ValidateDetails` (`:94-171`) colours the locator box PaleGreen or FloralWhite, makes the locator follow the position (auto length), draws the locator polygon in magenta at 3 pt, recentres at zoom 12, 15 or 17 by locator length unless a drag runs, and sets the location and the elevation.
- The locator box moves the position when it is focused and holds a valid locator of 6 or more characters (`:187-207`).
- The needle drags only with a valid call, with the tooltip "Please enter a valid callsign first." (`:209-251`).
- The zoom buttons step within 0..20 (`:257-267`). A zoom change updates `tb_Zoom`, and runs the elevation grid when the overlay is on and the zoom is 17 or more (`:269-288`).
- `tb_Callsign` and `tb_Elevation` (F0) are read-only, and `tb_Zoom` is FloralWhite (`Designer.cs:80-84,173-183,245-256`).

**Interfaces** (`MapStationDlg`: caption "MapStationDlg", client 1008×729, accept and cancel buttons)
- `label19` `[12,9]` 702×60, wrapped.
- `gm_Callsign` `[15,87]` 760×617: a `StationMap` (cache-only, Decision 10).
- `label8` "Callsign:" `[801,117]` with `tb_Callsign` `[875,113]` 107×21, read-only.
- `label11` "Locator:" `[801,144]` with `tb_Locator` `[875,140]` 107×21, coloured like the wizard locator box (`ui/control.rs` constants).
- `label9` "Latitude:" `[801,172]` with `tb_Latitude` `[875,167]`, and `label10` "Longitude:" `[801,201]` with `tb_Longitude` `[875,197]`, both 107×21 and both through `stations::station_coordinate`.
- `label1` "Elevation:" `[801,228]` with `tb_Elevation` `[875,223]` 53×21, read-only F0, and `label2` "m asl" `[938,227]`.
- `cb_Options_StationsMap_OverlayElevation` `[804,267]` 178×46: today's elevation grid with its C# text.
- `label18` "Map Zoom:" `[801,352]`, `btn_Zoom_In` "+" `[875,345]` 30×25, `tb_Zoom` `[914,346]` 30×20 (read-only, D-048 precedent), `btn_Zoom_Out` "-" `[952,345]` 30×25.
- `btn_Cancel` `[804,665]` and `btn_OK` `[907,665]`, both 75×23.
- `ss_Main`/`tsl_Status`. `label3` is an empty 0×13 stub and is not drawn: it has no text and is not compared.
- The locator polygon turns magenta at 3 pt; today it is blue. `START_ZOOM` goes: the map starts at zoom 1 and the first `ValidateDetails` recentres it.
- Keys: Enter means OK; Escape and × mean Cancel.
- Elevation (Task 21), end to end:
  1. The dialog stamps: `pub elevation: ElevationRequests`. A changed valid position calls `self.elevation.ask(lat, lon, enabled, &[Srtm1, Srtm3, Globe])` with `enabled` from the draft the dialog was given; Options does not need `AppState` for it.
  2. Options queues: `OptionsDlg::show_map` takes `dlg.elevation.take()` after `show` (next to `take_grid_request`, `options/mod.rs:1225-1228`) and pushes `ViewRequest::Elevation(q)` onto `view_requests`.
  3. The app sends: `ui/dialogs/mod.rs:82-86` hands the view requests to `AppState::on_view_request` after Options is back in `state.options_dlg`; the new arm `ViewRequest::Elevation(q) => self.services.request_point_elevation(q)` (`app/maintenance.rs:226-249`) returns at once.
  4. The answer comes back to the same open child: `ServiceEvent::PointElevation(a)` reaches `AppState::on_point_elevation`, which calls `OptionsDlg::accept_elevation(&a)` (`pub(crate)`), which forwards to `map_dlg.elevation.accept(&a)` when the station map is open. A closed map, a reopened one or another seq takes nothing.
  - The box shows the accepted value F0; until an answer arrives it keeps the previous value.
- The provider is the Options dialog's `with_tile_provider` value (Task 2).
- The overlay box edits the dialog's own copy. Only OK writes it into the Options draft, together with the position; Cancel and × write nothing (today `options/mod.rs:1220-1236` writes it before matching the result).
- Local jobs on open: one `request_point_elevation` for the valid stored position; a `run_maintenance(ElevationGrid)` only with the overlay on and zoom ≥ 17. The map opens at zoom 1 and the first `ValidateDetails` recentres it to 12, 15 or 17 for an auto-length locator of 6, 8 or 10 characters (`MapStationDlg.cs:136-155`), so with the overlay on a position whose locator has 6 characters starts no grid, and one whose locator has 10 characters (`gui.locator_max_length` 10, a position precise to that length) starts one. No network.

- [ ] **Step 1 — Write the failing tests** in `gui_mapstationdlg.rs`:
  - `map_station_dlg_matches_designer`: `assert_window("MapStationDlg", ..)`, `assert_designer_rects` for the 21 drawn controls with Designer rects, `assert_runtime_rect` for `tsl_Status`, `fit_failures` empty, at every `RENDER_SETTINGS`; at 900×600 `btn_OK` is reachable by scrolling.
  - `zoom_buttons_step_and_show_the_zoom`: with a valid 6-character position the zoom is 12, `+` gives 13 and `tb_Zoom` shows "13"; it stops at 20 and at 0.
  - `locator_follows_the_position_and_recentres`: a JO50AA centre gives `tb_Locator` "JO50AA" and zoom 12.
  - `typed_locator_moves_the_position` (JO60AA).
  - `needle_needs_a_valid_call`: with call "" the drag leaves the position and shows "Please enter a valid callsign first."; with "TE1ST" the drag moves it.
  - `elevation_readout_uses_csharp_order`: on `shell(..)` through Options and its station map button, `CountingServices` records one `request_point_elevation` with `[Srtm1, Srtm3, Globe]` and the draft's enabled models; sending `ServiceEvent::PointElevation(ElevationAnswer { seq: <that seq>, m: 123.4 })` through `Shell::events` shows "123".
  - `stale_elevation_answer_is_dropped`: positions A, B, A; only the answer for the last seq shows; close and reopen, the old answer shows nothing.
  - `grid_follows_overlay_and_zoom`: from the mark before the map button, with the overlay on, a position whose auto-length locator has 6 characters queues one `request_point_elevation` and no `ElevationGrid`; one whose locator has 10 characters (`gui.locator_max_length` 10) queues one `ElevationGrid` too.
  - `station_map_opens_no_socket`: on `shell(..)` with `tile_provider_override = Some(tile_server.provider())`, cache directory present, cold store, open the map through Options; 2 s of frames and a pan: a `gm_Callsign` probe with the `TileServer` URL and `cached_only == true` exists, and `hits == 0`.
  - `ok_without_edit_keeps_stored_position` (91.5 / 181.25 are kept in the draft).
  - `cancel_keeps_the_overlay_setting`: toggle the overlay, Cancel: the draft value is unchanged; toggle and OK: it is written.
  - Adapt `ui_stations.rs`.
- [ ] **Step 2 — Run** `cargo test -p airscout --locked --test gui_mapstationdlg --test ui_stations` after Step 3a. Expect FAIL on zoom, elevation, overlay, socket and layout cases.
- [ ] **Step 3a — Interfaces.** Add `elevation`, `ViewRequest::Elevation` (ignored by `on_view_request`) and `OptionsDlg::accept_elevation` (accepting nothing); the dialog still uses its own map.
- [ ] **Step 3b — Implement.** Allow entry `tsl_Status` `text` (D-052). Extend D-061. Set the seven missing rows to ok and repoint the rest; the `tb_Callsign` note "Shown as a read-only heading." goes.
- [ ] **Step 4 — Run** the Step 2 command and the per-task gates. Expect PASS.
- [ ] **Step 5 — Commit** with `git commit -S -m "feat(gui): station map dialog with zoom and elevation on the shared station map"`.

### Task 24 — HorizonDlg with the map view

**Files**
- Modify `crates/airscout/src/ui/dialogs/{horizon,mod}.rs` (`dialogs/mod.rs:128-145`, write-back of the plot mode), `crates/as-settings/src/gui.rs:133` (`horizon_plot_map` next to `horizon_plot_polar`), `crates/airscout/src/app/dialogs.rs:282-345` (open with `dialog_tile_provider()`, export), `crates/airscout/src/app/mod.rs` (`on_point_elevation` offers the answer to the horizon dialog), `docs/gui-deviations.md`.
- Create `docs/gui-reference/HorizonDlg.allow.json`.
- Test: create `crates/airscout/tests/gui_horizondlg.rs`; add `observe_horizon_dlg`; modify `horizon.rs`.

**C# behaviour** (`HorizonDlg.cs`):
- The construction fills the text fields; the elevation is `ElevationData[lat, lon, ElevationModel]` in F0. The map opens at zoom 8 with a red-dot marker (the call as its tooltip), and the horizon is drawn as a red 3 pt route. The caption is "Radio Horizon of <call>", and Polar is checked when no mode is (`:77-133`).
- `SizeChanged` lays the plot groups out at run time (`:340-355`). Let `width = Form.Width − 50`. `gb_Elevation` sits at `(10, gb_Parameter.Height + 16)` and is `width/2` wide and `Form.Height − gb_Parameter.Height − pa_Buttons.Height − 70` high; `gb_Distance` has the same top and height at left `gb_Elevation.Width + 30`; `gb_Map` sits at `gb_Elevation`'s place and is `gb_Elevation.Width + gb_Distance.Width + 15` wide.
- `DrawHorizonPoint` extends the map bounds and fits them (`:366-393`).
- The radio buttons choose the view; Map shows `gb_Map` and hides the charts (`:473-534`).
- A mouse-down on the map shows "Lat: F8°\nLon: F8°\nElv: <elv>m\n\nQRB: F2km\nQTF: F0°", with the elevation from SRTM1, then SRTM3, then GLOBE; mouse-up hides it (`:536-568`).
- Export (`:292-313`) opens a `SaveFileDialog` with the name `<CALL>_Horizon` + `_SRTM1` if enabled + `_SRTM3` if enabled + (`_GLOBE` if enabled, else `_NONE`) + `_<GetDefaultStepWidth(model) F0>m.csv`.
- The settings are `Horizon_Plot_Cartesian`, `Horizon_Plot_Polar` and `Horizon_Plot_Map` (`app.config:114,117,411`).

**Interfaces** (caption `"Radio Horizon of {call}"`, Designer client 784×562, no Accept or Cancel button, `live_client(true)`)
- `gb_Parameter` "Parameters" `[12,12]` 499×126 holds the eight label and text box pairs at their Designer rects: `label1` "Latitude:", `label2` "Longiitude:", `label3` "Elevation:", `label8` "Antenna Height:", `label4` "K-Factor:", `label5` "QRG:", `label6` "Fresnel Zone F1-Clearance:" and `label7` "Elevation Model". The text boxes are drawn disabled and read-only, as in the Designer.
- `tb_Horizon_Elevation` is filled at open with one local query (Task 21) with only the dialog's model enabled and `order = [model]`, F0; it no longer shows "-" until the run ends. A dialog without an elevation model asks nothing and shows "0".
- Two independent request states, one per consumer, so neither can supersede or clear the other: `HorizonDlg::station_elevation: ElevationRequests` for the open-time readout and `HorizonDlg::pointer_elevation: ElevationRequests` for the map tooltip. Each has its own seqs (Task 21), so an answer names its destination by its seq alone.
- Elevation path, the same boundary as production: the dialog stamps a query (`ask`) on one of the two; `ui/dialogs/mod.rs:128-145` takes both after `show` (`take()` on each) and calls `state.services.request_point_elevation(q)` for each, which returns at once; `ServiceEvent::PointElevation(a)` reaches `AppState::on_point_elevation`, which offers it to `station_elevation.accept(&a)` (fills `tb_Horizon_Elevation`) and to `pointer_elevation.accept(&a)` (fills the tooltip's "Elv:"). A dialog that was closed in between, or whose latest seq differs, takes nothing.
- `gb_Options` "Plot Options" `[517,12]` 251×125, with `panel2` docked Fill. It holds `rb_Horizon_Plot_Polar` `[90,22]`, `rb_Horizon_Plot_Cartesian` `[90,45]` and `rb_Horizon_Plot_Map` `[90,68]`.
- `pa_Buttons` docked Bottom 784×50 holds `btn_Horizon_Calculate` `[507,15]` 75×23, `btn_Horizon_Export` `[588,15]` 104×23 and `btn_Horizon_Cancel` "Back" `[698,15]` 75×23, anchored Bottom and Right.
- `ss_Main` holds `tsl_Main` and the empty `toolStripStatusLabel1`.
- `pub fn plot_rects(client: Rect) -> (Rect, Rect, Rect)` returns `gb_Elevation`, `gb_Distance` and `gb_Map` by the `SizeChanged` formula on the live client, with `Form.Width = client.w + 16` and `Form.Height = client.h + 38` (the WinForms frame of the 800×600 form). Decision 11 (recommended) subtracts 6 pt more from the height, so the groups end where `pa_Buttons` starts: at 784×562 the rects are `[10,142]` 375×348, `[405,142]` 375×348 and `[10,142]` 765×348 (C# formula: 354 high, 6 pt into `pa_Buttons` at y 490). The heights stay above the Designer 340.
- `HorizonDlg::mode: PlotMode { Polar, Cartesian, Map }` and `mode_edited: bool`. It reads `gui.horizon_plot_map`, then `horizon_plot_polar`. The write-back (`dialogs/mod.rs:128-145`) runs only when `mode_edited`: then `horizon_plot_map = mode == Map`, and `horizon_plot_polar = mode == Polar` when Polar or Cartesian was chosen (unchanged for Map). Untouched, the stored pair stays, also a conflicting one. Opened from Options, the write-back goes to the draft only.
- The map view: `gb_Map` "Map" at the third rect of `plot_rects`, with `gm_Horizon` docked Fill inside it (inset as in the Designer: 3 pt left, 16 pt top, 3 pt right and bottom; `HorizonDlg.json` `gm_Horizon` `[3,16]` 276×225 in 282×244): a walkers map with `tiles::cached_tile_layer` (Decision 10) over `AppState::dialog_tile_provider()` taken at open, which calls `tiles::record_map_probe(ctx, "gm_Horizon", ..)`, opening at zoom 8, with a red-dot marker at the station (hover tooltip: the call) and the horizon points as a red 3 pt polyline. The view is fitted to the station and the points as they arrive.
  - A primary-button press asks one query on `pointer_elevation` (`[Srtm1, Srtm3, Globe]`, the enabled models of the settings the dialog was opened with) and shows the C# tooltip text at the pointer; until the answer arrives "Elv: " shows nothing; release hides the tooltip and calls `pointer_elevation.clear()` only. With no model enabled a press asks nothing and shows "Elv: 0m" at once, the C# result when every model is off (`HorizonDlg.cs:536-560`).
  - The tooltip text is `format!("Lat: {:.8}°\nLon: {:.8}°\nElv: {}m\n\nQRB: {:.2}km\nQTF: {:.0}°", ..)`; QRB and QTF come from the existing `as_geo` distance and bearing (`crates/as-geo/src/latlon.rs`).
- Export (Decision 4): written to `<data>/Tmp` under the C# name, built by `pub fn export_file_name(call: &str, enabled: &ElevationEnabled, model: ElevationModel) -> String` (the upper-cased call with `/` and other non-file characters replaced by `_`, then the C# suffixes in order, including the C# `_NONE` when GLOBE is off, and `model.default_step_width_m()` F0). An existing file of that name is replaced; the status shows the path. Today's name `horizon_<call>.csv` (`horizon.rs:437`) goes.
- Keys: none. × means Back.

- [ ] **Step 1 — Write the failing tests** in `gui_horizondlg.rs`:
  - `horizon_dlg_matches_designer_in_chart_modes`: in Polar and in Cartesian, `assert_window("HorizonDlg", ..)` with the allowlist, `assert_designer_rects` for `gb_Parameter` and its children, `gb_Options` and `pa_Buttons`, `fit_failures` empty with no overlap exception.
  - `horizon_dlg_matches_designer_in_map_mode`: `assert_window_in_state("HorizonDlg", .., &["gb_Elevation", "gb_Distance"])`. The reference marks `gb_Map` invisible and `GMapControl` is not a checked kind (`fidelity.rs:74-84,670-679`), so `assert_window` alone does not see the map: `assert_runtime_rect` for `gb_Map` and for `gm_Horizon` (path `["gb_Map"]`) is required, and `gb_Elevation` and `gb_Distance` are absent from the trace.
  - `horizon_chart_groups_follow_size_changed`: in Polar mode (the trace holds `gb_Elevation` and `gb_Distance`, no `gb_Map`), `assert_runtime_rect` for both equals the first two `plot_rects` at 784×562 (values above) and after a drag of the Resize corner by (+100, +60).
  - `horizon_map_group_follows_size_changed`: in Map mode (the trace holds `gb_Map` and `gm_Horizon`, no chart group), `assert_runtime_rect` for `gb_Map` equals the third `plot_rects` and for `gm_Horizon` that rect inset by (3, 16, 3, 3), at 784×562 and after the same drag.
  - `horizon_elevation_filled_at_open`: on `shell(..)`, open through the Options stations tab's Horizon action; one `request_point_elevation` with only the dialog's model and `order == [model]`; sending the answer 321.6 through `Shell::events` makes the box show "322" before any run. With no elevation model (all `elevation_enabled` off), no query and "0".
  - `horizon_plot_mode_round_trips`: Map stores `map = true`; Cartesian gives `map = false, polar = false`.
  - `horizon_untouched_keeps_a_conflicting_pair`: stored `map = true, polar = true`; open, run frames, close: the saved pair is unchanged.
  - `horizon_tooltip_text`: after a press at a known point with an answer of 100, the tooltip equals the `format!` above for that point (exact string).
  - `horizon_stale_elevation_is_dropped`: press A, move and press B; the answer for A does not change B's tooltip; release, then the answer for B shows nothing.
  - `horizon_press_does_not_supersede_the_readout`: open (the station query is pending), press and release on the map before its answer, then deliver the station answer 321.6: the box shows "322"; the pointer answer delivered afterwards changes neither the box nor a tooltip.
  - `horizon_press_without_models_asks_nothing`: all models off; open and press on the map: zero `request_point_elevation` calls after the mark, and the tooltip shows "Elv: 0m".
  - `horizon_map_opens_no_socket`: on `shell(..)` with `tile_provider_override = Some(tile_server.provider())`, cache directory present, cold store, stored `horizon_plot_map = true`; open through the normal opener, 2 s of frames and a press on the map: a `gm_Horizon` probe with the `TileServer` URL and `cached_only == true` exists, and `hits == 0`. (Today the dialog has no map and no probe, so this fails before the feature.)
  - `horizon_export_uses_the_csharp_name`: `export_file_name("te1st/p", SRTM1+GLOBE on, Srtm1)` is `"TE1ST_P_Horizon_SRTM1_GLOBE_<step>m.csv"`, and with GLOBE off `"…_SRTM1_NONE_…"`; Export writes there and replaces an older file.
  - Adapt `horizon.rs`.
- [ ] **Step 2 — Run** `cargo test -p airscout --locked --test gui_horizondlg --test horizon --test web_api` after Step 3a. Expect FAIL on modes, rects, elevation, write-back, tooltip and export.
- [ ] **Step 3a — Interfaces.** Add `PlotMode`, `plot_rects`, `export_file_name`, the field, `station_elevation` and `pointer_elevation` with today's behaviour (no map, no query).
- [ ] **Step 3b — Implement.** Allow entries: `tsl_Main` `text` (D-052). No `moved` or `geometry` entry is needed: the runtime groups keep the Designer order (`gb_Elevation` before `gb_Distance` on one row) and their places are checked with `assert_runtime_rect`. Add D-063. Extend D-055, D-061 and D-062. Set `rb_Horizon_Plot_Map` and `gm_Horizon` to ok and repoint the rows.
- [ ] **Step 4 — Run** the Step 2 command and the per-task gates. Expect PASS.
- [ ] **Step 5 — Commit** with `git commit -S -m "feat(gui): horizon dialog at the designer layout with the map view"`.

### Task 25 — Coverage gate over settled interfaces, documents and final gates

No new production interface: the gate runs the adapters of Tasks 4-24 (`gui_ref/adapters.rs`) and the shell routes below, which are test code.

**Files**
- Create `crates/airscout/tests/gui_dialogs.rs`.
- Modify `docs/gui-reference/gaps.md`, `docs/superpowers/plans/2026-11-26-gui-1to1-windows-outline.md` and `docs/gui-deviations.md` (wording only).

**Interfaces**
- `const DIALOGS: [(&str, Adapter); 18]`, one adapter per ported window (the 20 sections minus the two dead-code windows).
- `const FIT_EXCEPTIONS: &[(&str, &str, &str)]` (window, control, control): empty under Decision 11 option 1; under option 2 it holds (`TrafficDlg`, `groupBox2`, `ss_Main`) and (`HorizonDlg`, `gb_Elevation`|`gb_Distance`|`gb_Map`, `pa_Buttons`), and `fit_failures` gets the window's pairs.
- `struct Route { window: &'static str, open: fn(&mut Shell), local: &'static [&'static str], map: Option<&'static str> }` and `const ROUTES: &[Route]`. `open` drives the normal opener on `shell(..)` and calls `calls.mark()` immediately before the opener's own action (the click or the call that opens the window), so the setup is not counted. Every setup through Options is `Shell::open_options(<tab>)` (Task 2): it answers the opener's `Sizes` job, so the maintenance slot is free, and it settles the tab, so the tab's own requests (the Stations tab's station details) fall before the mark. A setup that needs a job's result answers that job with `Shell::answer` before the mark; fakes only record. `local` lists the expected `Calls::local_jobs()` after the mark, by kind and in order; `map` names the probe the window's map must record. Cleanup has its own route on `root_shell` (no services, so no calls at all).

| Route | Setup before the mark | Opener action | `local` after the mark | `map` |
|---|---|---|---|---|
| LicenseDlg | `open_options` (its default tab) | License button | none | — |
| ElevationCopyrightDlg | Options, Elevation tab | a model's copyright button | none | — |
| PlaneFeedDisclaimerDlg | Options, Planes tab, feed not accepted | the feed's enable box | none | — |
| MapProviderDlg | Options, Map tab, not accepted | the provider combo | none | — |
| SetTimeDlg | PAUSE | double-click on `tb_UTC` | none | — |
| HistoryFromURLDlg | HISTORY mode, analysis panel | "Load History from URL" | none (Start not pressed) | — |
| CleanupDlg | `root_shell` | start | none (no services) | — |
| LocalObstructionsDlg | Options, Stations tab | the obstructions button | none (`obstruction_load` is synchronous and local) | — |
| DatabaseMaintenanceDlg | Options, Database tab | the Stations maintenance button | `run_maintenance(Tables(Stations))` | — |
| DatabaseEditDlg | the maintenance route with its `Tables` answered | "View" on a row, then Yes; then that `View` job is answered with `JobEvent::View` (after the mark, as part of the route, so "Edit Database" is shown) | `run_maintenance(View(Stations, <table>))` | — |
| DeleteSingleStationDlg | Options, Database tab | "Delete Single Station" | none (typing queries nothing; the drop-down is not opened) | — |
| PlaneFeedSettingsDlg | Options, Planes tab | a slot's settings button | none | — |
| WatchlistDlg (main) | main window | "Manage Watchlist" | `load_stations` | — |
| WatchlistDlg (Options) | Options, Watchlist tab | "Manage" | `load_stations` | — |
| PlaneHistoryDlg | HISTORY mode with positions | "Export Plane History" | `run_analysis(PlaneLists)` | — |
| CrossingHistoryDlg | HISTORY mode with positions | "Path Crossing History" | none (Calculate not pressed) | — |
| TrafficDlg | HISTORY mode with positions | "Show All Traffic" | none (Show not pressed) | `gm_Options_Traffic` |
| MapStationDlg (overlay off) | Options, Stations tab, a 6-character position | the station map button | `request_point_elevation` | `gm_Callsign` |
| MapStationDlg (overlay on, 10 characters) | as above, overlay on, `gui.locator_max_length` 10 | the station map button | `request_point_elevation`, `run_maintenance(ElevationGrid)` | `gm_Callsign` |
| HorizonDlg (model, Map mode) | Options, Stations tab, one model enabled, `horizon_plot_map = true` | the Horizon button | `request_point_elevation` (the readout), then one more for the one map press | `gm_Horizon` |
| HorizonDlg (no model) | as above, all models off | the Horizon button | none, also after the map press (Task 24: a press without a model asks nothing) | `gm_Horizon` |

- [ ] **Step 1 — Write the tests:**
  - `every_dialog_matches_designer`: for each adapter at every `RENDER_SETTINGS`, `assert_window` (Horizon in a chart mode).
  - `every_dialog_allowlist_only_deviations`: `assert_allowlist` for every window that has an allow file.
  - `every_dialog_fits_or_scrolls`: `frame.outer` lies inside `frame.viewport`; the bottom-right Designer control is reachable by scrolling into `frame.scroll_viewport`.
  - `no_dialog_text_wraps_elides_or_overlaps`: `fit_failures(.., <the window's FIT_EXCEPTIONS pairs>)` is empty for every adapter.
  - `no_dialog_makes_network_requests`: for each of `ROUTES`, on a fresh `shell(..)` with `tile_provider_override = Some(tile_server.provider())`, the tile cache directory present and a cold store: run `open`, then 10 passes, type `x` into each enabled text field of the window (no field accepts it as a value, so no position moves and no lookup starts), and press its map once if it has one. After the mark `Calls::network() == 0` and `hits == 0`; `Calls::local_jobs()` equals the route's `local`; and when `map` is set, `take_map_probes` of the last pass holds that name with the `TileServer` URL and `cached_only == true`. The window's caption is shown, so the route really opened it.
  - `dead_code_dialogs_are_not_ported`: the `gaps.md` sections of `AircraftDatabaseMaintenanceDlg` and `ScoutBaseDatabaseMaintenanceDlg` hold only `not ported: dead code` rows.
- [ ] **Step 2 — Run** `cargo test -p airscout --locked --test gui_dialogs`. Expect PASS once Tasks 1-24 are in. A failure is fixed in the owning task's code, not in the test.
- [ ] **Step 3 — Documents.**
  - In `gaps.md`, every row of the twenty sections points to its current line, and the Summary table (`gaps.md:1028+`) is updated.
  - In the outline's Phase 5 table (`windows-outline.md:127-151`), add the done columns as Phase 4 did.
  - Add a closing paragraph after the table that mirrors the Phase 4 paragraph (`windows-outline.md:89-101`): the shared frame and key router, the shared station map, the decisions taken, the deviations D-051 to D-063, and what is left for the backlog.
  - Review transient renders of every dialog at the three settings, and do not commit them.
- [ ] **Step 4 — Run** the per-task gates and the final gates:
  - The hosted Linux job of `.github/workflows/ci.yml` (`linux`, lines 24-46) runs on `ubuntu-22.04` and defines no image, so the local gate rebuilds it in the `rust:1.95` image used by the earlier stage gates, with the native packages of `ci.yml:37-40`, the packaging contract tests of `:41-42`, the three commands of `:44-46`, and the hamlib clippy (`libhamlib-dev`):
    ```bash
    docker run --rm -v "$PWD":/w -w /w -e CARGO_TARGET_DIR=/w/target/linux -e CARGO_BUILD_JOBS=2 -e CARGO_INCREMENTAL=0 -e CARGO_PROFILE_DEV_DEBUG=0 -e CARGO_PROFILE_TEST_DEBUG=0 rust:1.95 bash -c 'apt-get update -qq && apt-get install -y --no-install-recommends pkg-config libasound2-dev libgtk-3-dev libayatana-appindicator3-dev libxdo-dev gnupg python3 libhamlib-dev && rustup component add rustfmt clippy && python3 -m unittest discover -s packaging/tests -v </dev/null && cargo fmt --all --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo clippy -p as-cat -p airscout --all-targets --locked --features as-cat/hamlib,airscout/hamlib -- -D warnings'
    ```
    Expected: exit 0, every test result `ok`.
  - The windows-gnu gate, the `windows-cross` job (`ci.yml:50-74`; its runner is `ubuntu-24.04` because the mingw binutils 2.38 of 22.04 reject `-exclude-symbols`; the same `rust:1.95` command is the Stage 4 Windows check, `docs/superpowers/plans/2026-11-24-stage4c-rotator-dde-omnirig.md`):
    ```bash
    docker run --rm -v "$PWD":/w -w /w -e CARGO_TARGET_DIR=/w/target/wingnu -e CARGO_BUILD_JOBS=2 -e CARGO_INCREMENTAL=0 -e CARGO_PROFILE_DEV_DEBUG=0 -e CARGO_PROFILE_TEST_DEBUG=0 rust:1.95 bash -c 'apt-get update -qq && apt-get install -y --no-install-recommends gcc-mingw-w64-x86-64 && rustup target add x86_64-pc-windows-gnu && rustup component add clippy && cargo clippy --workspace --all-targets --locked --target x86_64-pc-windows-gnu -- -D warnings && cargo build --workspace --locked --target x86_64-pc-windows-gnu'
    ```
    Expected: exit 0. `target/linux` and `target/wingnu` count toward the disk budget; `cargo clean --target-dir target/linux` and `--target-dir target/wingnu` afterwards when the budget needs it.
  - Green hosted CI (`ci.yml` `hosted`, macOS and Windows) on the pushed branch, when the owner pushes it.
- [ ] **Step 5 — Commit** with `git commit -S -m "test(gui): whole-dialog fidelity gate and phase 5 documents"`.

## Open owner decisions

All eleven decisions are approved with option 1 (owner 2026-11-29).

### Decision 1 — Dialog frame, modality and captions (Task 1, all dialogs)

C#: every dialog is its own form opened with `ShowDialog`, so it is modal over its owner. It has the Designer `Text`, or a runtime `Text`, as its caption. Four Designer captions are placeholders that stay visible at runtime: "LicenseDlg", "SetTimeDlg", "PlaneHistoryDlg", "MapStationDlg". "DatabaseMaintenanceDlg" is also a Designer placeholder, but the C# replaces it at runtime with `Database.Name`, so it is never seen. Enter and Escape follow `AcceptButton` and `CancelButton` (key table), and the × closes with Cancel. `ElevationCopyrightDlg` closes on `Leave`. The port today mixes `egui::Modal` and non-modal `egui::Window`: Plane History, Crossing History, Traffic and the main-window Watchlist (`plane_history.rs`, `crossing_history.rs`, `traffic.rs`, `watchlist.rs:128`) are non-modal. Escape and a click outside close the Modals.

1. One `DesignerDialog` frame with the stack-wide key router (Task 1). Every dialog is an in-app modal window with the C# caption verbatim (the four visible placeholders included; Database Maintenance shows the database name, as the C# runtime does) and a × button. Enter and Escape act only on the top dialog and only where the Designer sets `AcceptButton` or `CancelButton`. A click outside does nothing, except for `ElevationCopyrightDlg`. Plane History, Crossing History, Traffic and the main-window Watchlist become modal. **(Recommended)**
2. Like 1, with readable captions for the four visible placeholders ("License", "Set Time", "Plane History", "Station Map"). Database Maintenance keeps the database name.
3. Like 1, but Plane History, Crossing History and Traffic stay non-modal, so the main map stays usable while they are open. HistoryFromURL and the Watchlist are modal in this option too: the first configures and starts a download, the second edits the watchlist the main map shows.

**Approved: option 1 (recommended); owner 2026-11-29.**

### Decision 2 — Map provider terms and the provider list (Task 5)

C#: until the terms are accepted, `cb_Options_Map_Provider` offers only "None" and "OpenStreetMap", and every drop-down shows `MapProviderDlg` first. Accept stores an identifier built from the Windows `ProductId`, the UTC time and the Windows user name; Decline stores "" and the short list drops down (`OptionsDlg.cs:1194-1210,1244-1277`). The dialog text reads, verbatim from the resx: "The map selection is part of the Great Maps Open Source library\n(see http://greatmaps.codeplex.com/).\n\nWARNING: This software can access different map providers and may violate their Terms of Service.\n\nBy clicking on Accept you understand that you are\n\n                                    DOING THAT AT YOUR OWN RISK.\n\nThe auhor of this software will not be responsible in any case." The port has no "None" provider, and today it resets a provider it does not list (`map.rs:68-74`).

1. Port the dialog with the text verbatim, plus a Rust-only note `lbl_MapProviderDlg_Port` below the buttons ("AirScout-RS draws its maps with the walkers library, not with Great Maps."; client 24 pt taller). Store only the bool `gui.map_provider_accepted`, with no machine or user data. Every drop-down shows the terms until accepted; after Decline the short list drops down, after Accept the full list. The short list is "OpenStreetMap", plus a stored provider that is not on it, which stays selected and in use. **(Recommended)**
2. Like 1 without the Rust-only note (the client keeps 478×293).
3. Port the dialog only as information: it shows once, and the list is never restricted.

**Approved: option 1 (recommended); owner 2026-11-29.**

### Decision 3 — Date and time pickers (Tasks 6, 8, 20)

C#: `dtp_SetTimeDlg_Start` and the traffic `dtp_*` are `DateTimePicker`s with `CustomFormat` "yyyy-MM-dd HH:mm". `dtp_History_Date` uses the Short format. A picker can never hold an invalid value. egui 0.37 has no date picker except behind the `egui_extras` `datepicker` feature, which is not enabled; enabling it is a new feature, which the constraints forbid.

1. Text fields (`forms::time_field::TimeField`) in the C# format ("yyyy-MM-dd HH:mm"; ISO "yyyy-MM-dd" for the short date, instead of the locale's). Untouched, a field keeps its stored value, seconds included. Edited text that does not parse disables OK, Start or Show, with the format as hover text; a field disabled by the online option never blocks OK. **(Recommended)**
2. Composite fields: one number field each for year, month, day, hour and minute, at the picker's rect.

**Approved: option 1 (recommended); owner 2026-11-29.**

### Decision 4 — Folder selection, staged downloads and export files (Tasks 7, 8, 18, 19, 24)

C#: `tb_History_Select` opens a `FolderBrowserDialog`, and the directory text box is read-only; the download writes and deletes in that directory. The exports open a `SaveFileDialog`:
- Plane History: `InitialDirectory` = Tmp, name `Plane History_<key>_<from>_to_<to>` (`PlaneHistoryDlg.cs:79-80,121-122`).
- Crossing History: no initial directory (the `InitialDirectory` line is commented out, so Windows starts in its last-used folder), name `Path Crossing History_<my>_<dx>_<from>_to_<to>`, `OverwritePrompt = true` (`CrossingHistoryDlg.cs:338-343`).
- Horizon: no initial directory, name `<CALL>_Horizon[_SRTM1][_SRTM3](_GLOBE|_NONE)_<step>m.csv` (`HorizonDlg.cs:292-313`).
- A `SaveFileDialog` asks before it replaces an existing file (`OverwritePrompt` defaults to true).

The port has no native dialogs (no new crates). Today it writes the plane and crossing exports to `<data>/Tmp` under the C# names (`exports.rs:88-92`, `crossing_csv.rs:108-117`) and the horizon export to `<data>/Tmp/horizon_<call>.csv` (`horizon.rs:437`), replacing silently; the history directory is typed.

1. "Select" opens an in-app folder chooser (subfolders, "..", Select, Cancel) that only reads; the directory box stays read-only as in the C#. The download stages its partial and unverified archive and its CSV in a per-run directory under `<data>/Tmp/HistoryStaging`, imports the CSV from there, and publishes only a verified archive and the CSV to the chosen folder, by a hard link or a locked, cancellable `create_new` copy that never replaces a file; a file of the same name that appeared meanwhile is kept (an archive is used), a copy another run is still writing is reported as such and left alone, and a failed copy is reported, left in place and checked again on the next start, so nothing is ever deleted or replaced outside the data directory (Task 7). All three exports write `<data>/Tmp/<C# default name>` (Horizon adopts the C# name, `_NONE` quirk included), replace an existing file of that name without asking, and show the written path in the dialog's status. **(Recommended)**
2. Like 1, but each export first opens an in-app save field prefilled with the C# name and listing the Tmp files, as the Options path export does (D-033), and asks before replacing a file.

Note (both options): each staging removal is checked immediately before it (canonical path inside the data directory, no symbolic link on the way); a local process swapping an ancestor of the data directory between that check and the removal is outside the threat model, and this residual race is accepted.

**Approved: option 1 (recommended); owner 2026-11-29.**

### Decision 5 — History download disclaimer, its sequence and the default URL (Task 8)

C#: `tb_History_URL` defaults to `http://history.adsbexchange.com/Aircraftlist.json/`, the date to 2017-07-01 and the step to 5 (`app.config:393-407`). There is no disclaimer. The port has an empty default URL and a Rust-only disclaimer (`history_url.rs`, `analysis.history_disclaimer_accepted`), which today opens as soon as an unaccepted dialog opens (`history_url.rs:40-49`).

1. Keep the empty default URL and the Rust-only disclaimer, captioned "Get Planes History From URL - Disclaimer". It shows when the user presses Start (click or Enter) while not accepted, never at open. Accept stores the acceptance and runs that one Start; Decline starts nothing and returns to the dialog. **(Recommended)**
2. Like 1, but Accept only stores the acceptance and the user presses Start again.
3. Use the C# default URL and keep the disclaimer as in 1.
4. Use the C# default URL and drop the disclaimer (1:1).

**Approved: option 1 (recommended); owner 2026-11-29.**

### Decision 6 — Message boxes (Tasks 1, 10, 12-14, 18, 19)

C#: Cleanup shows each failed directory in a `MessageBox(ex.Message, dir)` (`CleanupDlg.cs:75-104`). At the end of the table, `DatabaseEditDlg` asks YesNo whether to continue from the beginning, and says "No occurencies found" in an OK box (`DatabaseEditDlg.cs:35-88`). The destructive questions are YesNo boxes: "Delete All Entries" and the "View" CAUTION. A Win32 `MB_YESNO` box has no Cancel: Escape and its close box do nothing, and Enter presses its default button, Yes. The port shows the questions as modal Yes/No windows with the C# texts (`MaintenanceJob::confirmation`, `crates/airscout/src/maintenance.rs:226-254`), closed by Escape and a backdrop click, and the other texts inline.

1. The destructive questions are `message_box` Yes/No windows with the C# titles and texts. Escape, a backdrop click and Enter with nothing focused do nothing; only a click (or Enter on a focused button) answers, so Enter can never delete by default. Information and error boxes go into the dialog's own status: `tsl_Status`, or the Rust-only `lbl_Cleanup_Status` for Cleanup, which has no strip, joined to one line as D-043 does. Find next wraps without asking and says so in `tsl_Status`. **(Recommended)**
2. Like 1, but Enter answers Yes as in Win32.
3. Port every message box 1:1 as a modal window with an OK or Yes/No button.

**Approved: option 1 (recommended); owner 2026-11-29.**

### Decision 7 — Cleanup choices and the settings reset (Tasks 9, 10)

C#: the boxes are User Settings, AirScout Database, ScoutBase Database, Log Directory, "Elevation Directory (up to V1.2.0.7)", Tmp Directory and Plugin Directory. The Log, Elevation and Tmp boxes show their path. User Settings deletes the user config file. The port keeps its settings in the OS config directory, which may lie outside the data directory, while the binding owner rule is that nothing outside the data directory is ever deleted. The port has no Log directory, no legacy elevation directory and no plugins (`gaps.md` CleanupDlg rows). It adds a "Map tile cache" box and a "Continue anyway" button after a failure (`ui/dialogs/cleanup.rs`).

1. "User Settings" writes the defaults through the normal atomic `Settings::save`, whose own temp file next to the settings file may be removed on a failed write (the same path every normal settings save uses today; no user file is deleted). The effect is that of the C# delete: the next start runs the wizard. Omit `cb_LogFiles` and `cb_ElevationFiles` (allowlist `missing`) and leave `cb_PluginFiles` unported. Keep the Rust-only tile-cache box and status label below the buttons and "Continue anyway" on the button row. **(Recommended)**
2. Like 1, but the "User Settings" box is disabled with a note when the settings file lies outside the data dir (hover "The settings file lies outside the data directory and is not reset here."); inside the data directory it resets by writing as in 1.
3. Like 1 without the Rust-only extras. A failure then offers only Retry and Cancel, and the tile cache can no longer be cleaned here.

**Approved: option 1 (recommended); owner 2026-11-29.**

### Decision 8 — Database dialogs (Tasks 12-14)

C#:
- `AircraftDatabaseMaintenanceDlg` and `ScoutBaseDatabaseMaintenanceDlg` are never opened; `DatabaseMaintenanceDlg` serves every database.
- `DatabaseEditDlg` loads all rows. Its grid is not user-editable (`EditMode = EditProgrammatically`); `CellValidating` only stamps the in-memory `LastUpdated` cell, which is never saved.
- In `DeleteSingleStationDlg`, `btn_Delete` does nothing, because it has no handler (`DeleteSingleStationDlg.Designer.cs`), and `cb_Locator` lists the locators of every matched call.

The port caps the view at 10 000 rows (`VIEW_LIMIT`). Its Delete works and asks first (a Rust-only question with no C# analogue), and its locator list is per call.

1. Do not port the two dead dialogs. Keep the 10 000-row cap, with the Rust-only note "Showing the first 10000 of N rows." in `tsl_Status`, N from a row count read with the view. Keep the working Delete with its question, and the per-call locator list. **(Recommended)**
2. Like 1, but load all rows.
3. Like 1, but omit `btn_Delete` (allowlist `missing`) rather than draw a button that does nothing. The dialog can then only look stations up.

**Approved: option 1 (recommended); owner 2026-11-29.**

### Decision 9 — Plane feed settings (Task 15)

C#: the form has no buttons. The feed's settings object is a `PropertyGrid`, and `SaveSettings()` runs whenever the form closes. `lbl_Version` is the plugin assembly version. The port has a key/value editor with OK, Default and Cancel, a "Show credentials" toggle that keeps secrets masked by default, and a URL credential note (`feed_settings.rs`). Its feeds are built in. Today OK always writes the normalised table, also when nothing was edited and also over an invalid or incomplete stored table.

1. Draw the three Designer groups. `pg_Main` is the key/value editor. `lbl_Info` shows the feed info and `lbl_Version` the AirScout-RS version. Keep a Rust-only row below the groups (Show credentials, the note or error, OK, Default, Cancel); the client grows by 38 pt. OK writes only after an edit or Default; untouched, the stored table stays exactly as it was. **(Recommended)**
2. 1:1: no buttons; closing saves, but only after an edit (an untouched close writes nothing, so a malformed or absent stored table is not replaced). Default and Show credentials go; secrets stay masked.

**Approved: option 1 (recommended); owner 2026-11-29.**

### Decision 10 — Map tiles on the station, traffic and horizon maps (Tasks 20, 22-24)

C#: `gm_Callsign`, `gm_Options_Traffic` and `gm_Horizon` load tiles from the configured provider as soon as the dialog shows (`MapStationDlg.cs:32-62`, `TrafficDlg.cs:27-69`, `HorizonDlg.cs:77-133`). Today the port's station and traffic dialogs use `tiles::tile_layer` (`map_station.rs:206`, `traffic.rs:147`), which builds an HTTP fallback behind the store (`tiles.rs:166-184`): on a normal install with a cold cache, opening the dialog fetches at once. A tile path being configured is infrastructure, not consent. The wizard and Options maps are cache-only (`tiles::cached_tile_layer`, D-046, 3A Decision 2).

1. Cache-only for all three, as the wizard: `tiles::cached_tile_layer` over the app's tile store; a missing tile stays blank. On a fresh install the maps stay blank until the main map has cached the area. **(Recommended)**
2. Like 1, plus a Rust-only "Load map tiles" button after the original controls of each map dialog. One click switches that dialog's map to `tiles::tile_layer` until it closes. Tests: zero hits before the click, hits after it, zero again after reopening.
3. Online on open (today's station and traffic behaviour, extended to the horizon map), with the risk named above. Choosing it changes the Global Constraint "Network off by default" for these three maps, and Review Focus 1, Task 25's map routes and the three socket tests then change with it.

**Approved: option 1 (recommended); owner 2026-11-29.**

### Decision 11 — Overlapping default rectangles of Traffic and Horizon (Tasks 20, 24)

C#: in `TrafficDlg`, `groupBox2` `[12,500]` 808×55 ends at y 555, and the docked status strip starts at y 547: 8 pt overlap. In `HorizonDlg`, the `SizeChanged` formula makes the plot groups 354 pt high from y 142, so they end at y 496, while `pa_Buttons` starts at y 490: 6 pt overlap. WinForms paints the later control over the earlier one; the port's fit gate rejects overlaps.

1. Correct the layout without shrinking any control below its Designer size: Traffic's client grows by 8 pt (832×577), so the strip starts at y 555; Horizon's plot groups are 6 pt shorter than the formula (348 pt, above the Designer 340), so they end at `pa_Buttons`. **(Recommended)**
2. Keep the C# geometry and add two named fit exceptions: (`groupBox2`, `ss_Main`) up to 8 pt in Traffic and (`gb_Elevation`|`gb_Distance`|`gb_Map`, `pa_Buttons`) up to 6 pt in Horizon. Traffic then anchors against the Designer 832×569, Horizon uses the formula height, and the two pairs go into Task 25's `FIT_EXCEPTIONS` and into the overlap lists of the two dialog tests.

**Approved: option 1 (recommended); owner 2026-11-29.**

## New deviation entries (to add on implementation)

Each becomes a `## D-NNN` entry with `Window:`, `Differs:`, `Why:` and `Approved:` lines (`Approved: <date> (plan Decision N); owner <date>` once the owner has chosen), plus an allowlist entry where noted. The numbers follow task order; an entry dropped because the owner picks a 1:1 option is removed and the later ones renumbered.

- **D-051 Dialogs as in-app modal windows with a stack-wide key router** (Task 1; Decision 1):
  - every Phase 5 dialog is drawn inside the main window with the C# caption and a × button;
  - Enter and Escape reach only the top dialog and act only per `AcceptButton`/`CancelButton`, two passes after the press and only when the dialog stack was unchanged and free of transitions from the pass before the press to the pass after it; a key pressed while a dialog opens, closes or reopens acts on nothing; while a drop-down is open neither key is routed and Escape closes the drop-down; Enter on a focused button is that button's own click in every pass, not a routed key; a click outside is ignored except by `ElevationCopyrightDlg`;
  - the analysis windows and the main-window Watchlist are modal;
  - the Designer fonts are not used (D-004);
  - no allow entry.
- **D-052 Dialog runtime texts** (Tasks 4-24): the runtime captions, `lbl_Description`, `lbl_Info`, `lbl_Version`, `cb_TmpFiles`, the Cleanup `btn_OK` "Retry", and every `tsl_*` status text; the watchlist add runs at once, so "Adding callsigns to list. Please wait..." never shows. Allow entries: `text`, one per control listed in the tasks.
- **D-053 Map provider terms** (Task 5; Decision 2):
  - a bool flag instead of the machine and user identifier;
  - "OpenStreetMap" alone in the short list (the port has no "None" provider);
  - a stored provider outside the short list is kept, also one the port does not know;
  - `lbl_MapProviderDlg_Port` below the buttons, client 24 pt taller (allow entry: `extra`).
- **D-054 Date and time fields as text** (Tasks 6, 8, 20; Decision 3): `dtp_SetTimeDlg_Start`, `dtp_History_Date`, `dtp_Options_Traffic_Start` and `dtp_Options_Traffic_Stop`; the ISO short date; no allow entry (`DateTimePicker` is not a checked kind).
- **D-055 Folder selection, staged downloads and export files** (Tasks 7, 8, 18, 19, 24; Decision 4):
  - the in-app folder chooser;
  - the history download staged per run under `<data>/Tmp/HistoryStaging`, the CSV included and imported from there, and published without replacing a file; an existing CSV in the chosen folder is kept; a failed or cancelled copy is reported, left in place and checked again on the next start;
  - exports go to `<data>/Tmp` under the C# names (Horizon included) and replace a file of the same name; the path is shown in the status;
  - no allow entry.
- **D-056 History download disclaimer and default URL** (Task 8; Decision 5): the Rust-only disclaimer shown on the first Start; the empty default URL. No allow entry.
- **D-057 Cleanup choices and the settings reset** (Tasks 9, 10; Decision 7):
  - "User Settings" writes the defaults through the normal atomic `Settings::save` instead of deleting the file (option 1; option 2: the box is disabled with a note when the settings file lies outside the data dir);
  - `cb_LogFiles`, `cb_ElevationFiles` and `cb_PluginFiles` (allow entries: `missing`);
  - `cb_Cleanup_Tiles`, `lbl_Cleanup_Status` and `btn_Cleanup_ContinueAnyway`, below and right of the buttons, client 624×370 (allow entries: `extra`).
- **D-058 Dialog message boxes** (Tasks 10, 12, 13, 18, 19; Decision 6): Yes/No questions that ignore Escape, Enter and the backdrop; the Cleanup errors, the Find next end-of-table texts and the export results in the status, each joined to one line; no allow entry.
- **D-059 Database dialogs** (Tasks 12-14; Decision 8):
  - the Aircraft and ScoutBase maintenance dialogs are not ported (dead code);
  - the 10 000-row view, with its note and total;
  - the in-memory `LastUpdated` stamp is not reproduced;
  - Delete in `DeleteSingleStationDlg` works and asks first;
  - per-call locators;
  - the query runs on drop-down, as in the C#;
  - no allow entry.
- **D-060 Plane feed settings** (Task 15; Decision 9):
  - the key/value editor stands in for the `PropertyGrid`;
  - the AirScout-RS version;
  - the Rust-only button row and the grown client; an untouched OK writes nothing (allow entries: `extra` ×5).
- **D-061 Station, traffic and horizon maps** (Tasks 20, 23, 24; Decision 10): cache-only tiles through walkers (`tiles::cached_tile_layer`); the station map shared with the wizard (D-046); no allow entry.
- **D-062 Layout corrections of overlapping rectangles** (Tasks 20, 24; Decision 11): Traffic's client 8 pt taller; Horizon's plot groups 6 pt shorter than the `SizeChanged` formula; no allow entry.
- **D-063 Horizon plot groups at their runtime place** (Task 24): `gb_Elevation`, `gb_Distance` and `gb_Map` sit where `HorizonDlg_SizeChanged` puts them, not at their Designer rects, and follow the live client. This is 1:1 with the C# runtime (`HorizonDlg.cs:340-355`) and needs no owner decision. The order of the groups is the Designer order, so no allow entry is needed; the places are pinned with `assert_runtime_rect`.

## Backlog

**Folded into this plan:**
- Task 4: the Options `text_window` (`options/mod.rs:1249`).
- Task 5: the reset of an unlisted map provider (`map.rs:68-74`).
- Task 7: the deletes in the chosen history directory.
- Task 9: the delete of the settings file outside the data directory.
- Task 14: the query-while-typing of `DeleteStationDlg` and its separate "Matches" combo.
- Task 15: the rewrite of untouched feed settings on OK.
- Task 16: the use of the app status line by the analysis dialogs, and the unassigned export ids.
- Task 17: the two watchlist `show` variants (`watchlist.rs:128,139`).
- Tasks 18 and 19: the Rust-only "Range…" labels.
- Task 22: the duplicated map code that `map_station.rs` would otherwise need.
- Task 23: the overlay written to the draft before Cancel.

**Not in Phase 5 scope:**
- `ReflectionDlg` (a spec non-goal, dead code).
- The C# `Horizon_Plot_Cartesian` setting as its own key (the port derives it from polar and map).
- A native file or folder dialog (needs a new crate).
- The getkey, register, upload and plugin flows (non-goals).
- The upstream fork PRs for the C# slips found here: the no-op `btn_Delete`, `label6` "Date:", the `DatabaseEditDlg` typo "occurencies", and the Horizon export name's `_NONE` when only GLOBE is off. They go upstream at the end of the roadmap with the stage-6 fixes.
