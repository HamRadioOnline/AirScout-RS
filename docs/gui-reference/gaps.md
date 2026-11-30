# GUI 1:1 gap inventory

Upstream pinned at `91b02cb7f4210f3cf1e2cb7c3666ce29b65e69c5`. For every control of every upstream window:
is there Rust logic behind it?

Rows: every checked control (visible, non-empty text, kind in the fidelity list),
every control with a subscribed C# event, and every settings field
(`ComboBox`/`TextBox`/`NumericUpDown`/`CheckBox` and AirScout's `*TextBox`/
`*UpDown`/`*ComboBox`/`PercentageControl` subclasses). The `Rust` column is
`ok <path>:<line>` where the Rust code has the same effect, `missing` where it
does not, or `not ported: <reason>` for the spec's non-goals only.

Paths: `airscout` paths are relative to `crates/airscout/src/` (e.g.
`ui/options/cat.rs:41`); settings fields are under `as-settings/`.

## AircraftDatabaseMaintenanceDlg

| Control | Kind | Text | C# handlers | Rust | Notes |
|---|---|---|---|---|---|
| tsl_Status | ToolStripStatusLabel | Status |  | not ported: dead code | D-059: the C# never opens this form; DatabaseMaintenanceDlg serves every database. |
| groupBox1 | GroupBox | Tables |  | not ported: dead code | D-059: the C# never opens this form; DatabaseMaintenanceDlg serves every database. |
| ch_TableName | ColumnHeader | TableName |  | not ported: dead code | D-059: the C# never opens this form; DatabaseMaintenanceDlg serves every database. |
| ch_Description | ColumnHeader | Description |  | not ported: dead code | D-059: the C# never opens this form; DatabaseMaintenanceDlg serves every database. |
| ch_Entries | ColumnHeader | Entries |  | not ported: dead code | D-059: the C# never opens this form; DatabaseMaintenanceDlg serves every database. |
| ch_Action | ColumnHeader | Action |  | not ported: dead code | D-059: the C# never opens this form; DatabaseMaintenanceDlg serves every database. |
| lbl_Info | Label | The Scoutbase database is containing location and QRV infos. Each information has a unique key: callsign and 6-digit Maidenhead locator square.  The database is periodically updated from a global web database. The operator can modify/add entries. |  | not ported: dead code | D-059: the C# never opens this form; DatabaseMaintenanceDlg serves every database. |

## CleanupDlg

| Control | Kind | Text | C# handlers | Rust | Notes |
|---|---|---|---|---|---|
| label1 | Label | This will cleanup your AirScout database and user settings. Please choose which parts should be erased: |  | ok ui/dialogs/cleanup.rs:53 |  |
| cb_UserSettings | CheckBox | User Settings |  | ok ui/dialogs/cleanup.rs:61 |  |
| cb_AirScout_Database | CheckBox | AirScout Database (Aircraft data and positions) |  | ok ui/dialogs/cleanup.rs:68 |  |
| cb_ScoutBase_Database | CheckBox | ScoutBase Database (Elevation, propagation and station data) |  | ok ui/dialogs/cleanup.rs:75 |  |
| cb_LogFiles | CheckBox | Log Directory |  | missing | D-057: the port has no Log directory; the choice is not offered. |
| cb_ElevationFiles | CheckBox | Elevation Directory (up to V1.2.0.7) |  | missing | D-057: the legacy elevation directory is not part of the port. |
| cb_TmpFiles | CheckBox | Tmp Directory |  | ok ui/dialogs/cleanup.rs:81 |  |
| btn_OK | Button | Continue | Click: btn_OK_Click | ok cleanup.rs:303 | `cleanup.rs` here is the top-level `crates/airscout/src/cleanup.rs`, not `ui/dialogs/cleanup.rs`. |
| btn_Cancel | Button | Cancel | Click: btn_Cancel_Click | ok cleanup.rs:349 | `cleanup.rs` here is the top-level `crates/airscout/src/cleanup.rs`, not `ui/dialogs/cleanup.rs`. |
| cb_PluginFiles | CheckBox | Plugin Directory |  | not ported: plugin download | Plugin support is a spec non-goal. |

## CrossingHistoryDlg

| Control | Kind | Text | C# handlers | Rust | Notes |
|---|---|---|---|---|---|
| tsl_Main | ToolStripStatusLabel | Press Calculate to start... |  | ok ui/dialogs/crossing_history.rs:240 |  |
| label2 | Label | secs. |  | ok ui/dialogs/crossing_history.rs:204 |  |
| label1 | Label | Timespan within two crossings considered as ambiguous: |  | ok ui/dialogs/crossing_history.rs:186 |  |
| ud_Analysis_AmbiguousGap | NumericUpDown |  |  | ok ui/dialogs/crossing_history.rs:195 |  |
| cb_Analysis_CrossingHistory_WithSignlaLevel | CheckBox | Consider crossings with recorded signal level only |  | ok ui/dialogs/crossing_history.rs:177 |  |
| btn_History_Export | Button | Export to CSV | Click: btn_History_Export_Click | ok ui/dialogs/crossing_history.rs:220 |  |
| btn_History_Cancel | Button | Back | Click: btn_History_Cancel_Click | ok ui/dialogs/crossing_history.rs:229 |  |
| btn_History_Calculate | Button | Calculate | Click: btn_History_Calculate_Click | ok ui/dialogs/crossing_history.rs:211 |  |

## DatabaseEditDlg

| Control | Kind | Text | C# handlers | Rust | Notes |
|---|---|---|---|---|---|
| tsl_Status | ToolStripStatusLabel | Status |  | ok ui/dialogs/db_maintenance.rs:220 | D-052, D-058, D-059: the find results and the row cap. |
| dgv_Main | DataGridView |  | CellValidating: dgv_Main_CellValidating, DataError: dgv_Main_DataError, RowsAdded: dgv_Main_RowsAdded, RowValidating: dgv_Main_RowValidating, KeyDown: dgv_Main_KeyDown | ok ui/dialogs/db_maintenance.rs:193 | Read-only, as `EditProgrammatically`; the in-memory `LastUpdated` stamp of `CellValidating` is never saved by the C#, so it is not reproduced. |
| label1 | Label | Find in any column: |  | ok ui/dialogs/db_maintenance.rs:199 |  |
| tb_Search | TextBox |  | TextChanged: tb_Search_TextChanged, KeyDown: tb_Search_KeyDown | ok ui/dialogs/db_maintenance.rs:204 |  |
| btn_FindNext | Button | Find next (F3) | Click: btn_FindNext_Click, KeyDown: btn_FindNext_KeyDown | ok ui/dialogs/db_maintenance.rs:213 |  |

## DatabaseMaintenanceDlg

| Control | Kind | Text | C# handlers | Rust | Notes |
|---|---|---|---|---|---|
| lbl_Description | Label | Database Description |  | ok ui/dialogs/db_maintenance.rs:436 | D-052: the database description. |
| groupBox1 | GroupBox | Tables |  | ok ui/dialogs/db_maintenance.rs:430 |  |
| ch_TableName | ColumnHeader | TableName |  | ok ui/dialogs/db_maintenance.rs:461 |  |
| ch_Description | ColumnHeader | Description |  | ok ui/dialogs/db_maintenance.rs:461 |  |
| ch_Entries | ColumnHeader | Entries |  | ok ui/dialogs/db_maintenance.rs:461 |  |
| ch_Action1 | ColumnHeader | Action 1 |  | ok ui/dialogs/db_maintenance.rs:498 |  |
| tsl_Status | ToolStripStatusLabel | Status |  | ok ui/dialogs/db_maintenance.rs:441 | D-052, D-058: the table read and job failures. |
| ch_Action2 | ColumnHeader | Action 2 |  | ok ui/dialogs/db_maintenance.rs:501 |  |

## DeleteSingleStationDlg

| Control | Kind | Text | C# handlers | Rust | Notes |
|---|---|---|---|---|---|
| label1 | Label | Use this dialog to find and remove a single station/locator combination from the local station database.  CAUTION: You can only remove own entries permanently. If a station/locator combination is part of the global database it would be re-inserted on next update. |  | ok ui/dialogs/delete_station.rs:223 |  |
| cb_Call | ComboBox |  | DropDown: cb_Call_DropDown, SelectedIndexChanged: cb_Call_SelectedIndexChanged, TextChanged: cb_Call_TextChanged, KeyPress: cb_Call_KeyPress | ok ui/dialogs/delete_station.rs:264 |  |
| cb_Locator | ComboBox |  |  | ok ui/dialogs/delete_station.rs:319 |  |
| label2 | Label | Call: |  | ok ui/dialogs/delete_station.rs:227 |  |
| label3 | Label | Locator: |  | ok ui/dialogs/delete_station.rs:236 |  |
| btn_Delete | Button | Delete |  | ok ui/dialogs/delete_station.rs:344 |  |
| btn_Cancel | Button | Cancel |  | ok ui/dialogs/delete_station.rs:246 |  |

## ElevationCopyrightDlg

| Control | Kind | Text | C# handlers | Rust | Notes |
|---|---|---|---|---|---|

## FirstRunWizard

| Control | Kind | Text | C# handlers | Rust | Notes |
|---|---|---|---|---|---|
| wp_TermsAndConditions | WizardPage | Agree to the Terms and C. | Enter: wp_TermsAndConditions_Enter | ok ui/dialogs/wizard/pages.rs:83 |  |
| cb_TermsAndConditions | CheckBox | I agree with the terms and conditions above. | CheckedChanged: cb_TermsAndConditions_CheckedChanged | ok ui/dialogs/wizard/pages.rs:95 |  |
| wp_GeneralCoverage | WizardPage | Select the Covered Area | Enter: wp_GeneralCoverage_Enter | ok ui/dialogs/wizard/coverage.rs:95 |  |
| label6 | Label | CAUTION: Select area of interest just as large to cover a range of 1000-2000km around your qth. Larger areas together with SRTM3 and SRTM1 elevation data will result in extensive disk space usage! |  | ok ui/dialogs/wizard/coverage.rs:138 |  |
| label17 | Label | Select a covered area of your interest by entering lat/long values in the numeric boxes below. |  | ok ui/dialogs/wizard/coverage.rs:105 |  |
| label4 | Label | Max. Latitude (-90 ... + 90): |  | ok ui/dialogs/wizard/coverage.rs:75 |  |
| label3 | Label | Min. Latitude (-90 ... +90): |  | ok ui/dialogs/wizard/coverage.rs:65 |  |
| ud_MaxLat | NumericUpDown |  | ValueChanged: ud_MaxLat_ValueChanged | ok ui/dialogs/wizard/coverage.rs:79 |  |
| ud_MinLat | NumericUpDown |  | ValueChanged: ud_MinLat_ValueChanged | ok ui/dialogs/wizard/coverage.rs:69 |  |
| ud_MaxLon | NumericUpDown |  | ValueChanged: ud_MaxLon_ValueChanged | ok ui/dialogs/wizard/coverage.rs:59 |  |
| label2 | Label | Max. Longitude (-180 ... +180): |  | ok ui/dialogs/wizard/coverage.rs:55 |  |
| label1 | Label | Min. Longitude (-180 ...  +180): |  | ok ui/dialogs/wizard/coverage.rs:45 |  |
| ud_MinLon | NumericUpDown |  | ValueChanged: ud_MinLon_ValueChanged | ok ui/dialogs/wizard/coverage.rs:49 |  |
| gm_Coverage | GMapControl |  | Enter: gm_Coverage_Enter | ok ui/dialogs/wizard/coverage.rs:98 | Shows only map tiles already in the local tile store (D-046). |
| wp_ElevationModel | WizardPage | Elevation Model | Enter: wp_ElevationModel_Enter | ok ui/dialogs/wizard/pages.rs:110 |  |
| cb_ASTER1 | CheckBox | Use ASTER1 Elevation Model (experimental) | CheckedChanged: cb_ASTER1_CheckedChanged | ok ui/dialogs/wizard/pages.rs:150 |  |
| cb_ASTER3 | CheckBox | Use ASTER3 Elevation Model (experimental) | CheckedChanged: cb_ASTER3_CheckedChanged | ok ui/dialogs/wizard/pages.rs:143 |  |
| cb_SRTM1 | CheckBox | Use SRTM1 Elevation Model (not recommended) | CheckedChanged: cb_SRTM1_CheckedChanged | ok ui/dialogs/wizard/pages.rs:136 |  |
| cb_SRTM3 | CheckBox | Use SRTM3 Elevation Model (optional) | CheckedChanged: cb_SRTM3_CheckedChanged | ok ui/dialogs/wizard/pages.rs:129 |  |
| cb_GLOBE | CheckBox | Use GLOBE Elevation Model (strongly recommended) | CheckedChanged: cb_GLOBE_CheckedChanged | ok ui/dialogs/wizard/pages.rs:122 |  |
| wp_GLOBE | WizardPage | GLOBE | Commit: wp_GLOBE_Commit, Enter: wp_GLOBE_Enter, Leave: wp_GLOBE_Leave | ok ui/dialogs/wizard/models.rs:109 | Entry draws the area only; the catalogue loads from "Show coverage" (D-047). |
| lbl_GLOBE_Status | Label | Status |  | ok ui/dialogs/wizard/models.rs:151 |  |
| label5 | Label | (G)lobal (L)and (O)ne-km (B)ase (E)levation Project |  | ok ui/dialogs/wizard/models.rs:148 |  |
| cb_GLOBE_EnableCache | CheckBox | Keep downloaded elevation tiles in cache |  | ok ui/dialogs/wizard/models.rs:138 | Binds its own model (D-047). |
| wp_SRTM3 | WizardPage | SRTM3 | Enter: wp_SRTM3_Enter, Leave: wp_SRTM3_Leave | ok ui/dialogs/wizard/models.rs:109 | Entry draws the area only; the catalogue loads from "Show coverage" (D-047). |
| lbl_SRTM3_Status | Label | Status |  | ok ui/dialogs/wizard/models.rs:151 |  |
| label21 | Label | (S)huttle (R)adar (T)opography (M)ission 3 arcsec |  | ok ui/dialogs/wizard/models.rs:148 |  |
| cb_SRTM3_EnableCache | CheckBox | Keep downloaded elevation tiles in cache |  | ok ui/dialogs/wizard/models.rs:138 | Binds its own model (D-047). |
| wp_SRTM1 | WizardPage | SRTM1 | Enter: wp_SRTM1_Enter, Leave: wp_SRTM1_Leave | ok ui/dialogs/wizard/models.rs:109 | Entry draws the area only; the catalogue loads from "Show coverage" (D-047). |
| lbl_SRTM1_Status | Label | Status |  | ok ui/dialogs/wizard/models.rs:151 |  |
| label7 | Label | (S)huttle (R)adar (T)opography (M)ission 1 arcsec |  | ok ui/dialogs/wizard/models.rs:148 |  |
| cb_SRTM1_EnableCache | CheckBox | Keep downloaded elevation tiles in cache |  | ok ui/dialogs/wizard/models.rs:138 | Binds its own model (D-047). |
| wp_ASTER3 | WizardPage | ASTER3 | Enter: wp_ASTER3_Enter, Leave: wp_ASTER3_Leave | ok ui/dialogs/wizard/models.rs:109 | Entry draws the area only; the catalogue loads from "Show coverage" (D-047). |
| lbl_ASTER3_Status | Label | Status |  | ok ui/dialogs/wizard/models.rs:151 |  |
| label23 | Label | (A)dvanced (S)paceborne (T)hermal (E)mission and (R)eflection 3 arcsec |  | ok ui/dialogs/wizard/models.rs:148 |  |
| cb_ASTER3_EnableCache | CheckBox | Keep downloaded elevation tiles in cache |  | ok ui/dialogs/wizard/models.rs:138 | Binds its own model (D-047). |
| wp_ASTER1 | WizardPage | ASTER1 | Enter: wp_ASTER1_Enter, Leave: wp_ASTER1_Leave | ok ui/dialogs/wizard/models.rs:109 | Entry draws the area only; the catalogue loads from "Show coverage" (D-047). |
| lbl_ASTER1_Status | Label | Status |  | ok ui/dialogs/wizard/models.rs:151 |  |
| label25 | Label | (A)dvanced (S)paceborne (T)hermal (E)mission and (R)eflection 1 arcsec |  | ok ui/dialogs/wizard/models.rs:148 |  |
| cb_ASTER1_EnableCache | CheckBox | Keep downloaded elevation tiles in cache |  | ok ui/dialogs/wizard/models.rs:138 | Binds its own model (D-047). |
| wp_UserDetails | WizardPage | User Details | Enter: wp_UserDetails_Enter | ok ui/dialogs/wizard/user.rs:76 |  |
| label19 | Label | Update your user details here. Exact lat/long values are essential for calculation of the radio horizon. Start with entering a valid callsign into the callsign box. Use the lat/lon textboxes for numeric input or enter a valid Maidenhead Locator. Drag the needle on the map for exact location. Use mouse wheel to zoom in and out. |  | ok ui/dialogs/wizard/user.rs:102 |  |
| label18 | Label | Map Zoom: |  | ok ui/dialogs/wizard/user.rs:177 |  |
| tb_Zoom | TextBox |  |  | ok ui/dialogs/wizard/user.rs:198 |  |
| btn_Zoom_Out | Button | - | Click: btn_Zoom_Out_Click | ok ui/dialogs/wizard/user.rs:187 |  |
| btn_Zoom_In | Button | + | Click: btn_Zoom_In_Click | ok ui/dialogs/wizard/user.rs:182 |  |
| btn_QRZ | Button | QRZ lookup | Click: btn_QRZ_Click | ok ui/dialogs/wizard/user.rs:169 | Looks up only on an explicit click; the result shows in the status strip (D-048). |
| label11 | Label | Locator: |  | ok ui/dialogs/wizard/user.rs:108 |  |
| label10 | Label | Longitude: |  | ok ui/dialogs/wizard/user.rs:110 |  |
| label9 | Label | Latitude: |  | ok ui/dialogs/wizard/user.rs:109 |  |
| label8 | Label | Callsign: |  | ok ui/dialogs/wizard/user.rs:107 |  |
| gm_Callsign | GMapControl |  | OnMarkerEnter: gm_Callsign_OnMarkerEnter, OnMapZoomChanged: gm_Callsign_OnMapZoomChanged, MouseDown: gm_Callsign_MouseDown, MouseMove: gm_Callsign_MouseMove, MouseUp: gm_Callsign_MouseUp | ok ui/dialogs/wizard/user.rs:91 |  |
| tb_Callsign | CallsignTextBox |  | TextChanged: tb_Callsign_TextChanged | ok ui/dialogs/wizard/user.rs:118 | TextChanged looks the callsign up in the station DB and auto-fills latitude/longitude. |
| tb_Locator | LocatorTextBox |  | TextChanged: tb_Locator_TextChanged | ok ui/dialogs/wizard/user.rs:146 |  |
| tb_Longitude | DoubleTextBox |  | TextChanged: tb_Longitude_TextChanged | ok ui/dialogs/wizard/user.rs:136 |  |
| tb_Latitude | DoubleTextBox |  | TextChanged: tb_Latitude_TextChanged | ok ui/dialogs/wizard/user.rs:134 |  |
| wp_PlaneFeeds | WizardPage | Select a Plane Feed | Enter: wp_PlaneFeeds_Enter | ok ui/dialogs/wizard/feeds.rs:26 |  |
| label20 | Label | Plane feeds are necessary to get aircraft positions in real time. You can choose between web feeds, local feeds or dummy feed only for demonstration. You can combine up to three different feeds.  Please enter at least one plane feed to continue. |  | ok ui/dialogs/wizard/feeds.rs:29 |  |
| label16 | Label | Plane Feed 3: |  | ok ui/dialogs/wizard/feeds.rs:21 |  |
| label15 | Label | Plane Feed 2: |  | ok ui/dialogs/wizard/feeds.rs:20 |  |
| label14 | Label | Plane Feed 1: |  | ok ui/dialogs/wizard/feeds.rs:19 |  |
| cb_PlaneFeed3 | ComboBox |  | SelectedIndexChanged: cb_PlaneFeed3_SelectedIndexChanged | ok ui/dialogs/wizard/feeds.rs:21 |  |
| cb_PlaneFeed2 | ComboBox |  | SelectedIndexChanged: cb_PlaneFeed2_SelectedIndexChanged | ok ui/dialogs/wizard/feeds.rs:20 |  |
| cb_PlaneFeed1 | ComboBox |  | SelectedIndexChanged: cb_PlaneFeed1_SelectedIndexChanged | ok ui/dialogs/wizard/feeds.rs:19 |  |
| wp_Finish | WizardPage | Finish | Enter: wp_Finish_Enter | ok ui/dialogs/wizard/pages.rs:68 |  |
| lbl_Finish | Label | Finish statement. |  | ok ui/dialogs/wizard/pages.rs:70 |  |
| tsl_Status | ToolStripStatusLabel | Status. |  | ok ui/dialogs/wizard/frame.rs:68 |  |

## HistoryFromURLDlg

| Control | Kind | Text | C# handlers | Rust | Notes |
|---|---|---|---|---|---|
| label1 | Label | Download from: |  | ok ui/dialogs/history_url.rs:280 |  |
| label2 | Label | Date: |  | ok ui/dialogs/history_url.rs:320 |  |
| btn_History_Start | Button | Start |  | ok ui/dialogs/history_url.rs:358 |  |
| label3 | Label | Use this dialog to download one day of plane positions history and convert it to AirScout's database  import file format. |  | ok ui/dialogs/history_url.rs:268 |  |
| label4 | Label | CAUTION: This will download a large file (abt. 8GB) and will use abt. 50GB of temporary disk space! |  | ok ui/dialogs/history_url.rs:271 |  |
| label5 | Label | Directory: |  | ok ui/dialogs/history_url.rs:298 |  |
| tb_History_Select | Button | Select | Click: tb_History_Select_Click | ok ui/dialogs/history_url.rs:313 | In-app folder chooser, ui/dialogs/folder_dlg.rs (D-055). |
| btn_History_Cancel | Button | Cancel |  | ok ui/dialogs/history_url.rs:368 |  |
| label6 | Label | Date: |  | ok ui/dialogs/history_url.rs:337 |  |
| ud_History_Stepwidth | NumericUpDown |  |  | ok ui/dialogs/history_url.rs:344 |  |
| tb_History_Directory | TextBox |  |  | ok ui/dialogs/history_url.rs:306 |  |
| tb_History_URL | TextBox |  |  | ok ui/dialogs/history_url.rs:287 |  |

## HorizonDlg

| Control | Kind | Text | C# handlers | Rust | Notes |
|---|---|---|---|---|---|
| label1 | Label | Latitude: |  | ok ui/dialogs/horizon.rs:186 |  |
| tb_Horizon_Lat | TextBox |  |  | ok ui/dialogs/horizon.rs:190 |  |
| tb_Horizon_Lon | TextBox |  |  | ok ui/dialogs/horizon.rs:198 |  |
| label2 | Label | Longiitude: |  | ok ui/dialogs/horizon.rs:194 |  |
| tb_Horizon_Elevation | TextBox |  |  | ok ui/dialogs/horizon.rs:206 |  |
| label3 | Label | Elevation: |  | ok ui/dialogs/horizon.rs:202 |  |
| tb_Horizon_K_Factor | TextBox |  |  | ok ui/dialogs/horizon.rs:222 |  |
| label4 | Label | K-Factor: |  | ok ui/dialogs/horizon.rs:218 |  |
| tb_Horizon_QRG | TextBox |  |  | ok ui/dialogs/horizon.rs:230 |  |
| label5 | Label | QRG: |  | ok ui/dialogs/horizon.rs:226 |  |
| tb_Horizon_F1_Clearance | TextBox |  |  | ok ui/dialogs/horizon.rs:238 |  |
| label6 | Label | Fresnel Zone F1-Clearance: |  | ok ui/dialogs/horizon.rs:234 |  |
| tb_Horizon_ElevationModel | TextBox |  |  | ok ui/dialogs/horizon.rs:246 |  |
| label7 | Label | Elevation Model |  | ok ui/dialogs/horizon.rs:242 |  |
| gb_Parameter | GroupBox | Parameters |  | ok ui/dialogs/horizon.rs:555 |  |
| label8 | Label | Antenna Height: |  | ok ui/dialogs/horizon.rs:210 |  |
| tb_Horizon_Height | TextBox |  |  | ok ui/dialogs/horizon.rs:214 |  |
| tsl_Main | ToolStripStatusLabel | Press Calculate to begin calculation. |  | ok ui/dialogs/horizon.rs:601 |  |
| btn_Horizon_Cancel | Button | Back | Click: btn_Horizon_Cancel_Click | ok ui/dialogs/horizon.rs:592 |  |
| btn_Horizon_Export | Button | Export to CSV | Click: btn_Horizon_Export_Click | ok ui/dialogs/horizon.rs:585 |  |
| btn_Horizon_Calculate | Button | Calculate | Click: btn_Horizon_Calculate_Click | ok ui/dialogs/horizon.rs:576 |  |
| gb_Distance | GroupBox | Horizon Distance versus True North [km] |  | ok ui/dialogs/horizon.rs:717 |  |
| gb_Options | GroupBox | Plot Options |  | ok ui/dialogs/horizon.rs:621 |  |
| rb_Horizon_Plot_Map | RadioButton | Map | Click: rb_Horizon_Plot_Map_Click | ok ui/dialogs/horizon.rs:625 |  |
| rb_Horizon_Plot_Polar | RadioButton | Polar | Click: rb_Horizon_Plot_Polar_Click | ok ui/dialogs/horizon.rs:626 |  |
| rb_Horizon_Plot_Cartesian | RadioButton | Cartesian | Click: rb_Horizon_Plot_Cartesian_Click | ok ui/dialogs/horizon.rs:628 |  |
| gm_Horizon | GMapControl |  | MouseDown: gm_Horizon_MouseDown, MouseUp: gm_Horizon_MouseUp | ok ui/dialogs/horizon.rs:753 | Cache-only map (D-061). |
| gb_Elevation | GroupBox | Minimum Elevation Angle versus True North [deg] |  | ok ui/dialogs/horizon.rs:703 |  |

## LicenseDlg

| Control | Kind | Text | C# handlers | Rust | Notes |
|---|---|---|---|---|---|
| btn_Options_License_OK | Button | Close |  | ok ui/dialogs/text_dlgs.rs:35 |  |

## LocalObstructionsDlg

| Control | Kind | Text | C# handlers | Rust | Notes |
|---|---|---|---|---|---|
| btn_Cancel | Button | Cancel |  | ok ui/dialogs/obstructions.rs:133 |  |
| btn_OK | Button | OK |  | ok ui/dialogs/obstructions.rs:139 |  |
| btn_ClearAll | Button | Clear All | Click: btn_ClearAll_Click | ok ui/dialogs/obstructions.rs:126 |  |
| label1 | Label | Fill in your local obstructions here. You can set obe obstruction per degree azimuth. Please enter the distance to obstruction and the obstructions' height above ground. |  | ok ui/dialogs/obstructions.rs:123 |  |

## MapDlg

| Control | Kind | Text | C# handlers | Rust | Notes |
|---|---|---|---|---|---|
| sc_Map | SplitContainer |  | SplitterMoved: sc_Map_SplitterMoved | ok ui/mod.rs:160 | The bottom panel collapses on News and in Multi mode. |
| tc_Map | TabControl |  | Selecting: tc_Map_Selecting | ok ui/mod.rs:188 |  |
| tp_Map | TabPage | Map | Enter: tp_Map_Enter | ok ui/mod.rs:35 |  |
| gm_Main | GMapControl |  | OnMarkerClick: gm_Main_OnMarkerClick, OnMarkerEnter: gm_Main_OnMarkerEnter, OnMarkerLeave: gm_Main_OnMarkerLeave, OnPositionChanged: gm_Main_OnPositionChanged, OnTileLoadComplete: gm_Main_OnTileLoadComplete, OnMapDrag: gm_Main_OnMapDrag, OnMapZoomChanged: gm_Main_OnMapZoomChanged, SizeChanged: gm_Main_SizeChanged, Paint: gm_Main_Paint, MouseDown: gm_Main_MouseDown, MouseMove: gm_Main_MouseMove, MouseUp: gm_Main_MouseUp | ok ui/map.rs:282 |  |
| tp_News | TabPage | Latest News | Enter: tp_News_Enter | ok ui/news.rs:6 | Opens the configured URL in the system browser (D-008). News checks are opt-in (D-013). |
| tc_Main | TabControl |  | DrawItem: tc_Main_DrawItem, SelectedIndexChanged: tc_Main_SelectedIndexChanged, Selecting: tc_Main_Selecting | ok ui/mod.rs:217 |  |
| tp_Elevation | TabPage | Path Profile | Enter: tp_Elevation_Enter, Resize: tp_Elevation_Resize | ok ui/mod.rs:39 |  |
| tp_Spectrum | TabPage | Spectrum | Enter: tp_Spectrum_Enter, Resize: tp_Spectrum_Resize | ok ui/mod.rs:40 |  |
| gb_Spectrum_NearestInfo | GroupBox | Nearest Plane Info |  | ok ui/spectrum.rs:66 |  |
| lbl_Nearest_Dist | Label | 0 |  | ok ui/spectrum.rs:263 |  |
| label22 | Label | Distance: |  | ok ui/spectrum.rs:261 |  |
| lbl_Nearest_Call | Label | 0 |  | ok ui/spectrum.rs:223 |  |
| label21 | Label | Call: |  | ok ui/spectrum.rs:221 |  |
| lbl_Nearest_Angle | Label | 0 |  | ok ui/spectrum.rs:255 |  |
| label7 | Label | Angle: |  | ok ui/spectrum.rs:253 |  |
| lbl_Nearest_Alt | Label | 0 |  | ok ui/spectrum.rs:247 |  |
| label4 | Label | Altitude: |  | ok ui/spectrum.rs:245 |  |
| lbl_Nearest_Cat | Label | 0 |  | ok ui/spectrum.rs:239 |  |
| label5 | Label | Category: |  | ok ui/spectrum.rs:237 |  |
| lbl_Nearest_Type | Label | 0 |  | ok ui/spectrum.rs:231 |  |
| label2 | Label | Type: |  | ok ui/spectrum.rs:229 |  |
| gb_Spectrum_Status | GroupBox | Status |  | ok ui/spectrum.rs:86 |  |
| tb_Spectrum_Status | TextBox |  |  | ok ui/spectrum.rs:152 |  |
| gb_NearestPlaneMap | GroupBox | Nearest Plane Map |  | ok ui/spectrum.rs:104 | Contains the independent nearest-plane map and its overlays. |
| gb_Spectrum | GroupBox | Spectrum |  | ok ui/spectrum.rs:130 |  |
| tp_Analysis | TabPage | Analysis | Enter: tp_Analysis_Enter, Leave: tp_Analysis_Leave | ok ui/mod.rs:41 |  |
| gb_Analysis_Player | GroupBox | Player | SizeChanged: gb_Analysis_Player_SizeChanged | ok ui/analysis.rs:566 |  |
| dtp_Analysis_MaxValue | DateTimePicker |  | ValueChanged: dtp_Analysis_MaxValue_ValueChanged | ok ui/analysis.rs:705 |  |
| dtp_Analysis_MinValue | DateTimePicker |  | ValueChanged: dtp_Analysis_MinValue_ValueChanged | ok ui/analysis.rs:699 |  |
| sb_Analysis_Play | ScrollBarEx |  | Scroll: sb_Analysis_Play_Scroll, SizeChanged: sb_Analysis_Play_SizeChanged | ok ui/analysis.rs:737 |  |
| gb_Analysis_Controls | GroupBox | Controls |  | ok ui/analysis.rs:573 | Five vector glyphs in place of the original bitmaps (D-007). |
| btn_Analysis_FastForward | Button |  | Click: btn_Analysis_FastForward_Click | ok ui/analysis.rs:597 |  |
| btn_Analysis_Forward | Button |  | Click: btn_Analysis_Forward_Click | ok ui/analysis.rs:591 |  |
| btn_Analysis_Pause | Button |  | Click: btn_Analysis_Pause_Click | ok ui/analysis.rs:585 |  |
| btn_Analysis_Back | Button |  | Click: btn_Analysis_Back_Click | ok ui/analysis.rs:583 |  |
| btn_Analysis_Rewind | Button |  | Click: btn_Analysis_Rewind_Click | ok ui/analysis.rs:578 |  |
| gb_Analysis_Functions | GroupBox | Functions |  | ok ui/analysis.rs:406 |  |
| btn_Analysis_Plane_History | Button | Export Plane History | Click: btn_Analysis_Plane_History_Click | ok ui/analysis.rs:443 |  |
| btn_Analysis_CrossingHistory | Button | Crossing History | Click: btn_Analysis_CrossingHistory_Click | ok ui/analysis.rs:432 |  |
| btn_Analysis_Path_SaveToFile | Button | Export Path | Click: btn_Analysis_Path_SaveToFile_Click | ok ui/analysis.rs:421 |  |
| btn_Analysis_Planes_ShowTraffic | Button | Show All Traffic | Click: btn_Analysis_Planes_ShowTraffic_Click | ok ui/analysis.rs:410 |  |
| gb_Analysis_Database | GroupBox | Database |  | ok ui/analysis.rs:245 |  |
| tb_Analysis_Status | TextBox |  |  | ok ui/analysis.rs:294 |  |
| btn_Analysis_Planes_History | Button | Load History from URL | Click: btn_Analysis_Planes_History_Click | ok ui/analysis.rs:261 |  |
| btn_Analysis_Planes_Clear | Button | Clear Positions | Click: btn_Analysis_Planes_Clear_Click | ok ui/analysis.rs:285 |  |
| btn_Analysis_Planes_Save | Button | Save Positions to File | Click: btn_Analysis_Planes_Save_Click | ok ui/analysis.rs:274 |  |
| btn_Analysis_Planes_Load | Button | Load Positions from File | Click: btn_Analysis_Planes_Load_Click | ok ui/analysis.rs:250 |  |
| gb_Analysis_Mode | GroupBox | Analysis |  | ok ui/analysis.rs:205 |  |
| btn_Analysis_OFF | Button | OFF | Click: btn_Analysis_OFF_Click | ok ui/analysis.rs:227 |  |
| btn_Analysis_ON | Button | ON | Click: btn_Analysis_ON_Click | ok ui/analysis.rs:213 |  |
| gb_Analysis_Time | GroupBox | Time |  | ok ui/analysis.rs:455 |  |
| label15 | Label | sec. |  | ok ui/analysis.rs:478 |  |
| label14 | Label | Stepwidth: |  | ok ui/analysis.rs:463 |  |
| tb_Analysis_Stepwidth | TextBox |  |  | ok ui/analysis.rs:467 |  |
| tb_Analysis_Time | TextBox |  |  | ok ui/analysis.rs:456 |  |
| tsl_Status | ToolStripStatusLabel | No Messages. |  | ok ui/status.rs:114 |  |
| tsl_Calculations | ToolStripStatusLabel | Calculations. |  | ok ui/status.rs:91 |  |
| tsl_Database | ToolStripStatusLabel | Database status. |  | ok ui/status.rs:85 |  |
| tsl_Database_LED_Aircraft | ToolStripStatusLabel | Aircraft database status LED |  | ok ui/status.rs:22 |  |
| tsl_Database_LED_Stations | ToolStripStatusLabel | Station database status LED |  | ok ui/status.rs:27 |  |
| tsl_Database_LED_Rig | ToolStripStatusLabel | Rig database status LED |  | ok ui/status.rs:31 |  |
| tsl_Database_LED_GLOBE | ToolStripStatusLabel | GLOBE database status LED |  | ok ui/status.rs:33 |  |
| tsl_Database_LED_SRTM3 | ToolStripStatusLabel | SRTM3 database status LED |  | ok ui/status.rs:38 |  |
| tsl_Database_LED_SRTM1 | ToolStripStatusLabel | SRTM3 database status LED |  | ok ui/status.rs:44 | The tooltip identifies SRTM1 (D-011). |
| tsl_Database_LED_ASTER3 | ToolStripStatusLabel | ASTER3 database status LED |  | ok ui/status.rs:49 |  |
| tsl_Database_LED_ASTER1 | ToolStripStatusLabel | ASTER1 database status LED |  | ok ui/status.rs:54 |  |
| tsl_Track | ToolStripStatusLabel | TRK |  | ok ui/status.rs:172 |  |
| tsl_Rot | ToolStripStatusLabel | ROT |  | ok ui/status.rs:182 |  |
| tsl_CAT | ToolStripStatusLabel | CAT |  | ok ui/status.rs:201 |  |
| btn_Map_PlayPause | Button |  | Click: btn_Map_PlayPause_Click | ok ui/control.rs:561 | Text in place of the original bitmap (D-007). |
| btn_Map_Save | Button | Save | Click: btn_Map_Save_Click | ok ui/control.rs:547 | Saves a window screenshot in Tmp with the band, callsigns and timestamp in the filename. Rust writes PNG (D-009). |
| btn_Options | Button | Options | Click: btn_Options_Click | ok ui/control.rs:537 |  |
| cb_Band | ComboBox |  | SelectedIndexChanged: cb_Band_SelectedIndexChanged | ok ui/control.rs:114 |  |
| tb_QTF | TextBox |  |  | ok ui/control.rs:458 |  |
| tb_QRB | TextBox |  |  | ok ui/control.rs:457 |  |
| gb_Map_Alarms | GroupBox | Alarms |  | ok ui/control.rs:598 |  |
| cb_Alarms_Activate | CheckBox | Activate Alarms | CheckedChanged: cb_Alarms_Activate_CheckedChanged | ok ui/control.rs:602 |  |
| gb_Map_Zoom | GroupBox | Map Zoom |  | ok ui/control.rs:484 |  |
| cb_AutoCenter | CheckBox | Auto Center |  | ok ui/control.rs:520 |  |
| tb_Zoom | TextBox |  |  | ok ui/control.rs:503 | Read-only zoom level, updated after map zoom changes. |
| btn_Zoom_Out | Button | - | Click: btn_Zoom_Out_Click | ok ui/control.rs:510 |  |
| btn_Zoom_In | Button | + | Click: btn_Zoom_In_Click | ok ui/control.rs:492 |  |
| gb_Map_Filter | GroupBox | Planes Filter |  | ok ui/control.rs:583 |  |
| tb_Planes_Filter_Min_Alt | Int32TextBox |  |  | ok ui/control.rs:663 |  |
| tb_Planes_Filter_Max_Circumcircle | Int32TextBox |  |  | ok ui/control.rs:652 |  |
| label12 | Label | km |  | ok ui/control.rs:637 |  |
| label13 | Label | Max. Circ.: |  | ok ui/control.rs:619 |  |
| cb_Planes_Filter_Min_Cat | ComboBox |  | SelectedIndexChanged: cb_Planes_Filter_Min_Category_SelectedIndexChanged | ok ui/control.rs:672 |  |
| label11 | Label | Min. Cat: |  | ok ui/control.rs:631 |  |
| label10 | Label | m |  | ok ui/control.rs:643 |  |
| label9 | Label | Min. Alt.: |  | ok ui/control.rs:625 |  |
| sc_Main | SplitContainer |  | SplitterMoved: sc_Main_SplitterMoved | ok ui/mod.rs:105 |  |
| tc_Control | TabControl |  | DrawItem: tc_Control_DrawItem, Selecting: tc_Control_Selecting | ok ui/control.rs:143 |  |
| tp_Control_Single | TabPage | Single | Enter: tp_Control_Single_Enter | ok ui/control.rs:30 |  |
| gb_Map_Info | GroupBox | Info |  | ok ui/control.rs:377 |  |
| cb_DXCall | CallsignComboBox |  | DropDown: cb_DXCall_DropDown, SelectedIndexChanged: cb_DXCall_SelectedIndexChanged, TextChanged: cb_DXCall_TextChanged | ok ui/control.rs:425 | Sorted watchlist calls. Edits and selections use the latest stored position. |
| cb_DXLoc | LocatorComboBox |  | DropDown: cb_DXLoc_DropDown, SelectedIndexChanged: cb_DXLoc_SelectedIndexChanged, SelectionChangeCommitted: cb_DXLoc_SelectionChangeCommittedWithNoUpdate, TextChanged: cb_DXLoc_TextChanged | ok ui/control.rs:443 | Lists stored locators newest first and applies the selected coordinates. |
| cb_MyLoc | LocatorComboBox |  | DropDown: cb_MyLoc_DropDown, SelectedIndexChanged: cb_MyLoc_SelectedIndexChanged, SelectionChangeCommitted: cb_MyLoc_SelectionChangeCommittedWithNoUpdate, TextChanged: cb_MyLoc_TextChanged | ok ui/control.rs:409 | Lists stored locators newest first and applies the selected coordinates. |
| cb_MyCall | CallsignComboBox |  | DropDown: cb_MyCall_DropDown, SelectedIndexChanged: cb_MyCall_SelectedIndexChanged, TextChanged: cb_MyCall_TextChanged | ok ui/control.rs:391 | My Calls in MRU order. Edits and selections use the latest stored position. |
| label6 | Label | QTF |  | ok ui/control.rs:458 |  |
| label16 | Label | QRB |  | ok ui/control.rs:457 |  |
| label17 | Label | DX Loc |  | ok ui/control.rs:443 |  |
| label18 | Label | DX Call |  | ok ui/control.rs:425 |  |
| label19 | Label | My Loc |  | ok ui/control.rs:409 |  |
| label20 | Label | My Call |  | ok ui/control.rs:391 |  |
| tp_Control_Multi | TabPage | Multi | Enter: tp_Control_Multi_Enter | ok ui/control.rs:31 |  |
| lv_Control_Watchlist | ListView |  | ColumnClick: lv_Control_Watchlist_ColumnClick, ColumnWidthChanged: lv_Control_Watchlist_ColumnWidthChanged, DrawColumnHeader: lv_Control_Watchlist_DrawColumnHeader, DrawItem: lv_Control_Watchlist_DrawItem, DrawSubItem: lv_Control_Watchlist_DrawSubItem, ItemCheck: lv_Control_Watchlist_ItemCheck, ItemChecked: lv_Control_Watchlist_ItemChecked, ItemMouseHover: lv_Control_Watchlist_ItemMouseHover, SelectedIndexChanged: lv_Control_Watchlist_SelectedIndexChanged, MouseMove: lv_Control_Watchlist_MouseMove, Resize: lv_Control_Watchlist_Resize | ok ui/multi.rs:63 |  |
| ch_Control_Watchlist_Call | ColumnHeader | Call |  | ok ui/multi.rs:91 |  |
| ch_Control_Watchlist_Loc | ColumnHeader | Loc |  | ok ui/multi.rs:98 |  |
| btn_Control_Manage_Watchlist | Button | Manage Watchlist | Click: btn_Control_Manage_Watchlist_Click | ok ui/multi.rs:72 |  |
| tp_Control_Options | TabPage | Opt | Enter: tp_Control_Options_Enter | ok ui/control.rs:32 |  |
| label1 | Label | UTC |  | ok ui/control.rs:91 |  |
| tb_UTC | TextBox |  |  | ok ui/control.rs:101 |  |
| label8 | Label | Band |  | ok ui/control.rs:110 |  |
| gb_Map_Buttons | GroupBox | Control |  | ok ui/control.rs:533 |  |

## MapProviderDlg

| Control | Kind | Text | C# handlers | Rust | Notes |
|---|---|---|---|---|---|
| btn_MapProviderDlg_Decline | Button | Decline |  | ok ui/dialogs/map_provider.rs:71 |  |
| btn_MapProviderDlg_Accept | Button | Accept |  | ok ui/dialogs/map_provider.rs:64 |  |

## MapStationDlg

| Control | Kind | Text | C# handlers | Rust | Notes |
|---|---|---|---|---|---|
| label19 | Label | Update station details here. Exact lat/long values are essential for calculation of the radio horizon. Use the lat/lon textboxes for numeric input or enter a valid Maidenhead Locator. Drag the needle on the map for exact location. Use mouse wheel or +/- buttons to zoom in and out. |  | ok ui/dialogs/map_station.rs:480 |  |
| label18 | Label | Map Zoom: |  | ok ui/dialogs/map_station.rs:522 |  |
| tb_Zoom | TextBox |  |  | ok ui/dialogs/map_station.rs:539 |  |
| btn_Zoom_Out | Button | - | Click: btn_Zoom_Out_Click | ok ui/dialogs/map_station.rs:528 |  |
| btn_Zoom_In | Button | + | Click: btn_Zoom_In_Click | ok ui/dialogs/map_station.rs:523 |  |
| label11 | Label | Locator: |  | ok ui/dialogs/map_station.rs:482 |  |
| label10 | Label | Longitude: |  | ok ui/dialogs/map_station.rs:484 |  |
| label9 | Label | Latitude: |  | ok ui/dialogs/map_station.rs:483 |  |
| label8 | Label | Callsign: |  | ok ui/dialogs/map_station.rs:481 |  |
| gm_Callsign | GMapControl |  | OnMarkerEnter: gm_Callsign_OnMarkerEnter, OnMapZoomChanged: gm_Callsign_OnMapZoomChanged, MouseDown: gm_Callsign_MouseDown, MouseMove: gm_Callsign_MouseMove, MouseUp: gm_Callsign_MouseUp | ok ui/dialogs/map_station.rs:468 |  |
| tb_Callsign | CallsignTextBox |  |  | ok ui/dialogs/map_station.rs:487 |  |
| tb_Longitude | DoubleTextBox |  | TextChanged: tb_Longitude_TextChanged | ok ui/dialogs/map_station.rs:495 |  |
| tb_Latitude | DoubleTextBox |  | TextChanged: tb_Latitude_TextChanged | ok ui/dialogs/map_station.rs:493 |  |
| btn_Cancel | Button | Cancel | Click: btn_Cancel_Click | ok ui/dialogs/map_station.rs:555 |  |
| btn_OK | Button | OK |  | ok ui/dialogs/map_station.rs:561 |  |
| label1 | Label | Elevation: |  | ok ui/dialogs/map_station.rs:563 |  |
| tb_Elevation | DoubleTextBox |  |  | ok ui/dialogs/map_station.rs:566 |  |
| label2 | Label | m asl |  | ok ui/dialogs/map_station.rs:571 |  |
| tsl_Status | ToolStripStatusLabel | Status |  | ok ui/dialogs/map_station.rs:576 |  |
| tb_Locator | LocatorTextBox |  | TextChanged: tb_Locator_TextChanged | ok ui/dialogs/map_station.rs:505 |  |
| cb_Options_StationsMap_OverlayElevation | CheckBox | Overlay Elevation Grid  (on zom levels >= 17) | CheckedChanged: cb_Options_StationsMap_OverlayElevation_CheckedChanged | ok ui/dialogs/map_station.rs:586 |  |

## OptionsDlg

| Control | Kind | Text | C# handlers | Rust | Notes |
|---|---|---|---|---|---|
| btn_Options_OK | Button | OK |  | ok ui/options/mod.rs:1063 |  |
| btn_Options_Cancel | Button | Cancel |  | ok ui/options/mod.rs:1077 |  |
| btn_Options_Import_Callsigns | Button | Select File | Click: btn_Options_Import_Callsigns_Click | ok ui/options/database.rs:382 | Writes at once; bad lines are skipped and counted (D-032). |
| btn_Options_MyUpdate | Button | Send Update! | Click: btn_Options_MyUpdate_Click | not ported: upload | Sharing QRV data is a spec non-goal. |
| btn_Options_DXUpdate | Button | Send Update! | Click: btn_Options_DXUpdate_Click | not ported: upload | Sharing QRV data is a spec non-goal. |
| btn_Options_DeleteAllElevationPaths | Button | Delete All Elevation Paths | Click: btn_Options_DeleteAllElevationPaths_Click | ok ui/options/database.rs:401 |  |
| btn_Options_DeleteAllPropagationPaths | Button | Delete All Propagation Paths | Click: btn_Options_DeleteAllPropagationPaths_Click | ok ui/options/database.rs:408 |  |
| btn_Options_Open_TmpDirectory | Button | Open AirScout Tmp Directory in Explorer Window | Click: btn_Options_Open_TmpDirectory_Click | ok ui/options/misc.rs:51 | The data directory's Tmp folder, created on the click (D-038). |
| btn_Options_Open_LogDirectory | Button | Open AirScout Log Directory in Explorer Window | Click: btn_Options_Open_LogDirectory_Click | missing | Omitted by Decision 4 (D-038, allowlisted). |
| btn_DeleteAllMapTiles | Button | Delete All Map Tiles | Click: btn_DeleteAllMapTiles_Click | ok ui/options/database.rs:415 |  |
| btn_Options_Open_PluginDirectory | Button | Open AirScout Plugin Directory in Explorer Window | Click: btn_Options_Open_PluginDirectory_Click | not ported: plugin download | Plugin support is a spec non-goal; omitted by Decision 4 (D-038, allowlisted). |
| btn_Options_Open_AirScoutDirectory | Button | Open AirScout Program Directory in Explorer Window | Click: btn_Options_Open_AirScoutDirectory_Click | ok ui/options/misc.rs:38 | The directory of the running executable (D-038). |
| pb_Donate | PictureBox |  | Click: pb_Donate_Click | ok ui/options/misc.rs:69 | A "Donate" text button opening Donate_URL on click (D-039). |
| rb_Options_Track_UDP_AirScout | RadioButton | UDP Broadcast (AirScout) Az/El | CheckedChanged: gb_Options_Track_UDP_CheckedChanged | ok ui/options/track.rs:239 |  |
| tb_Options_Track_DialFreq | LongTextBox |  | TextChanged: tb_Options_CAT_DialFreq_TextChanged | ok ui/options/track.rs:508 |  |
| btn_DeleteSingleStation | Button | Delete Single Station | Click: btn_DeleteSingleStation_Click | ok ui/options/database.rs:422 |  |
| btn_Options_LocalObstructions | Button | Manage | Click: btn_Options_LocalObstructions_Click | ok ui/options/stations.rs:566 |  |
| btn_Options_DXHorizon | Button | Radio Horizon | Click: btn_Options_DXHorizon_Click | ok ui/options/stations.rs:819 |  |
| btn_DXCall_QRZ | Button | QRZ lookup | Click: btn_DXCall_QRZ_Click | ok ui/options/stations.rs:832 |  |
| btn_Options_MyHorizon | Button | Radio Horizon | Click: btn_Options_MyHorizon_Click | ok ui/options/stations.rs:819 |  |
| btn_MyCall_QRZ | Button | QRZ lookup | Click: btn_MyCall_QRZ_Click | ok ui/options/stations.rs:832 |  |
| tab_Options_Planes | TabPage | Planes | Enter: tab_Options_Planes_Enter, Validating: tab_Options_Planes_Validating | ok ui/options/planes.rs:30 |  |
| groupBox36 | GroupBox | Debug |  | ok ui/options/planes.rs:356 |  |
| groupBox48 | GroupBox | General Plane Feed Settings |  | ok ui/options/planes.rs:61 |  |
| label33 | Label | Max. allowed distance between  reported and estimated position [km]: |  | ok ui/options/planes.rs:88 |  |
| label22 | Label | Interval [sec]: |  | ok ui/options/planes.rs:67 |  |
| groupBox40 | GroupBox | Database Maintenance |  | ok ui/options/planes.rs:141 |  |
| label55 | Label | Aircraft positions older than above entered value will be deleted on next startup (0 = forever). |  | ok ui/options/planes.rs:164 |  |
| label53 | Label | days. |  | ok ui/options/planes.rs:158 |  |
| label32 | Label | Keep aircraft positions for: |  | ok ui/options/planes.rs:144 |  |
| groupBox38 | GroupBox | Plane Position Database Filters |  | ok ui/options/planes.rs:295 |  |
| label2 | Label | mins. |  | ok ui/options/planes.rs:345 |  |
| label1 | Label | Discard plane when last position report is older than: |  | ok ui/options/planes.rs:331 |  |
| label9 | Label | m |  | ok ui/options/planes.rs:313 |  |
| label8 | Label | m |  | ok ui/options/planes.rs:328 |  |
| label7 | Label | Maximal Altitude: |  | ok ui/options/planes.rs:316 |  |
| label5 | Label | Minimal Altitude: |  | ok ui/options/planes.rs:301 |  |
| groupBox26 | GroupBox | Plane Live Position Filters |  | ok ui/options/planes.rs:188 |  |
| label96 | Label | You can change the values here or in the Main Window. |  | ok ui/options/planes.rs:194 |  |
| label94 | Label | km |  | ok ui/options/planes.rs:214 |  |
| label95 | Label | Maximal Path Midpoint Circumcircle (Filter AUTO = 0) (Filter OFF = -1): |  | ok ui/options/planes.rs:200 |  |
| label92 | Label | m |  | ok ui/options/planes.rs:234 |  |
| label220 | Label | m |  | ok ui/options/planes.rs:280 |  |
| label93 | Label | Minimal Altitude  (Filter OFF = 0: |  | ok ui/options/planes.rs:220 |  |
| label91 | Label | Minimal Category: |  | ok ui/options/planes.rs:240 |  |
| cb_Options_Planes_Filter_Min_Cat | ComboBox |  | SelectedIndexChanged: cb_Options_Planes_Filter_Min_Cat_SelectedIndexChanged | ok ui/options/planes.rs:245 |  |
| groupBox6 | GroupBox | Plane Feeds |  | ok ui/options/planes.rs:45 |  |
| btn_Options_PlaneFeed3_Default | Button | Default | Click: btn_Options_PlaneFeed3_Default_Click | ok ui/options/planes.rs:392 |  |
| btn_Options_PlaneFeed2_Default | Button | Default | Click: btn_Options_PlaneFeed2_Default_Click | ok ui/options/planes.rs:392 |  |
| btn_Options_PlaneFeed1_Default | Button | Default | Click: btn_Options_PlaneFeed1_Default_Click | ok ui/options/planes.rs:392 |  |
| btn_Options_PlaneFeed3_Export | Button | Export | Click: btn_Options_PlaneFeed3_Export_Click | ok ui/options/planes.rs:392 |  |
| btn_Options_PlaneFeed2_Export | Button | Export | Click: btn_Options_PlaneFeed2_Export_Click | ok ui/options/planes.rs:392 |  |
| btn_Options_PlaneFeed1_Export | Button | Export | Click: btn_Options_PlaneFeed1_Export_Click | ok ui/options/planes.rs:392 |  |
| btn_Options_PlaneFeed3_Import | Button | Import | Click: btn_Options_PlaneFeed3_Import_Click | ok ui/options/planes.rs:392 |  |
| btn_Options_PlaneFeed2_Import | Button | Import | Click: btn_Options_PlaneFeed2_Import_Click | ok ui/options/planes.rs:392 |  |
| btn_Options_PlaneFeed1_Import | Button | Import | Click: btn_Options_PlaneFeed1_Import_Click | ok ui/options/planes.rs:392 |  |
| label79 | Label | Plane Feed 3: |  | ok ui/options/planes.rs:371 |  |
| btn_Options_PlaneFeed3_Settings | Button | Settings | Click: btn_Options_PlaneFeed3_Settings_Click | ok ui/options/planes.rs:392 |  |
| cb_Options_PlaneFeed3 | ComboBox |  | SelectedIndexChanged: cb_Options_PlaneFeed3_SelectedIndexChanged | ok ui/options/planes.rs:375 |  |
| label78 | Label | Plane Feed 2: |  | ok ui/options/planes.rs:371 |  |
| btn_Options_PlaneFeed2_Settings | Button | Settings | Click: btn_Options_PlaneFeed2_Settings_Click | ok ui/options/planes.rs:392 |  |
| cb_Options_PlaneFeed2 | ComboBox |  | SelectedIndexChanged: cb_Options_PlaneFeed2_SelectedIndexChanged | ok ui/options/planes.rs:375 |  |
| label77 | Label | Plane Feed 1: |  | ok ui/options/planes.rs:371 |  |
| btn_Options_PlaneFeed1_Settings | Button | Settings | Click: btn_Options_PlaneFeed1_Settings_Click | ok ui/options/planes.rs:392 |  |
| cb_Options_PlaneFeed1 | ComboBox |  | SelectedIndexChanged: cb_Options_PlaneFeed1_SelectedIndexChanged | ok ui/options/planes.rs:375 |  |
| tab_Options_Path | TabPage | Path | Enter: tab_Options_Path_Enter, Leave: tab_Options_Path_Leave, Validating: tab_Options_Path_Validating | ok ui/options/path.rs:173 |  |
| groupBox1 | GroupBox | Path Options |  | ok ui/options/path.rs:177 |  |
| btn_Options_Path_Export | Button | Export | Click: btn_Options_Path_Export_Click | ok ui/options/path.rs:239 |  |
| label147 | Label | Export elevation path to CSV (do not change settings before as they may not have  effect): |  | ok ui/options/path.rs:232 |  |
| label131 | Label | km |  | ok ui/options/path.rs:215 |  |
| label130 | Label | Do not calculate path automatically when length is more than: |  | ok ui/options/path.rs:199 |  |
| tb_Options_Path_StepWidth | TextBox |  |  | ok ui/options/path.rs:188 |  |
| label129 | Label | Path calculation stepwidth according to Elevation Model: |  | ok ui/options/path.rs:183 |  |
| label57 | Label | m |  | ok ui/options/path.rs:191 |  |
| tab_Options_SRTM1 | TabPage | SRTM1 | Enter: tab_Options_SRTM1_Enter, Leave: tab_Options_SRTM1_Leave | ok ui/options/elevation.rs:185 |  |
| groupBox43 | GroupBox | (S)huttle (R)adar (T)opography (M)ission 1 arscec |  | ok ui/options/elevation.rs:223 |  |
| label111 | Label | Best performanc. slow calculation, excellent precision |  | ok ui/options/elevation.rs:230 |  |
| label112 | Label | A 1 arcsec (30m) grided elevation model. Coverage: 58°S ... 60°N; 180°W ... 180°E |  | ok ui/options/elevation.rs:230 |  |
| btn_Options_SRTM1_Copyright | Button | Licence/Copyright  Information | Click: btn_Options_SRTM1_Copyright_Click | ok ui/options/elevation.rs:236 |  |
| groupBox13 | GroupBox | Info |  | ok ui/options/elevation.rs:249 |  |
| groupBox12 | GroupBox | Use Elevation Model |  | ok ui/options/elevation.rs:200 |  |
| tab_Options_SRTM3 | TabPage | SRTM3 | Enter: tab_Options_SRTM3_Enter, Leave: tab_Options_SRTM3_Leave | ok ui/options/elevation.rs:185 |  |
| groupBox42 | GroupBox | (S)huttle (R)adar (T)opography (M)ission 3 arscec |  | ok ui/options/elevation.rs:223 |  |
| label100 | Label | Needs more performanc. fast calculation, good precision |  | ok ui/options/elevation.rs:230 |  |
| label110 | Label | A 3 arcsec (90m) grided elevation model. Coverage: 58°S ... 60°N; 180°W ... 180°E |  | ok ui/options/elevation.rs:230 |  |
| btn_Options_SRTM3_Copyright | Button | Licence/Copyright  Information | Click: btn_Options_SRTM3_Copyright_Click | ok ui/options/elevation.rs:236 |  |
| groupBox9 | GroupBox | Info |  | ok ui/options/elevation.rs:249 |  |
| groupBox8 | GroupBox | Use Elevation Model |  | ok ui/options/elevation.rs:200 |  |
| tab_Options_GLOBE | TabPage | GLOBE | Enter: tab_Options_GLOBE_Enter, Leave: tab_Options_GLOBE_Leave | ok ui/options/elevation.rs:185 |  |
| groupBox41 | GroupBox | (G)lobal (L)and (O)ne-km (B)ase (E)levation Project |  | ok ui/options/elevation.rs:223 |  |
| label99 | Label | Recommed for basic usage: Fast calculation, low precision |  | ok ui/options/elevation.rs:230 |  |
| label98 | Label | A 30 arcsec (1km) grided elevation model. Coverage: 90°S ... 90°N; 180°W ... 180°E |  | ok ui/options/elevation.rs:230 |  |
| btn_Options_GLOBE_Copyright | Button | Licence/Copyright  Information | Click: btn_Options_GLOBE_Copyright_Click | ok ui/options/elevation.rs:236 |  |
| groupBox11 | GroupBox | Info |  | ok ui/options/elevation.rs:249 |  |
| groupBox10 | GroupBox | Use Elevation Model |  | ok ui/options/elevation.rs:200 |  |
| tab_Options_Map | TabPage | Map | Enter: tab_Options_Map_Enter, Validating: tab_Options_Map_Validating | ok ui/options/map.rs:88 |  |
| groupBox22 | GroupBox | Tracking Gauges |  | ok ui/options/map.rs:859 |  |
| cb_Options_Gauges_ForeColor | ComboBox |  | SelectedIndexChanged: cb_Options_Gauges_ForeColor_SelectedIndexChanged | ok ui/options/map.rs:954 |  |
| label198 | Label | Gauge ForeColor: |  | ok ui/options/map.rs:880 |  |
| label188 | Label | Azimuth/Elevation Gauge Width: |  | ok ui/options/map.rs:871 |  |
| groupBox49 | GroupBox | Multi-Path |  | ok ui/options/map.rs:893 |  |
| groupBox23 | GroupBox | General |  | ok ui/options/map.rs:650 |  |
| groupBox30 | GroupBox | Plane Icon Sizes per Category |  | ok ui/options/map.rs:293 |  |
| label84 | Label | Restart of AirScout required! |  | ok ui/options/map.rs:347 |  |
| label83 | Label | Medium: |  | ok ui/options/map.rs:309 |  |
| label82 | Label | Heavy: |  | ok ui/options/map.rs:318 |  |
| label81 | Label | Super: |  | ok ui/options/map.rs:327 |  |
| label80 | Label | Light: |  | ok ui/options/map.rs:300 |  |
| groupBox7 | GroupBox | Info Window Elements |  | ok ui/options/map.rs:362 |  |
| label76 | Label | Visible only in detailed window and when tracking |  | ok ui/options/map.rs:585 |  |
| label75 | Label | Visible only in detailed window when crossing |  | ok ui/options/map.rs:522 |  |
| label72 | Label | Units: |  | ok ui/options/map.rs:365 |  |
| btn_Options_SelectFont | Button | Select Font |  | missing | Omitted by Decision 9 (D-024, allowlisted): egui draws one font. |
| label62 | Label | Font: |  | ok ui/options/map.rs:398 |  |
| label74 | Label | Always visible |  | ok ui/options/map.rs:456 |  |
| groupBox2 | GroupBox | Map |  | ok ui/options/map.rs:130 |  |
| label97 | Label | second(s). |  | ok ui/options/map.rs:227 |  |
| label29 | Label | Update screen every |  | ok ui/options/map.rs:212 |  |
| label61 | Label | You can select different map provider from the list below. Please note that the selection of maps is taken from Great Maps regardless of their legal status. Some of them might be copyrighted or otherwise restricted in use.   You were asked to agree with the terms of use first. Open Street Map is recommended as a default. |  | ok ui/options/map.rs:134 |  |
| cb_Options_Map_Provider | ComboBox |  | DropDown: cb_Options_Map_Provider_DropDown | ok ui/options/map.rs:139 |  |
| label148 | Label | Map Opacity: |  | ok ui/options/map.rs:170 |  |
| label144 | Label | down to  Zoom Level: |  | ok ui/options/map.rs:190 |  |
| tab_Options_Stations | TabPage | Stations | Enter: tab_Options_Stations_Enter, Leave: tab_Options_Stations_Leave, Validating: tab_Options_Stations_Validating | ok ui/options/stations.rs:488 |  |
| groupBox18 | GroupBox | Local Obstructions for My Station |  | ok ui/options/stations.rs:541 |  |
| lbl_Options_LocalObstructions | Label | Status is unknown. |  | ok ui/options/stations.rs:554 |  |
| groupBox46 | GroupBox | DX QRV |  | ok ui/options/stations.rs:1024 |  |
| lbl_Options_DXLastUpdated | Label | LastUpdated |  | ok ui/options/stations.rs:1103 |  |
| label128 | Label | Last Updated: |  | ok ui/options/stations.rs:1092 |  |
| tb_Options_DXPower | DoubleTextBox |  |  | ok ui/options/stations.rs:1060 |  |
| tb_Options_DXAntennaGain | DoubleTextBox |  |  | ok ui/options/stations.rs:1059 |  |
| tb_Options_DXAntennaHeight | DoubleTextBox |  |  | ok ui/options/stations.rs:1058 |  |
| label13 | Label | W |  | ok ui/options/stations.rs:1060 |  |
| label58 | Label | Power: |  | ok ui/options/stations.rs:1060 |  |
| label107 | Label | dbD |  | ok ui/options/stations.rs:1059 |  |
| label124 | Label | Antenna Gain: |  | ok ui/options/stations.rs:1059 |  |
| label125 | Label | m |  | ok ui/options/stations.rs:1058 |  |
| label126 | Label | Antenna Height: |  | ok ui/options/stations.rs:1058 |  |
| groupBox45 | GroupBox | Band |  | ok ui/options/stations.rs:964 |  |
| btn_Options_BandDown | Button | ▼ | Click: btn_Options_BandDown_Click | ok ui/options/stations.rs:1000 |  |
| btn_Options_BandUp | Button | ▲ | Click: btn_Options_BandUp_Click | ok ui/options/stations.rs:998 |  |
| tb_Options_Band | TextBox |  |  | ok ui/options/stations.rs:971 |  |
| groupBox44 | GroupBox | My QRV |  | ok ui/options/stations.rs:1022 |  |
| lbl_Options_MyLastUpdated | Label | LastUpdated |  | ok ui/options/stations.rs:1103 |  |
| label127 | Label | Last Updated: |  | ok ui/options/stations.rs:1092 |  |
| tb_Options_MyPower | DoubleTextBox |  |  | ok ui/options/stations.rs:1060 |  |
| tb_Options_MyAntennaGain | DoubleTextBox |  |  | ok ui/options/stations.rs:1059 |  |
| tb_Options_MyAntennaHeight | DoubleTextBox |  |  | ok ui/options/stations.rs:1058 |  |
| label122 | Label | W |  | ok ui/options/stations.rs:1060 |  |
| label123 | Label | Power: |  | ok ui/options/stations.rs:1060 |  |
| label106 | Label | dbD |  | ok ui/options/stations.rs:1059 |  |
| label121 | Label | Antenna Gain: |  | ok ui/options/stations.rs:1059 |  |
| label28 | Label | m |  | ok ui/options/stations.rs:1058 |  |
| label41 | Label | Antenna Height: |  | ok ui/options/stations.rs:1058 |  |
| groupBox14 | GroupBox | Location Settings |  | ok ui/options/stations.rs:577 |  |
| label48 | Label | Number of Locator digits (6 ..14): |  | ok ui/options/stations.rs:589 |  |
| groupBox16 | GroupBox | Stations Information |  | ok ui/options/stations.rs:494 |  |
| label52 | Label | Information from callsign database and other sources are used to prefill fields. You can overwrite and complete entries here. Your local database is updated. If you want to share the information with the AirScout community please use the "Send Update!" buttons. |  | ok ui/options/stations.rs:500 |  |
| groupBox5 | GroupBox | DX Station |  | ok ui/options/stations.rs:659 |  |
| btn_Options_DXMap | Button | Map | Click: btn_Options_DXMap_Click | ok ui/options/stations.rs:811 |  |
| tb_Options_DXLon | DoubleTextBox |  | TextChanged: tb_Options_DXLon_TextChanged | ok ui/options/stations.rs:752 |  |
| tb_Options_DXLat | DoubleTextBox |  | TextChanged: tb_Options_DXLat_TextChanged | ok ui/options/stations.rs:744 |  |
| tb_Options_DXCall | CallsignTextBox |  | TextChanged: tb_Options_DXCall_TextChanged | ok ui/options/stations.rs:698 |  |
| label21 | Label | m asl |  | ok ui/options/stations.rs:667 |  |
| label14 | Label | Lon: |  | ok ui/options/stations.rs:667 |  |
| label15 | Label | Lat: |  | ok ui/options/stations.rs:667 |  |
| label42 | Label | Call: |  | ok ui/options/stations.rs:667 |  |
| tb_Options_DXElevation | TextBox |  |  | ok ui/options/stations.rs:794 |  |
| label43 | Label | Elevation: |  | ok ui/options/stations.rs:667 |  |
| label44 | Label | Loc: |  | ok ui/options/stations.rs:667 |  |
| groupBox4 | GroupBox | My Station |  | ok ui/options/stations.rs:657 |  |
| btn_Options_MyMap | Button | Map | Click: btn_Options_MyMap_Click | ok ui/options/stations.rs:811 |  |
| tb_Options_MyLon | DoubleTextBox |  | TextChanged: tb_Options_MyLon_TextChanged | ok ui/options/stations.rs:752 |  |
| tb_Options_MyLat | DoubleTextBox |  | TextChanged: tb_Options_MyLat_TextChanged | ok ui/options/stations.rs:744 |  |
| tb_Options_MyCall | CallsignTextBox |  | TextChanged: tb_Options_MyCall_TextChanged | ok ui/options/stations.rs:698 |  |
| label18 | Label | m asl |  | ok ui/options/stations.rs:663 |  |
| label40 | Label | Lon: |  | ok ui/options/stations.rs:663 |  |
| label39 | Label | Lat: |  | ok ui/options/stations.rs:663 |  |
| label10 | Label | Call: |  | ok ui/options/stations.rs:663 |  |
| tb_Options_MyElevation | TextBox |  |  | ok ui/options/stations.rs:794 |  |
| label12 | Label | Elevation: |  | ok ui/options/stations.rs:663 |  |
| label11 | Label | Loc: |  | ok ui/options/stations.rs:663 |  |
| tab_Options_General | TabPage | General | Enter: tab_Options_General_Enter, Validating: tab_Options_General_Validating | ok ui/options/general.rs:193 |  |
| groupBox25 | GroupBox | Covered Area |  | ok ui/options/general.rs:201 |  |
| label35 | Label | Max. Latitude: |  | ok ui/options/general.rs:208 |  |
| label54 | Label | Min. Latitude: |  | ok ui/options/general.rs:214 |  |
| label59 | Label | Max. Longitude: |  | ok ui/options/general.rs:220 |  |
| label60 | Label | Min. Longitude: |  | ok ui/options/general.rs:226 |  |
| tab_Options_Database | TabPage | Database | Enter: tab_Options_Database_Enter, Validating: tab_Options_Database_Validating | ok ui/options/database.rs:317 |  |
| groupBox47 | GroupBox | Quick Maintenance Commands |  | ok ui/options/database.rs:395 |  |
| groupBox27 | GroupBox | Import |  | ok ui/options/database.rs:373 |  |
| label108 | Label | Import Callsign Database from previous versions: |  | ok ui/options/database.rs:376 |  |
| gb_Options_Database_Settings | GroupBox | Background Update and Pre-Calculation Settings |  | ok ui/options/database.rs:365 |  |
| label47 | Label | Update interval [min]: |  | ok ui/options/database.rs:537 |  |
| rb_Options_Database_Update_Periodically | RadioButton | Periodically | CheckedChanged: rb_Options_Database_Update_Periodically_CheckedChanged | ok ui/options/database.rs:511 |  |
| rb_Options_Database_Update_OnStartup | RadioButton | On Program Startup | CheckedChanged: rb_Options_Database_Update_OnStartup_CheckedChanged | ok ui/options/database.rs:504 |  |
| rb_Options_Database_Update_Never | RadioButton | Never | CheckedChanged: rb_Options_Database_Update_Never_CheckedChanged | ok ui/options/database.rs:497 |  |
| gb_Options_Database_Info | GroupBox | Info |  | ok ui/options/database.rs:328 |  |
| btn_Options_Elevation_ASTER1_Database_Maintenance | Button | Database Maintenance | Click: btn_Options_Elevation_ASTER1_Database_Maintenance_Click | ok ui/options/database.rs:203 |  |
| label205 | Label | MB |  | ok ui/options/database.rs:201 |  |
| tb_Options_Elevation_ASTER1_Database_FileSize | TextBox |  |  | ok ui/options/database.rs:200 |  |
| label206 | Label | Size: |  | ok ui/options/database.rs:199 |  |
| label207 | Label | ASTER1 Elevation Data: |  | ok ui/options/database.rs:196 |  |
| btn_Options_Elevation_ASTER3_Database_Maintenance | Button | Database Maintenance | Click: btn_Options_Elevation_ASTER3_Database_Maintenance_Click | ok ui/options/database.rs:189 |  |
| label201 | Label | MB |  | ok ui/options/database.rs:187 |  |
| tb_Options_Elevation_ASTER3_Database_FileSize | TextBox |  |  | ok ui/options/database.rs:186 |  |
| label202 | Label | Size: |  | ok ui/options/database.rs:185 |  |
| label203 | Label | ASTER3 Elevation Data: |  | ok ui/options/database.rs:182 |  |
| lbl_Options_ScoutBase_Database_FileName | Label |  | Click: lbl_Options_ScoutBase_Database_FileName_Click | ok ui/options/database.rs:72 |  |
| lbl_Options_AirScout_Database_FileName | Label |  | Click: lbl_Options_AirScout_Database_FileName_Click | ok ui/options/database.rs:83 |  |
| lbl_Options_Propagation_GLOBE_Database_FileName | Label |  | Click: lbl_Options_Propagation_GLOBE_Database_FileName_Click | ok ui/options/database.rs:94 |  |
| lbl_Options_Propagation_SRTM3_Database_FileName | Label |  | Click: lbl_Options_Propagation_SRTM3_Database_FileName_Click | ok ui/options/database.rs:109 |  |
| lbl_Options_Propagation_SRTM1_Database_FileName | Label |  | Click: lbl_Options_Propagation_SRTM1_Database_FileName_Click | ok ui/options/database.rs:126 |  |
| lbl_Options_Elevation_GLOBE_Database_FileName | Label |  | Click: lbl_Options_Elevation_GLOBE_Database_FileName_Click | ok ui/options/database.rs:142 |  |
| lbl_Options_Elevation_SRTM3_Database_FileName | Label |  | Click: lbl_Options_Elevation_SRTM3_Database_FileName_Click | ok ui/options/database.rs:156 |  |
| lbl_Options_Elevation_SRTM1_Database_FileName | Label |  | Click: lbl_Options_Elevation_SRTM1_Database_FileName_Click | ok ui/options/database.rs:170 |  |
| lbl_Options_Map_Database_FileName | Label |  | Click: lbl_Options_Map_Database_FileName_Click | ok ui/options/database.rs:214 |  |
| btn_Options_Map_Database_Maintenance | Button | Database Maintenance |  | ok ui/options/database.rs:218 | Wired to the map tile store maintenance (D-029). |
| label38 | Label | MB |  | ok ui/options/database.rs:217 |  |
| tb_Options_Map_Database_FileSize | TextBox |  |  | ok ui/options/database.rs:216 |  |
| label140 | Label | Size: |  | ok ui/options/database.rs:215 |  |
| label142 | Label | Map Data: |  | ok ui/options/database.rs:212 |  |
| btn_Options_Elevation_SRTM1_Database_Maintenance | Button | Database Maintenance | Click: btn_Options_Elevation_SRTM1_Database_Maintenance_Click | ok ui/options/database.rs:175 |  |
| btn_Options_Elevation_SRTM3_Database_Maintenance | Button | Database Maintenance | Click: btn_Options_Elevation_SRTM3_Database_Maintenance_Click | ok ui/options/database.rs:161 |  |
| btn_Options_Elevation_GLOBE_Database_Maintenance | Button | Database Maintenance | Click: btn_Options_Elevation_GLOBE_Database_Maintenance_Click | ok ui/options/database.rs:147 |  |
| btn_Options_Propagation_SRTM1_Database_Maintenance | Button | Database Maintenance | Click: btn_Options_Propagation_SRTM1_Database_Maintenance_Click | ok ui/options/database.rs:133 |  |
| btn_Options_Propagation_SRTM3_Database_Maintenance | Button | Database Maintenance | Click: btn_Options_Propagation_SRTM3_Database_Maintenance_Click | ok ui/options/database.rs:116 |  |
| btn_Options_Propagation_GLOBE_Database_Maintenance | Button | Database Maintenance | Click: btn_Options_Propagation_GLOBE_Database_Maintenance_Click | ok ui/options/database.rs:99 |  |
| btn_Options_AirScout_Database_Maintenance | Button | Database Maintenance | Click: btn_Options_AirScout_Database_Maintenance_Click | ok ui/options/database.rs:87 |  |
| btn_Options_ScoutBase_Database_Maintenance | Button | Database Maintenance | Click: btn_Options_ScoutBase_Database_Maintenance_Click | ok ui/options/database.rs:76 |  |
| label141 | Label | MB |  | ok ui/options/database.rs:356 |  |
| lbl_Options_Database_TotalSize | Label | xxx |  | ok ui/options/database.rs:350 |  |
| label139 | Label | total: |  | ok ui/options/database.rs:344 |  |
| label136 | Label | MB |  | ok ui/options/database.rs:131 |  |
| tb_Options_Propagation_SRTM1_Database_FileSize | TextBox |  |  | ok ui/options/database.rs:130 |  |
| label137 | Label | Size: |  | ok ui/options/database.rs:129 |  |
| label138 | Label | SRTM1 Propagation Data: |  | ok ui/options/database.rs:123 |  |
| label46 | Label | MB |  | ok ui/options/database.rs:114 |  |
| tb_Options_Propagation_SRTM3_Database_FileSize | TextBox |  |  | ok ui/options/database.rs:113 |  |
| label134 | Label | Size: |  | ok ui/options/database.rs:112 |  |
| label135 | Label | SRTM3 Propagation Data: |  | ok ui/options/database.rs:106 |  |
| label132 | Label | MB |  | ok ui/options/database.rs:97 |  |
| tb_Options_Propagation_GLOBE_Database_FileSize | TextBox |  |  | ok ui/options/database.rs:96 |  |
| label133 | Label | Size: |  | ok ui/options/database.rs:95 |  |
| label109 | Label | GLOBE Propagation Data: |  | ok ui/options/database.rs:92 |  |
| label118 | Label | MB |  | ok ui/options/database.rs:173 |  |
| tb_Options_Elevation_SRTM1_Database_FileSize | TextBox |  |  | ok ui/options/database.rs:172 |  |
| label119 | Label | Size: |  | ok ui/options/database.rs:171 |  |
| label120 | Label | SRTM1 Elevation Data: |  | ok ui/options/database.rs:168 |  |
| label115 | Label | MB |  | ok ui/options/database.rs:159 |  |
| tb_Options_Elevation_SRTM3_Database_FileSize | TextBox |  |  | ok ui/options/database.rs:158 |  |
| label116 | Label | Size: |  | ok ui/options/database.rs:157 |  |
| label117 | Label | SRTM3 Elevation Data: |  | ok ui/options/database.rs:154 |  |
| label16 | Label | MB |  | ok ui/options/database.rs:145 |  |
| tb_Options_Elevation_GLOBE_Database_FileSize | TextBox |  |  | ok ui/options/database.rs:144 |  |
| label113 | Label | Size: |  | ok ui/options/database.rs:143 |  |
| label114 | Label | GLOBE Elevation Data; |  | ok ui/options/database.rs:140 |  |
| label104 | Label | This box is showing general info about the SQLite databases used by AirScout. |  | ok ui/options/database.rs:331 |  |
| label101 | Label | MB |  | ok ui/options/database.rs:86 |  |
| tb_Options_AirScout_Database_FileSize | TextBox |  |  | ok ui/options/database.rs:85 |  |
| label102 | Label | Size: |  | ok ui/options/database.rs:84 |  |
| label103 | Label | Aircraft Data: |  | ok ui/options/database.rs:81 |  |
| label73 | Label | MB |  | ok ui/options/database.rs:75 |  |
| tb_Options_ScoutBase_Database_FileSize | TextBox |  |  | ok ui/options/database.rs:74 |  |
| label50 | Label | Size: |  | ok ui/options/database.rs:73 |  |
| label49 | Label | Station Data: |  | ok ui/options/database.rs:70 |  |
| tab_Options_ASTER3 | TabPage | ASTER3 | Enter: tab_Options_ASTER3_Enter, Leave: tab_Options_ASTER3_Leave | ok ui/options/elevation.rs:185 |  |
| groupBox51 | GroupBox | (A)dvanced (S)paceborn (Thermal (E)mission and (R)eflection Radiometer 3 arscec |  | ok ui/options/elevation.rs:223 |  |
| label146 | Label | A 3 arcsec (90m) grided elevation model. Coverage: 83°S ... 83°N; 180°W ... 180°E |  | ok ui/options/elevation.rs:230 |  |
| btn_Options_ASTER3_Copyright | Button | Licence/Copyright  Information | Click: btn_Options_ASTER3_Copyright_Click | ok ui/options/elevation.rs:236 |  |
| groupBox52 | GroupBox | Info |  | ok ui/options/elevation.rs:249 |  |
| groupBox53 | GroupBox | Use Elevation Model |  | ok ui/options/elevation.rs:200 |  |
| tba_Option_ASTER1 | TabPage | ASTER1 | Enter: tba_Option_ASTER1_Enter, Leave: tba_Option_ASTER1_Leave | ok ui/options/elevation.rs:185 |  |
| groupBox54 | GroupBox | (A)dvanced (S)paceborn (Thermal (E)mission and (R)eflection Radiometer 1 arscec |  | ok ui/options/elevation.rs:223 |  |
| label145 | Label | A 1 arcsec (30m) grided elevation model. Coverage: 83°S ... 83°N; 180°W ... 180°E |  | ok ui/options/elevation.rs:230 |  |
| btn_Options_ASTER1_Copyright | Button | Licence/Copyright  Information | Click: btn_Options_ASTER1_Copyright_Click | ok ui/options/elevation.rs:236 |  |
| groupBox55 | GroupBox | Info |  | ok ui/options/elevation.rs:249 |  |
| groupBox56 | GroupBox | Use Elevation Model |  | ok ui/options/elevation.rs:200 |  |
| tab_Options_Alarm | TabPage | Alarm | Enter: tab_Options_Alarm_Enter | ok ui/options/alarm.rs:10 |  |
| groupBox21 | GroupBox | Activate Alarm |  | ok ui/options/alarm.rs:15 |  |
| groupBox19 | GroupBox | Alarm Settings |  | ok ui/options/alarm.rs:54 |  |
| cb_Options_Alarm_BringWindowToFront | CheckBox | Bring window to front |  | ok ui/options/alarm.rs:57 |  |
| groupBox20 | GroupBox | Generate Alarm |  | ok ui/options/alarm.rs:27 |  |
| label36 | Label | km |  | ok ui/options/alarm.rs:47 |  |
| label56 | Label | If a plane is heading towards the path with suitable altitude, generate an alarm at distance of: |  | ok ui/options/alarm.rs:30 |  |
| tab_Options_Network | TabPage | Network | Enter: tab_Options_Network_Enter, Validating: tab_Options_Network_Validating | ok ui/options/network.rs:35 |  |
| label86 | Label | CAUTION: Running a web service is a potential security hole! You should activate this function only inside a private network.  Depending on your user profile you will prompted several times by the Operating System on first run. Please accept all security queries with "Yes" or "Accept".  Otherwise the web service will not run properly. |  | ok ui/options/network.rs:107 |  |
| groupBox32 | GroupBox | HTTP Server Settings |  | ok ui/options/network.rs:87 |  |
| label85 | Label | AirScout HTTP Server Port: |  | ok ui/options/network.rs:91 |  |
| groupBox31 | GroupBox | Activate Server |  | ok ui/options/network.rs:39 |  |
| label3 | Label | AirScout can work as a server in a network.   UDP Server:  You can ask for a path calculation between two stations and AirScout will return the planes near path and their portential for a reflection.   HTTP Server:  You can ask for latest plane positions via simple http-request (e.g. from a web browser. The result is delivered as a JSON file which can used to run own services and calculations.  See documentation for further details. |  | ok ui/options/network.rs:51 |  |
| groupBox24 | GroupBox | UDP Server Settings |  | ok ui/options/network.rs:58 |  |
| label6 | Label | AirScout UDP Server Port: |  | ok ui/options/network.rs:71 |  |
| label4 | Label | AirScout UDP Server Name: |  | ok ui/options/network.rs:62 |  |
| tab_Options_SpecLab | TabPage | Spectrum | Enter: tab_Options_SpecLab_Enter, Validating: tab_Options_SpecLab_Validating | ok ui/options/speclab.rs:17 |  |
| groupBox3 | GroupBox | Spectrum Lab Settings |  | ok ui/options/speclab.rs:21 |  |
| label70 | Label | sec |  | ok ui/options/speclab.rs:84 |  |
| label71 | Label | Update Interval: |  | ok ui/options/speclab.rs:71 |  |
| label68 | Label | Hz |  | ok ui/options/speclab.rs:64 |  |
| label69 | Label | F2: |  | ok ui/options/speclab.rs:61 |  |
| label67 | Label | Hz |  | ok ui/options/speclab.rs:58 |  |
| label66 | Label | F1: |  | ok ui/options/speclab.rs:55 |  |
| label63 | Label | Server Filename: |  | ok ui/options/speclab.rs:46 |  |
| label64 | Label | Server URL |  | ok ui/options/speclab.rs:36 |  |
| label65 | Label | AirScout can get FFT data from Spectrum Lab software via Network. You must have Spectrum Lab software installed with default settings. Do not forget to activate http - server functionaltiy in Spectrum Lab. |  | ok ui/options/speclab.rs:23 |  |
| tab_Options_Track | TabPage | Track | Enter: tab_Options_Track_Enter, Validating: tc_Track_Validating | ok ui/options/track.rs:55 |  |
| gb_Options_Doppler | GroupBox | Doppler Compensation (requires activated CAT and Rig connected) |  | ok ui/options/track.rs:496 |  |
| label150 | Label | Hz |  | ok ui/options/track.rs:517 |  |
| label180 | Label | no |  | ok ui/options/track.rs:400 |  |
| label181 | Label | no |  | ok ui/options/track.rs:401 |  |
| label182 | Label | no |  | ok ui/options/track.rs:395 |  |
| label183 | Label | no |  | ok ui/options/track.rs:396 |  |
| label184 | Label | None |  | ok ui/options/track.rs:398 |  |
| rb_Options_Doppler_Strategy_None | RadioButton |  | CheckedChanged: gb_Options_Doppler_CheckedChanged | ok ui/options/track.rs:391 |  |
| label178 | Label | yes |  | ok ui/options/track.rs:476 |  |
| label179 | Label | yes |  | ok ui/options/track.rs:477 |  |
| label176 | Label | no |  | ok ui/options/track.rs:457 |  |
| label177 | Label | no |  | ok ui/options/track.rs:458 |  |
| label174 | Label | yes |  | ok ui/options/track.rs:438 |  |
| label175 | Label | no |  | ok ui/options/track.rs:439 |  |
| label172 | Label | no |  | ok ui/options/track.rs:419 |  |
| label173 | Label | yes |  | ok ui/options/track.rs:420 |  |
| label170 | Label | yes |  | ok ui/options/track.rs:466 |  |
| label171 | Label | yes |  | ok ui/options/track.rs:467 |  |
| label168 | Label | yes |  | ok ui/options/track.rs:447 |  |
| label169 | Label | yes |  | ok ui/options/track.rs:448 |  |
| label166 | Label | yes |  | ok ui/options/track.rs:428 |  |
| label167 | Label | no |  | ok ui/options/track.rs:429 |  |
| label165 | Label | no |  | ok ui/options/track.rs:409 |  |
| label163 | Label | RX |  | ok ui/options/track.rs:529 |  |
| label164 | Label | TX |  | ok ui/options/track.rs:528 |  |
| label162 | Label | RX |  | ok ui/options/track.rs:527 |  |
| label161 | Label | TX |  | ok ui/options/track.rs:526 |  |
| label160 | Label | yes |  | ok ui/options/track.rs:410 |  |
| label159 | Label | Constant frequency at aircraft: Both stations have to compensate RX + TX . |  | ok ui/options/track.rs:470 |  |
| label158 | Label | Compensate both RX + TX at my station: DX station does nothing at all. |  | ok ui/options/track.rs:451 |  |
| label157 | Label | Constant RX: Both stations compensate their own TX frequency only. |  | ok ui/options/track.rs:432 |  |
| label156 | Label | Constant TX: Both stations compensate their own RX frequency only. |  | ok ui/options/track.rs:413 |  |
| label155 | Label | You can see the dial frequency from rig here and choose how to compensate Doppler shift on your site and on DX site. |  | ok ui/options/track.rs:502 |  |
| rb_Options_Doppler_Strategy_D | RadioButton |  | CheckedChanged: gb_Options_Doppler_CheckedChanged | ok ui/options/track.rs:462 |  |
| rb_Options_Doppler_Strategy_C | RadioButton |  | CheckedChanged: gb_Options_Doppler_CheckedChanged | ok ui/options/track.rs:443 |  |
| rb_Options_Doppler_Strategy_B | RadioButton |  | CheckedChanged: gb_Options_Doppler_CheckedChanged | ok ui/options/track.rs:424 |  |
| rb_Options_Doppler_Strategy_A | RadioButton |  | CheckedChanged: gb_Options_Doppler_CheckedChanged | ok ui/options/track.rs:405 |  |
| label154 | Label | Doppler Compensation |  | ok ui/options/track.rs:524 |  |
| label153 | Label | DX Station |  | ok ui/options/track.rs:525 |  |
| label152 | Label | My Station |  | ok ui/options/track.rs:523 |  |
| gb_Options_Track_File | GroupBox | Rotator Control File Output |  | ok ui/options/track.rs:335 |  |
| rb_Options_Track_File_None | RadioButton | None | CheckedChanged: gb_Options_Track_File_CheckedChanged | ok ui/options/track.rs:342 |  |
| rb_Options_Track_File_WSJT | RadioButton | WSJT Az/El | CheckedChanged: gb_Options_Track_File_CheckedChanged | ok ui/options/track.rs:356 |  |
| rb_Options_Track_File_Native | RadioButton | Native Az/El | CheckedChanged: gb_Options_Track_File_CheckedChanged | ok ui/options/track.rs:349 |  |
| gb_Options_Track_DDE | GroupBox | Rotator Control DDE Output |  | ok ui/options/track.rs:296 | disabled off Windows |
| rb_Options_Track_DDE_None | RadioButton | None | CheckedChanged: gb_Options_Track_DDE_CheckedChanged | ok ui/options/track.rs:303 | disabled off Windows |
| rb_Options_Track_DDE_HRD | RadioButton | Ham Radio Deluxe (HRDRotator.exe) | CheckedChanged: gb_Options_Track_DDE_CheckedChanged | ok ui/options/track.rs:310 | disabled off Windows |
| gb_Options_Track_UDP | GroupBox | Rotator Control Network Output |  | ok ui/options/track.rs:217 |  |
| label90 | Label | Port: |  | ok ui/options/track.rs:261 |  |
| label89 | Label | Port: |  | ok ui/options/track.rs:255 |  |
| rb_Options_Track_UDP_None | RadioButton | None | CheckedChanged: gb_Options_Track_UDP_CheckedChanged | ok ui/options/track.rs:224 |  |
| rb_Options_Track_UDP_WinTest | RadioButton | UDP Broadcast (Win-Test) Az only | CheckedChanged: gb_Options_Track_UDP_CheckedChanged | ok ui/options/track.rs:231 |  |
| gb_Options_Track_Serial | GroupBox | Rotator Control Serial Output |  | ok ui/options/track.rs:148 |  |
| rb_Options_Track_Serial_None | RadioButton | None | CheckedChanged: gb_Options_Track_Serial_CheckedChanged | ok ui/options/track.rs:155 |  |
| label88 | Label | Baudrate: |  | ok ui/options/track.rs:196 |  |
| label87 | Label | Port: |  | ok ui/options/track.rs:185 |  |
| rb_Options_Track_Serial_GS232_AZEL | RadioButton | GS-232A Az/El | CheckedChanged: gb_Options_Track_Serial_CheckedChanged | ok ui/options/track.rs:169 |  |
| rb_Options_Track_Serial_GS232_AZ | RadioButton | GS-232A Az only | CheckedChanged: gb_Options_Track_Serial_CheckedChanged | ok ui/options/track.rs:162 |  |
| groupBox28 | GroupBox | Activate Tracking | Enter: tab_Options_Track_Enter | ok ui/options/track.rs:91 |  |
| label186 | Label | s |  | ok ui/options/track.rs:137 |  |
| label187 | Label | Tracking Time Offset: |  | ok ui/options/track.rs:122 |  |
| label185 | Label | ms |  | ok ui/options/track.rs:114 |  |
| label151 | Label | Track Refresh Rate: |  | ok ui/options/track.rs:105 |  |
| tab_Options_CAT | TabPage | CAT | Enter: tab_Options_CAT_Enter | ok ui/options/cat.rs:145 |  |
| gb_Options_CAT_PortSettings | GroupBox | Serial Port Settings |  | ok ui/options/cat.rs:363 | Drawn in every build; disabled for OmniRig (D-037). |
| ud_Options_CAT_Timeout | NumericUpDown |  | ValueChanged: ud_Options_CAT_Timeout_ValueChanged | ok ui/options/cat.rs:484 |  |
| label149 | Label | Timeout [ms]: |  | ok ui/options/cat.rs:477 |  |
| ud_Options_CAT_Poll | NumericUpDown |  | ValueChanged: ud_Options_CAT_Poll_ValueChanged | ok ui/options/cat.rs:465 | Throttles the native Hamlib status reads (D-037). |
| label190 | Label | Poll Int [ms]: |  | ok ui/options/cat.rs:458 |  |
| label191 | Label | DTR: |  | ok ui/options/cat.rs:444 |  |
| cb_Options_CAT_DTR | ComboBox |  | SelectedIndexChanged: cb_Options_CAT_DTR_SelectedIndexChanged | ok ui/options/cat.rs:448 |  |
| label192 | Label | RTS: |  | ok ui/options/cat.rs:433 |  |
| cb_Options_CAT_RTS | ComboBox |  | SelectedIndexChanged: cb_Options_CAT_RTS_SelectedIndexChanged | ok ui/options/cat.rs:437 |  |
| label193 | Label | Stopbits: |  | ok ui/options/cat.rs:422 |  |
| cb_Options_CAT_StopBits | ComboBox |  | SelectedIndexChanged: cb_Options_CAT_Stopbits_SelectedIndexChanged | ok ui/options/cat.rs:426 |  |
| label194 | Label | Parity: |  | ok ui/options/cat.rs:411 |  |
| cb_Options_CAT_Parity | ComboBox |  | SelectedIndexChanged: cb_Parity_SelectedIndexChanged | ok ui/options/cat.rs:415 |  |
| label195 | Label | Databits: |  | ok ui/options/cat.rs:399 |  |
| cb_Options_CAT_DataBits | ComboBox |  | SelectedIndexChanged: cb_Options_CAT_DataBits_SelectedIndexChanged | ok ui/options/cat.rs:404 |  |
| label196 | Label | Baudrate: |  | ok ui/options/cat.rs:387 |  |
| cb_Options_CAT_Baudrate | ComboBox |  | SelectedIndexChanged: cb_Options_CAT_Baudrate_SelectedIndexChanged | ok ui/options/cat.rs:392 |  |
| label197 | Label | PortName: |  | ok ui/options/cat.rs:379 | Enabled for the native Hamlib engine only (D-037). |
| cb_Options_CAT_PortName | ComboBox |  | SelectedIndexChanged: cb_Options_CAT_PortName_SelectedIndexChanged | ok ui/options/cat.rs:328 | Editable, lists the ports read on page entry and the stored name (D-037). |
| gb_Options_CAT_RigType | GroupBox | Rig Type |  | ok ui/options/cat.rs:222 |  |
| label199 | Label | Select CAT-Engine  Rig-Type: |  | ok ui/options/cat.rs:227 |  |
| cb_Options_CAT_Rig | ComboBox |  | SelectedIndexChanged: cb_Options_CAT_Rig_SelectedIndexChanged | ok ui/options/cat.rs:232 |  |
| gb_Options_CAT_OperatingInstructions | GroupBox | Operating Instructions |  | ok ui/options/cat.rs:511 |  |
| groupBox57 | GroupBox | Activate CAT Interface |  | ok ui/options/cat.rs:186 |  |
| ud_Options_CAT_Update | NumericUpDown |  |  | ok ui/options/cat.rs:209 |  |
| label189 | Label | CAT Refresh [ms]: |  | ok ui/options/cat.rs:199 |  |
| cb_Options_CAT_Activate | CheckBox | Activate CAT Interface | CheckedChanged: cb_Options_CAT_Activate_CheckedChanged | ok ui/options/cat.rs:189 |  |
| tab_Options_Watchlist | TabPage | Watchlist | Enter: tab_Options_Watchlist_Enter | ok ui/options/watchlist.rs:26 |  |
| groupBox50 | GroupBox | Info |  | ok ui/options/watchlist.rs:30 |  |
| label37 | Label | Watchlist allows you to pick a number of stations out of your database.  This is very helpful especially when working in Multi-Path Mode.   All stations on watchlist can be shown on map with small markers and callsign labels for quick showing/hiding path to them.  If a station is selected from watchlist by checking the assigned checkbox, path is shown on map and entry is coloured according to aircraft scatter potential.  Watchlist can be synchronized with ON4KST chat user list instead of a local managed list to show all stations currently logged in in chat (Needs wtKST software and network functions enabbled). |  | ok ui/options/watchlist.rs:31 |  |
| btn_Options_Watchlist_Clear | Button | Clear Watchlist | Click: btn_Options_Watchlist_Clear_Click | ok ui/options/watchlist.rs:84 | Clears the draft; written on outer OK (D-040). |
| groupBox17 | GroupBox | General |  | ok ui/options/watchlist.rs:40 |  |
| label31 | Label | Number of entrys to keep in list: |  | ok ui/options/watchlist.rs:43 |  |
| btn_Options_Watchlist_Manage | Button | Manage Watchlist | Click: btn_Options_Watchlist_Manage_Click | ok ui/options/watchlist.rs:76 | Opens WatchlistDlg on the draft; written on outer OK (D-040). |
| tab_Options_Misc | TabPage | Misc. |  | ok ui/options/misc.rs:25 |  |
| groupBox35 | GroupBox | News Feed |  | ok ui/options/misc.rs:77 |  |
| label143 | Label | You can change various settings here or do miscellaneous actions here. Most of them were not directly related to one of the Options categories. |  | ok ui/options/misc.rs:28 |  |
| groupBox15 | GroupBox | Open Directories |  | ok ui/options/misc.rs:37 |  |
| tab_Options_Info | TabPage | Info | Enter: tab_Options_Info_Enter | ok ui/options/info.rs:214 |  |
| label105 | Label | ASTER GDEM is a product of METI and NASA |  | ok ui/options/info.rs:158 |  |
| label30 | Label | ASTER GDEM is a product of METI and NASA |  | ok ui/options/info.rs:188 |  |
| label45 | Label | USGS-authored or produced data and information are in the public domain |  | ok ui/options/info.rs:179 |  |
| lbl_Options_Elevation_SRTM1 | LinkLabel | 1arsec (30m x 30m) Elevation Data from  SRTM - Project and ASTER |  | ok ui/options/info.rs:167 | Links open on click (D-041). |
| label17 | Label | USGS-authored or produced data and information are in the public domain |  | ok ui/options/info.rs:149 |  |
| lbl_Options_Elevation_SRTM3 | LinkLabel | 3arsec (90m x 90m) Elevation Data from  SRTM - Project and ASTER |  | ok ui/options/info.rs:140 | Runtime text of tab_Options_Info_Enter; link opens on click (D-041). |
| lbl_Options_Elevation_GLOBE | LinkLabel | 1km based Elevation Data from GLOBE - Project |  | ok ui/options/info.rs:131 | Link opens on click (D-041). |
| lbl_Options_Spherical | LinkLabel | http://www.movable-type.co.uk/scripts/latlong.html |  | ok ui/options/info.rs:103 | Link opens on click (D-041). |
| label51 | Label | Spherical: |  | ok ui/options/info.rs:101 |  |
| label25 | Label | special tnx to DF9IC and DL8AAU for extensive discussions and testing |  | ok ui/options/info.rs:197 |  |
| lbl_Options_Map | LinkLabel | GMap.NET Copyright (c) 2008 - 2011 Universe |  | ok ui/options/info.rs:122 | Credits walkers instead of GMap.NET; link opens on click (Decision 13, D-041). |
| label27 | Label | Maps library: |  | ok ui/options/info.rs:113 |  |
| label26 | Label | Idea: |  | ok ui/options/info.rs:91 |  |
| label24 | Label | DL2ALF |  | ok ui/options/info.rs:93 |  |
| label23 | Label | Free for personal ham radio related use. |  | ok ui/options/info.rs:83 |  |
| lbl_Options_Version | Label | Version: x.x.x.x |  | ok ui/options/info.rs:74 | Shows the AirScout-RS version (D-041). |
| label20 | Label | Aircraft scatter prediction (c) 2014 - 2020 DL2ALF |  | ok ui/options/info.rs:65 |  |
| label19 | Label | AirScout |  | ok ui/options/info.rs:56 |  |
| btn_Options_License | Button | Click here to see the complete license information. | Click: btn_Options_License_Click | ok ui/options/info.rs:222 | Opens `LicenseDlg`; the port block follows (D-042). |
| tsl_Options_Status | ToolStripStatusLabel | Status |  | ok ui/options/mod.rs:1046 | Validation errors and port warnings are shown in the status strip, the full text on hover. |
| groupBox39 | GroupBox | groupBox39 |  | missing | Empty placeholder group under General; omitted by Decision 10 (D-021, allowlisted). |
| groupBox58 | GroupBox | User supplied Overlay |  | ok ui/options/map.rs:706 |  |
| label34 | Label | Max. Lat: |  | ok ui/options/map.rs:765 |  |
| label200 | Label | Min. Lat: |  | ok ui/options/map.rs:745 |  |
| label204 | Label | Max. Lon: |  | ok ui/options/map.rs:775 |  |
| label208 | Label | Min. Lon: |  | ok ui/options/map.rs:755 |  |
| tb_Coverage_MaxLat | DoubleTextBox |  | TextChanged: tab_Options_General_Update | ok ui/options/general.rs:233 |  |
| tb_Coverage_MinLat | DoubleTextBox |  | TextChanged: tab_Options_General_Update | ok ui/options/general.rs:241 |  |
| tb_Coverage_MaxLon | DoubleTextBox |  | TextChanged: tab_Options_General_Update | ok ui/options/general.rs:249 |  |
| tb_Coverage_MinLon | DoubleTextBox |  | TextChanged: tab_Options_General_Update | ok ui/options/general.rs:257 |  |
| cb_Options_Background_Calculations_Enable | CheckBox | Enable Background Pre-Calculations for paths/horizons etc. |  | ok ui/options/database.rs:556 |  |
| ud_Options_Database_Update_Period | NumericUpDown |  |  | ok ui/options/database.rs:547 |  |
| cb_Options_Locations_RestrictToAreaOfInterest | CheckBox | Restrict locations to current Area of Interest |  | ok ui/options/stations.rs:640 |  |
| cb_Options_SmallLettersForSubSquares | CheckBox | Small letters for subsquares: | CheckedChanged: cb_Options_SmallLettersForSubSquares_CheckedChanged | ok ui/options/stations.rs:618 |  |
| cb_Options_Locator_AutoLength | CheckBox | Cut locator to significant digits automatically (Minimum 6 digits): |  | ok ui/options/stations.rs:633 |  |
| ud_Options_Locator_MaxLength | NumericUpDown |  |  | ok ui/options/stations.rs:596 |  |
| tb_Options_DXLoc | LocatorTextBox |  | TextChanged: tb_Options_DXLoc_TextChanged | ok ui/options/stations.rs:719 |  |
| tb_Options_MyLoc | LocatorTextBox |  | TextChanged: tb_Options_MyLoc_TextChanged | ok ui/options/stations.rs:719 |  |
| cb_Options_UserSupplied_MaxLat | DoubleTextBox |  |  | ok ui/options/map.rs:769 |  |
| tb_Options_UserSupplied_MinLat | DoubleTextBox |  |  | ok ui/options/map.rs:749 |  |
| cb_Options_UserSupplied_MaxLon | DoubleTextBox |  |  | ok ui/options/map.rs:779 |  |
| cb_Options_UserSupplied_MinLon | DoubleTextBox |  |  | ok ui/options/map.rs:759 |  |
| cb_Options_Gauges_Show | CheckBox | Show large Tracking Display on map |  | ok ui/options/map.rs:862 |  |
| ud_Options_Gauges_Width | NumericUpDown |  |  | ok ui/options/map.rs:918 |  |
| cb_Options_Map_SmallMarkers | CheckBox | Use Small Markers for all Path Marks |  | ok ui/options/map.rs:896 |  |
| cb_Options_Map_LabelCalls | CheckBox | Show Labels with Callsign at Locations |  | ok ui/options/map.rs:904 |  |
| cb_Options_ShowUserSuppliedOverlay | CheckBox | User Supplied |  | ok ui/options/map.rs:688 | Switches the overlay drawing (D-023). |
| cb_Options_Beamwidths_Activate | CheckBox | Beamwidths |  | ok ui/options/map.rs:681 |  |
| cb_Options_Distances_Activated | CheckBox | Distance Circles |  | ok ui/options/map.rs:667 |  |
| cb_Options_Locators_Activate | CheckBox | Locator Grid |  | ok ui/options/map.rs:660 |  |
| cb_Options_Watchlist_Activate | CheckBox | Watchlist Locations |  | ok ui/options/map.rs:674 |  |
| cb_Options_Airports_Activate | CheckBox | Airports |  | ok ui/options/map.rs:653 |  |
| tb_Options_Planes_IconSize_S | Int32TextBox |  |  | ok ui/options/map.rs:331 |  |
| tb_Options_Planes_IconSize_H | Int32TextBox |  |  | ok ui/options/map.rs:322 |  |
| tb_Options_Planes_IconSize_M | Int32TextBox |  |  | ok ui/options/map.rs:313 |  |
| tb_Options_Planes_IconSize_L | Int32TextBox |  |  | ok ui/options/map.rs:304 |  |
| cb_Options_InfoWin_MyElevation | CheckBox | My Elevation |  | ok ui/options/map.rs:539 |  |
| cb_Options_InfoWin_MyAzimuth | CheckBox | My Azimuth |  | ok ui/options/map.rs:532 |  |
| cb_Options_InfoWin_MyDoppler | CheckBox | My Doppler |  | ok ui/options/map.rs:546 |  |
| cb_Options_InfoWin_DXDoppler | CheckBox | DX Doppler |  | ok ui/options/map.rs:567 |  |
| cb_Options_InfoWin_DXAzimuth | CheckBox | DX Azimuth |  | ok ui/options/map.rs:553 |  |
| cb_Options_InfoWin_DXElevation | CheckBox | DX Elevation |  | ok ui/options/map.rs:560 |  |
| cb_Options_InfoWin_Dist | CheckBox | Crossing Distance |  | ok ui/options/map.rs:466 |  |
| cb_Options_InfoWin_Time | CheckBox | Crossing Time |  | ok ui/options/map.rs:473 |  |
| cb_Options_InfoWin_Epsilon | CheckBox | Elevation Angles |  | ok ui/options/map.rs:487 |  |
| cb_Options_InfoWin_Squint | CheckBox | Squint Angle |  | ok ui/options/map.rs:494 |  |
| cb_Options_InfoWin_Angle | CheckBox | Crossing Angle |  | ok ui/options/map.rs:480 |  |
| rb_Options_InfoWin_Imperial | RadioButton | Imperial |  | ok ui/options/map.rs:384 |  |
| rb_Options_InfoWin_Metric | RadioButton | Metric |  | ok ui/options/map.rs:373 |  |
| tb_Options_Map_ToolTipFont | TextBox |  |  | ok ui/options/map.rs:403 | Read-only; shows "egui default" (Decision 9, D-024). |
| cb_Options_InfoWin_Position | CheckBox | Plane Position |  | ok ui/options/map.rs:417 |  |
| cb_Options_InfoWin_Alt | CheckBox | Plane Altitude |  | ok ui/options/map.rs:424 |  |
| cb_Options_InfoWin_Track | CheckBox | Plane Track |  | ok ui/options/map.rs:431 |  |
| cb_Options_InfoWin_Type | CheckBox | Plane Type |  | ok ui/options/map.rs:438 |  |
| cb_Options_InfoWin_Speed | CheckBox | Plane Speed |  | ok ui/options/map.rs:504 | Drawn in groupBox33; the Designer location lies outside groupBox7 (D-025, allowlisted). |
| tb_Options_Map_Update_Interval | Int32TextBox |  |  | ok ui/options/map.rs:219 |  |
| cb_Options_Map_Preloader_Enabled | CheckBox | Enable Map Preloading |  | ok ui/options/map.rs:182 |  |
| ud_Options_Map_Opacity | PercentageControl |  |  | ok ui/options/map.rs:175 |  |
| ud_Options_Map_Preloader_MaxZoom | NumericUpDown |  |  | ok ui/options/map.rs:200 |  |
| cb_Options_Elevation_GLOBE_EnableCache | CheckBox | Keep downloaded elevation tiles |  | ok ui/options/elevation.rs:211 |  |
| cb_Options_Elevation_GLOBE | CheckBox | Use GLOBE elevation data |  | ok ui/options/elevation.rs:203 |  |
| cb_Options_Elevation_SRTM3_EnableCache | CheckBox | Keep downloaded elevation tiles |  | ok ui/options/elevation.rs:211 |  |
| cb_Options_Elevation_SRTM3 | CheckBox | Use SRTM3 elevation data |  | ok ui/options/elevation.rs:203 |  |
| cb_Options_Elevation_SRTM1_EnableCache | CheckBox | Keep downloaded elevation tiles |  | ok ui/options/elevation.rs:211 |  |
| cb_Options_Elevation_SRTM1 | CheckBox | Use SRTM1 elevation data |  | ok ui/options/elevation.rs:203 |  |
| cb_Options_Elevation_ASTER3_EnableCache | CheckBox | Keep downloaded elevation tiles |  | ok ui/options/elevation.rs:211 |  |
| cb_Options_Elevation_ASTER3 | CheckBox | Use ASTER3 elevation data |  | ok ui/options/elevation.rs:203 |  |
| cb_Options_Elevation_ASTER1_EnableCache | CheckBox | Keep downloaded elevation tiles |  | ok ui/options/elevation.rs:211 |  |
| cb_Options_Elevation_ASTER1 | CheckBox | Use ASTER1 elevation data |  | ok ui/options/elevation.rs:203 |  |
| tb_Options_Path_MaxLength | DoubleTextBox |  |  | ok ui/options/path.rs:206 |  |
| cb_Options_Path_BestCaseElevation | CheckBox | Use best case elevation from grid square for both stations if precise location is unknown |  | ok ui/options/path.rs:222 |  |
| cb_Options_TracePositions | CheckBox | Trace aircraft positions to files (Caution: this will cause a lot of files in <AirScout's Temp directory>/PlanePositions!) |  | ok ui/options/planes.rs:359 |  |
| int32TextBox1 | Int32TextBox |  |  | ok ui/options/planes.rs:94 |  |
| cb_Options_Planes_ExtendedPlausibilityCheck_Enabled | CheckBox | Enable extended plausibility check of aircraft info |  | ok ui/options/planes.rs:81 |  |
| tb_Options_Planes_Interval | Int32TextBox |  |  | ok ui/options/planes.rs:73 |  |
| cb_Options_Planes_LogErrors | CheckBox | Log errors as warnings to AirScout's main logfile |  | ok ui/options/planes.rs:98 |  |
| cb_Options_Planes_KeepHistory | CheckBox | Keep Plane Position History |  | ok ui/options/planes.rs:170 |  |
| ud_Options_Planes_Position_DatabaseLifetime | NumericUpDown |  |  | ok ui/options/planes.rs:150 |  |
| tb_Options_Planes_Positions_TTL | Int32TextBox |  |  | ok ui/options/planes.rs:337 |  |
| tb_Options_Planes_MaxAlt | Int32TextBox |  |  | ok ui/options/planes.rs:322 |  |
| tb_Options_Planes_MinAlt | Int32TextBox |  |  | ok ui/options/planes.rs:307 |  |
| tb_Options_Planes_Filter_MinAlt | Int32TextBox |  |  | ok ui/options/planes.rs:226 |  |
| tb_Options_Planes_Filter_Max_Circumcircle | Int32TextBox |  |  | ok ui/options/planes.rs:206 |  |
| cb_Options_Alarm_Activate | CheckBox | Activate Alarm |  | ok ui/options/alarm.rs:18 |  |
| cb_Options_Alarm_PlaySound | CheckBox | Play sound |  | ok ui/options/alarm.rs:65 |  |
| tb_Options_Alarm_Distance | DoubleTextBox |  |  | ok ui/options/alarm.rs:38 |  |
| tb_Options_Webserver_Port | Int32TextBox |  |  | ok ui/options/network.rs:98 |  |
| cb_Options_Server_Activate | CheckBox | Activate Network Server |  | ok ui/options/network.rs:42 |  |
| tb_Options_Server_Port | Int32TextBox |  |  | ok ui/options/network.rs:78 |  |
| tb_Options_Server_Name | TextBox |  |  | ok ui/options/network.rs:67 |  |
| tb_Options_SpecLab_UpdateInterval | DoubleTextBox |  |  | ok ui/options/speclab.rs:78 |  |
| tb_Options_SpecLab_F2 | Int32TextBox |  |  | ok ui/options/speclab.rs:62 |  |
| tb_Options_SpecLab_F1 | Int32TextBox |  |  | ok ui/options/speclab.rs:56 |  |
| tb_SpecLab_FileName | TextBox |  |  | ok ui/options/speclab.rs:51 |  |
| tb_SpecLab_URL | TextBox |  |  | ok ui/options/speclab.rs:41 |  |
| cb_SpecLab_Enabled | CheckBox | Activate Connection |  | ok ui/options/speclab.rs:26 |  |
| tb_Options_Track_UDP_AirScout_Port | Int32TextBox |  |  | ok ui/options/track.rs:263 |  |
| tb_Options_Track_UDP_WinTest_Port | Int32TextBox |  |  | ok ui/options/track.rs:257 |  |
| tb_Options_Track_Serial_Baudrate | Int32TextBox |  |  | ok ui/options/track.rs:203 |  |
| tb_Options_Track_Serial_Port | TextBox |  |  | ok ui/options/track.rs:190 |  |
| tb_Options_Track_Offset | Int32TextBox |  |  | ok ui/options/track.rs:129 |  |
| int32TextBox2 | Int32TextBox |  |  | ok ui/options/track.rs:110 |  |
| cb_Options_Track_Activate | CheckBox | Activate Tracking | CheckedChanged: cb_Options_Track_Activate_CheckedChanged | ok ui/options/track.rs:94 |  |
| cb_Options_Watchlist_SyncWithKST | CheckBox | Keep in sync with KST user list (needs wtKST > V3.1 and network functions activated): | CheckedChanged: cb_Options_Watchlist_SyncWithKST_CheckedChanged | ok ui/options/watchlist.rs:60 |  |
| tb_Options_Watchlist_MaxCount | Int32TextBox |  |  | ok ui/options/watchlist.rs:50 |  |
| cb_Options_NewsFeed | CheckBox | Notify me on news published by www.airscout.eu |  | ok ui/options/misc.rs:78 |  |
| label209 | Label | Filename: |  | ok ui/options/map.rs:710 |  |
| label210 | Label | Opacity: |  | ok ui/options/map.rs:730 |  |
| pc_Options_UserSupplied_Opacity | PercentageControl |  |  | ok ui/options/map.rs:737 | Shown as a whole percentage; accepts `30%` or `0.3`. |
| tb_Options_UserSupplied_Filename | TextBox |  |  | ok ui/options/map.rs:803 | An empty field stores no file. |
| btn_Options_UserSupplied_Filename | Button | Select | Click: btn_Options_UserSupplied_Filename_Click | ok ui/options/map.rs:718 | Path field and Tmp listing instead of the native dialog (D-022). |
| labelMaxDelta | Label | Max. el. delta path to plane |  | ok ui/options/planes.rs:266 |  |
| tb_Options_Planes_MaxDelta | Int32TextBox |  |  | ok ui/options/planes.rs:272 |  |

## PercentageControl

| Control | Kind | Text | C# handlers | Rust | Notes |
|---|---|---|---|---|---|

Reusable `widgets::percentage_field`.

## PlaneFeedDisclaimerDlg

| Control | Kind | Text | C# handlers | Rust | Notes |
|---|---|---|---|---|---|
| btn_DeepLinkDlg_Accept | Button | Accept |  | ok ui/dialogs/disclaimer.rs:63 |  |
| btn_DeepLinkDlg_Decline | Button | Decline |  | ok ui/dialogs/disclaimer.rs:70 |  |

## PlaneFeedSettingsDlg

| Control | Kind | Text | C# handlers | Rust | Notes |
|---|---|---|---|---|---|
| gb_Info | GroupBox | Info |  | ok ui/dialogs/feed_settings.rs:217 |  |
| lbl_Info | Label | PlaneFeed Info |  | ok ui/dialogs/feed_settings.rs:219 | The feed's info (D-052). |
| gb_Properties | GroupBox | Settings |  | ok ui/dialogs/feed_settings.rs:212 | `pg_Main` is the key/value editor (D-060). |
| gb_Version | GroupBox | Version |  | ok ui/dialogs/feed_settings.rs:222 |  |
| lbl_Version | Label | PlaneFeed Version |  | ok ui/dialogs/feed_settings.rs:224 | The AirScout-RS version (D-052). |

## PlaneHistoryDlg

| Control | Kind | Text | C# handlers | Rust | Notes |
|---|---|---|---|---|---|
| label1 | Label | Hex: |  | ok ui/dialogs/plane_history.rs:170 |  |
| label2 | Label | Call: |  | ok ui/dialogs/plane_history.rs:193 |  |
| label3 | Label | or |  | ok ui/dialogs/plane_history.rs:186 |  |
| cb_Hex | ComboBox |  | TextChanged: cb_Hex_TextChanged | ok ui/dialogs/plane_history.rs:178 |  |
| cb_Call | ComboBox |  | TextChanged: cb_Call_TextChanged | ok ui/dialogs/plane_history.rs:201 |  |
| btn_Export | Button | Export | Click: btn_Export_Click | ok ui/dialogs/plane_history.rs:211 |  |
| tsl_Status | ToolStripStatusLabel | Status |  | ok ui/dialogs/plane_history.rs:228 | D-052: the texts of the dialog's own jobs, in the status strip `ss_Main`. |
| label4 | Label | Use this dialog to export a single aircraft's position history.  You can select the aircraft by Hex or by Call. |  | ok ui/dialogs/plane_history.rs:164 |  |
| btn_Close | Button | Close |  | ok ui/dialogs/plane_history.rs:220 |  |

## ScoutBaseDatabaseMaintenanceDlg

| Control | Kind | Text | C# handlers | Rust | Notes |
|---|---|---|---|---|---|
| tsl_Status | ToolStripStatusLabel | Status |  | not ported: dead code | D-059: the C# never opens this form; DatabaseMaintenanceDlg serves every database. |
| groupBox1 | GroupBox | Tables |  | not ported: dead code | D-059: the C# never opens this form; DatabaseMaintenanceDlg serves every database. |
| ch_TableName | ColumnHeader | TableName |  | not ported: dead code | D-059: the C# never opens this form; DatabaseMaintenanceDlg serves every database. |
| ch_Description | ColumnHeader | Description |  | not ported: dead code | D-059: the C# never opens this form; DatabaseMaintenanceDlg serves every database. |
| ch_Entries | ColumnHeader | Entries |  | not ported: dead code | D-059: the C# never opens this form; DatabaseMaintenanceDlg serves every database. |
| ch_Action | ColumnHeader | Action |  | not ported: dead code | D-059: the C# never opens this form; DatabaseMaintenanceDlg serves every database. |
| lbl_Info | Label | The Scoutbase database is containing location and QRV infos. Each information has a unique database key:  callsign and 6-digit Maidenhead locator square.   The database is periodically updated from a global web database. The operator can modify/add entries. |  | not ported: dead code | D-059: the C# never opens this form; DatabaseMaintenanceDlg serves every database. |

## SetTimeDlg

| Control | Kind | Text | C# handlers | Rust | Notes |
|---|---|---|---|---|---|
| label1 | Label | You can set online/offline mode here and set a start time for offline mode. |  | ok ui/dialogs/set_time.rs:88 |  |
| btn_SetTimeDlg_OK | Button | OK |  | ok ui/dialogs/set_time.rs:118 |  |
| btn_SetTimeDlg_Cancel | Button | Cancel |  | ok ui/dialogs/set_time.rs:127 |  |
| cb_Time_Online | CheckBox | Online mode: use current PC time (Default). | CheckedChanged: cb_Time_Online_CheckedChanged | ok ui/dialogs/set_time.rs:94 |  |

## Splash

| Control | Kind | Text | C# handlers | Rust | Notes |
|---|---|---|---|---|---|
| pb_Main | PictureBox |  | Click: pb_Main_Click, Paint: pb_Main_Paint | ok ui/dialogs/splash.rs:140 | D-050: lettering instead of the bitmap; a click continues at once. |

## TrafficDlg

| Control | Kind | Text | C# handlers | Rust | Notes |
|---|---|---|---|---|---|
| groupBox1 | GroupBox | Traftic Map |  | ok ui/dialogs/traffic.rs:196 | Anchored on all sides from the 832×577 baseline (D-062). |
| gm_Options_Traffic | GMapControl |  | OnRouteEnter: gm_Options_Traffic_OnRouteEnter | ok ui/dialogs/traffic.rs:199 | D-061: cached tiles only. The C# handler is empty. |
| groupBox2 | GroupBox | Traffic Data |  | ok ui/dialogs/traffic.rs:213 | D-062: ends where ss_Main starts. |
| btn_Options_Traffic_Show | Button | Show | Click: btn_Options_Traffic_Show_Click | ok ui/dialogs/traffic.rs:257 |  |
| btn_Options_Traffic_Close | Button | Close | Click: btn_Options_Traffic_Close_Click | ok ui/dialogs/traffic.rs:266 | Also Enter (AcceptButton) and the ×. |
| tsl_Main | ToolStripStatusLabel | Press Show to start calculation. |  | ok ui/dialogs/traffic.rs:277 | D-052: the texts of the dialog's own job, in ss_Main. |
| label1 | Label | From: |  | ok ui/dialogs/traffic.rs:217 |  |
| label2 | Label | To: |  | ok ui/dialogs/traffic.rs:228 |  |
| label3 | Label | Opacity[%]: |  | ok ui/dialogs/traffic.rs:239 |  |
| ud_Opacity | NumericUpDown |  |  | ok ui/dialogs/traffic.rs:244 |  |

## WatchlistDlg

| Control | Kind | Text | C# handlers | Rust | Notes |
|---|---|---|---|---|---|
| tsl_Watchlist_Main | ToolStripStatusLabel | tsl_Main |  | ok ui/dialogs/watchlist.rs:339 | D-052: "Lists are being populated. Please wait..." until the station list arrives, then "Ready.", in `ss_Watchlist_Main`. |
| btn_Watchlist_Add | Button | > | Click: btn_Watchlist_Add_Click | ok ui/dialogs/watchlist.rs:288 |  |
| btn_Watchlist_Remove | Button | < | Click: btn_Watchlist_Remove_Click | ok ui/dialogs/watchlist.rs:296 |  |
| btn_Watchlist_RemoveAll | Button | << | Click: btn_Watchlist_RemoveAll_Click | ok ui/dialogs/watchlist.rs:304 |  |
| btn_Watchlist_Cancel | Button | Cancel |  | ok ui/dialogs/watchlist.rs:322 |  |
| btn_Watchlist_OK | Button | OK |  | ok ui/dialogs/watchlist.rs:312 |  |
| label1 | Label | You can select callsigns from database and set them on a watchlist. |  | ok ui/dialogs/watchlist.rs:225 |  |
| tb_Watchlist_Callsigns | TextBox |  | TextChanged: tb_Watchlist_Callsigns_TextChanged | ok ui/dialogs/watchlist.rs:246 |  |
| tb_Watchlist_Selected | TextBox |  | TextChanged: tb_Watchlist_Selected_TextChanged | ok ui/dialogs/watchlist.rs:255 |  |
| dgv_Watchlist_Callsigns | DataGridView |  | CellContentDoubleClick: dgv_Watchlist_Callsigns_CellContentDoubleClick, CellPainting: dgv_Watchlist_Callsigns_CellPainting | ok ui/dialogs/watchlist.rs:265 |  |
| dgv_Watchlist_Selected | DataGridView |  | CellContentDoubleClick: dgv_Watchlist_Selected_CellContentDoubleClick, CellPainting: dgv_Watchlist_Selected_CellPainting | ok ui/dialogs/watchlist.rs:275 |  |
| label2 | Label | Available Callsigns |  | ok ui/dialogs/watchlist.rs:232 |  |
| label3 | Label | Selected Callsigns |  | ok ui/dialogs/watchlist.rs:239 |  |

## Summary

| Window | rows | ok | missing | not ported |
|---|---|---|---|---|
| AircraftDatabaseMaintenanceDlg | 7 | 0 | 0 | 7 |
| CleanupDlg | 10 | 7 | 2 | 1 |
| CrossingHistoryDlg | 8 | 8 | 0 | 0 |
| DatabaseEditDlg | 5 | 5 | 0 | 0 |
| DatabaseMaintenanceDlg | 8 | 8 | 0 | 0 |
| DeleteSingleStationDlg | 7 | 7 | 0 | 0 |
| ElevationCopyrightDlg | 0 | 0 | 0 | 0 |
| FirstRunWizard | 67 | 67 | 0 | 0 |
| HistoryFromURLDlg | 12 | 12 | 0 | 0 |
| HorizonDlg | 28 | 28 | 0 | 0 |
| LicenseDlg | 1 | 1 | 0 | 0 |
| LocalObstructionsDlg | 4 | 4 | 0 | 0 |
| MapDlg | 115 | 115 | 0 | 0 |
| MapProviderDlg | 2 | 2 | 0 | 0 |
| MapStationDlg | 21 | 21 | 0 | 0 |
| OptionsDlg | 541 | 535 | 3 | 3 |
| PercentageControl | 0 | 0 | 0 | 0 |
| PlaneFeedDisclaimerDlg | 2 | 2 | 0 | 0 |
| PlaneFeedSettingsDlg | 5 | 5 | 0 | 0 |
| PlaneHistoryDlg | 9 | 9 | 0 | 0 |
| ScoutBaseDatabaseMaintenanceDlg | 7 | 0 | 0 | 7 |
| SetTimeDlg | 4 | 4 | 0 | 0 |
| Splash | 1 | 1 | 0 | 0 |
| TrafficDlg | 10 | 10 | 0 | 0 |
| WatchlistDlg | 13 | 13 | 0 | 0 |
