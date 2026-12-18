# Command line and tools

Use `--help` on any tool or subcommand below for its options.

**`airscout-cli`** runs propagation and aircraft queries and prints JSON.
Positions are Maidenhead locators or `lat,lon`.

```sh
airscout-cli path --from JO50AA --to JO61UF --band 144 --data ./data --download
airscout-cli feeds
```

**`airscout-cli wintest-sim`** sends a Win-Test message and can listen for replies.

```sh
airscout-cli wintest-sim --msg ASSETPATH --data "1443000,TE1ST,JO50AA,TE2ND,JO61AA" --listen 5
```

**`airscout-cli horizon-gen`** writes a horizon CSV per station using local elevation data.

```sh
airscout-cli horizon-gen --data ./data --stations all --out ./horizons
```

**`catcheck`** tests CAT using the app's settings or command-line overrides.

```sh
catcheck --engine rigctld --host localhost --port 4532 status
```

Interrupting its Doppler test can leave the rig changed. Use the values printed
on the `saved:` line to restore it by hand.

**`elevation-tile-gen`** makes elevation tiles, square ZIPs and catalogues from
local SRTM or GLOBE data. The source data licences apply.

```sh
elevation-tile-gen tiles ./srtm3/*.hgt --out ./www/ElevationData/SRTM3
```

**`airscout-cli elevation-coverage`** compares a local or downloaded catalogue
with the local elevation store.

```sh
airscout-cli elevation-coverage --download --model srtm3 --data ./data --geojson coverage.json
```

**`maptile-gen`** imports and exports local map tiles and combines PNGs. Point
`--db` at the app's tile store to use the imported tiles in AirScout.

```sh
maptile-gen import --db maptiles.gmdb ~/old/Data.gmdb
```

## Golden tests

Tests use the C# reference results in `tests/golden/` and need no internet
access or .NET. Regenerate the fixtures with `tools/golden-harness/run.sh`
(Docker). See [CONTRIBUTING.md](../CONTRIBUTING.md) for the CI checks.

## Companion windows

**`airscout-viewclient`** connects to the desktop web server at
`http://localhost:9880` on startup. Enable it in AirScout first. For a remote
server, enter its HTTP or HTTPS address and press **Connect**. Use a trusted
network. PlaneServer alone does not provide the path endpoints.

The client refreshes settings and aircraft every five seconds after each poll.
Select an aircraft to center the map and draw its crossing line. Hover over the
list for speed, altitude, track and registration. The chart uses kilometres and
metres. **My paths…** opens both stations and the band for editing. Enter MY
and DX callsigns and optional Maidenhead locators. A blank locator uses the
latest station location on the server. **Show path** applies the route for
this session. **Save & show** also adds it to `viewclient-paths.toml` next to
the local settings file. Choose a saved route to display it, or use **Server
path** to follow the server again. Only one path is displayed at a time.

**Fit path** frames both stations. As in AirScout, black indicates a valid
path and red indicates missing or incomplete data. Magenta marks the section
visible from both ends below the configured maximum aircraft altitude.
Reconnect to reload terrain after changing server elevation data.

**`rainscout`** starts with the local AirScout station coordinates, antenna
heights and band. Search the local station database for a DX call or edit the
locators. Choose a terrain model already downloaded in AirScout. Changes in this
window are session-only. Click the map to select a scatter point, then enter
the cloud-top altitude above sea level or use zero to evaluate a height range.
The higher of the two terrain and Fresnel clearance requirements controls the
result. Each leg must be 0.2–1500 km. Missing samples prevent a prediction.

[RainViewer](https://www.rainviewer.com/api/weather-maps-api.html) provides
precipitation tiles. Select a timestamp with the time slider. The dBZ estimate
uses the closest five-dBZ colour in the [Universal Blue palette](https://www.rainviewer.com/api/color-schemes.html)
at radar zoom 7. A transparent pixel can mean missing coverage. The visibility
estimate describes geometry only. It cannot confirm a radio contact.

### RainScout weather layers

The **Radar** menu also offers German radar reflectivity (WN) and precipitation
(RV) from [DWD](https://maps.dwd.de/geoserver/wms?service=WMS&request=GetCapabilities).
Select **Off** to view the other layers on their own. Enabled layers refresh
every five minutes. Each layer displays its own UTC timestamp. Selecting an
older RainViewer frame hides the live overlays and suspends automatic heights.

- **Cloud tops · Europe** displays [EUMETSAT cloud-top heights](https://view.eumetsat.int/productviewer/productDetails/msg_fes%3Acth).
  **Use satellite height at SCP** samples the selected point locally, even
  with the cloud overlay hidden. The estimate uses the rendered colour legend
  in roughly 490 m steps. Satellite cloud tops can differ from radar echo tops.
  Outside coverage, with an unrecognised or transparent pixel, or after one
  hour, RainScout falls back to the manual value or height range.
- **Lightning** shows DWD lightning density over Germany. Select the satellite
  option for [EUMETSAT accumulated flash area](https://view.eumetsat.int/productviewer/productDetails/mtg_fd%3Ali_afa)
  across the European map. These layers show areas of activity. A blank
  pixel does not guarantee that there is no lightning.

### Terrain coverage

Enable **My horizons · 360°** to trace the minimum (red) and maximum (yellow)
height contours around your station. Each degree uses a 500 km terrain
profile. Missing data leave gaps. Download the corresponding tiles in
AirScout first. High-resolution models can take longer. Use **Cancel** to
stop the background calculation.

**Stations around SCP** checks local database stations within 10–500 km of
the selected point. It uses each station’s antenna height for the selected
band, falling back to the band default. Hover over a marker to see the
required height for that leg. Purple indicates visibility at the supplied
cloud height. With a range, red indicates visibility at the minimum and
yellow at the maximum only. Grey indicates an obstructed or unknown path.

## Liquid Glass

All four GUI programs — **`airscout`**, **`airscout-viewclient`**,
**`rainscout`** and **`airscout-planeserver`** (when run without `--headless`)
— include an optional Liquid Glass layout alongside the classic layout. They
start in the classic layout by default and are shipped in every release package.

- Switch during a session via **View → Liquid Glass** in AirScout or the
  **Liquid Glass** button in ViewClient, RainScout and PlaneServer. Click
  **Classic** in the top bar (or **View → Classic layout**) to switch back.
  Toggling in the UI saves the preference in `glass-background.toml` next to
  the AirScout settings and applies to all four GUI programs.
- Pass `--glass` or `--classic` on the command line to override the layout for
  the current session without changing the saved preference.

In AirScout, the Liquid Glass layout uses AirScout's right-hand control column.
Pause playback to edit stations, choose a band or switch between **Single**,
**Multi** and **Opt**. In **Single**, QRB gives distance in kilometres and QTF
gives bearing in degrees. The status strip shows the database LEDs, TRK, ROT
and CAT. Drag the dividers between panels to adjust the layout. Dialogs and
popups (such as Options, Watchlist, Horizon, Traffic, My paths and Glass
background) also render on Liquid Glass while Liquid Glass is active; the
first-run wizard retains its classic layout.

Open **Aircraft** in AirScout's top bar for the live list. It sorts by
potential, then by crossing distance. Arrows show the aircraft's track. A tilde
marks estimated altitudes. The potential column appears when at least one
aircraft has positive potential. Click a row to select the aircraft on the map.
Click it again to clear the selection.

Use **Fit** to frame the path and **Auto Center** to keep it in view when
resizing. **System** opens feed, database, tracking, rotor and CAT details.
Double-click the UTC clock while paused to set the time.

In AirScout, ViewClient and RainScout, the toolbar, sidebar and lower panels
float over the map. WGPU renders a half-resolution copy of the map behind them,
sharing the loaded tiles and textures. Panning and zooming change what shows
through the glass, while the main map, plots and text stay at full resolution.
In PlaneServer (which has no map), the glass panels refract the configurable
gradient backdrop.

In **View → Glass background…** (and directly inside **Options → General** in
AirScout or the **General** tab in PlaneServer while Liquid Glass is active),
map-based windows let you choose **Gradient**, **Blend** (45% map) or **Map**
and fine-tune **Map visibility** between 0% and 100%. All four windows let you
choose **Waves**, **Linear** or **Soft**, and adjust the two colours, intensity
and angle. The main map and path profile keep their original colours.

Changes apply immediately for the session. **Reset** restores the original
blend. **Save as default** stores the current settings in
`glass-background.toml` next to the AirScout settings so all four GUI apps load
them on startup.
