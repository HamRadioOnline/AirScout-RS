# Desktop app

Start the desktop app and use the first-run wizard to set your coverage area,
elevation models, station and plane feed.

```sh
cargo run -p airscout --release
```

- The live map shows paths, profiles and nearby aircraft. MULTI mode follows
  checked stations in the watchlist. HISTORY pauses the live feed and replays
  recorded positions. History downloads have no default URL. They start after
  you accept the disclaimer and press Start.
- Options controls up to three simultaneous plane feeds (see
  [plane-feeds.md](plane-feeds.md)), elevation downloads, alerts, map
  preloading, tracking and CAT.
- Tracking can send UDP, write `<data directory>/Tmp/azel.dat` or drive a
  GS-232A rotator. Windows also supports HRD DDE and OmniRig. These hardware
  integrations have yet to be tested with real devices.
- Theme: the window follows the system theme by default. Pick System, Light
  or Dark in "View → Theme" (applies and saves at once) or in Options →
  General "Appearance" (applies on OK). The setting is `gui.theme` in
  `settings.toml`.
- Dark map: in dark mode the maps draw a dark basemap. With map downloads
  allowed they show Thunderforest Transport Dark, with your Thunderforest API
  key (Options → Map) or, without one, a key built into release builds. A key
  check (one tile request) runs when a dark map is first shown, including the
  first-run wizard maps. While a dark map is shown it repeats every 30 minutes
  after a success and after 5 minutes when the check fails for another reason
  (no connection, a server error or a redirect). Transport Dark tiles are
  downloaded only after a successful check. They are kept without the key in
  `tiles/transport-dark` in the data directory and downloaded again after 30
  days. Until the check succeeds, for example offline, the maps show the
  Transport Dark tiles kept there and the chosen tiles darkened on your
  computer for the rest. If Thunderforest refuses the key, in the check or for
  any tile, every map uses the darkened chosen tiles for the rest of the
  session and that key is not checked again. A refusal shows one status
  message; a failed check shows none. Builds from source have no built-in key.
  Transport Dark tiles are not stored in the offline tile store, and map
  preloading and area downloads keep the chosen provider. Untick Options → Map
  "Dark map in dark mode" (`gui.map_dark`) to keep the light tiles.
- `airscout --clean` opens a dialog for resetting settings and deleting
  databases or caches. It leaves the offline tile store in place.

## Local files and offline maps

- Settings are in `settings.toml` in the OS config directory. On macOS that
  directory is `~/Library/Application Support/eu.airscout.AirScout-RS/`. On
  Linux it is `~/.config/airscout-rs/`. Unix settings files use mode `0600`.
- The data directory holds the databases and elevation data. It is the same
  directory on macOS, `~/.local/share/airscout-rs` (or
  `$XDG_DATA_HOME/airscout-rs`) on Linux, and `./data` if the OS supplies no
  data directory.
- The app looks in `<data directory>/maptiles.gmdb` before fetching tiles.
  Populate it with `maptile-gen import` or the map preloader. Browsed tiles
  are cached in `<data directory>/tiles` according to their HTTP headers.
- Map preloading is off by default. When enabled, it uses the mirror at
  `http://www.airscout.eu/downloads/ScoutBase/1/MapData/OpenStreetMaps/`.
- No data is downloaded from www.airscout.eu at program start by default: the
  station, aircraft and elevation updates run only when you choose "On Program
  Startup" or "Periodically" in Options → Database ("Never" is the default).
  Missing elevation data is downloaded, with the updates and when a path is
  calculated, while "Download missing elevation data" (Options → Database) is
  on; it is on by default.
- "File → Download data for the area…" preloads everything AirScout needs for
  the configured area so a contest can run fully offline. It shows the tile and
  square counts and the estimated size against the free disk space before it
  starts, downloads map tiles only from the airscout.eu mirror (never a map
  provider's own server), and skips tiles and squares already stored.

## CAT

The default CAT engine connects to `rigctld`. Use Hamlib 4.0 or newer and
start it with `rigctld -m <model> -r <device>`. Leave the `--vfo` flag off.

See the [build instructions](../README.md#build-and-test) for native Hamlib.
If the linker cannot find Hamlib, set `RUSTFLAGS="-L <libdir>"`
(`RUSTFLAGS="-L/opt/homebrew/lib"` for Homebrew on Apple Silicon).
