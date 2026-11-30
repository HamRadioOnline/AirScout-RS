# Dark and light mode — design

Date: 2026-11-30. Owner decisions in the conversation of the same day.

## Intent

AirScout-RS follows the system theme through egui, but nothing in the port was built for
it. On Windows in light mode the main window showed a black background (fixed in 9fa0907:
the window is cleared with the theme's panel colour). In dark mode the fixed WinForms
colours of the original (white text boxes, green and red locator boxes, yellow notes) and
the light OpenStreetMap tiles clash with the dark surfaces. The goal: the user picks
System, Light or Dark, and every window looks deliberate in both themes.

## Goals

- A theme setting with three values: System (default), Light, Dark.
- Set in Options → General and switched quickly from the menu bar (View → Theme).
- In dark mode every fixed colour of the UI has a dark variant: neutral surfaces follow
  the theme; signal colours (valid green, invalid red, warning yellow, the UTC box, the
  LEDs) stay recognisable but muted.
- In dark mode the maps use a dark basemap (Thunderforest Transport Dark with a key, else
  the chosen tiles darkened locally).

## Non-goals

- A separate night (red) mode.
- Theming the MSI installer (classic Win32 dialogs, always light).
- Changing the light theme: in light mode every window stays as it is today.

## Anti-goals

- A dark mode where any text is hard to read (contrast below 4.5:1 for text).
- Rewriting stored settings: a settings file without the key gets System.

## Approaches

1. **Palette module (chosen).** One `ui::palette` module names each semantic colour
   (`field_bg`, `field_text`, `valid_bg`, `invalid_bg`, `note_bg`, …) with its light value
   (the exact WinForms colour used today) and a dark value. Every hard-coded `Color32` in
   the UI (about 110 places in 30 files) is replaced by a palette lookup on
   `ui.visuals().dark_mode`. Light mode stays identical by construction; tests can check
   every pair.
2. Patch the egui `Visuals` only. Cheap, but the fixed WinForms colours ignore `Visuals`,
   so the white and green boxes would stay bright in dark mode. Rejected.
3. Invert the whole frame in dark mode. Breaks signal colours and the maps. Rejected.

## Design

### Setting

- `gui.theme`: `"System"` (default), `"Light"`, `"Dark"`. A missing key gives System.
- Applied each frame through `ctx.set_theme(ThemePreference)`. The window clear colour
  follows (9fa0907).
- Options → General: a Rust-only "Appearance" combo box after the original controls of
  its group (new deviation entry). Like every Options edit it applies on OK.
- Menu bar (Rust-only, D-002): View → Theme → System / Light / Dark as radio items. A
  choice applies at once and is saved like the other menu-bar settings.

### Colours

- `ui::palette`: each colour as `Pair { light, dark }` plus `fn get(&self, dark: bool)`.
- Light values are exactly today's values, so light mode does not change.
- Dark values: neutral surfaces from the egui dark `Visuals` (`extreme_bg_color` for text
  boxes, `text_color()` for text); signal colours as darker, less saturated variants of
  the WinForms colour with light text on them.
- Map content drawn over the tiles (tracks, planes, markers, the magenta area rectangle,
  the coverage green and red) keeps its colours; they are tested for visibility on the
  dark basemap only where needed.

### Dark basemap

CARTO Dark Matter was the first idea; it now needs an API key (checked 2026-11-30: without
one every tile reads "API KEY REQUIRED"). Owner decision: Thunderforest.

- Options → Map: "Dark map in dark mode" (Rust-only check box, default on). While it is on
  and the theme is dark, every map (main, Spectrum, dialogs, wizard) draws a dark basemap:
  - with a Thunderforest API key: Thunderforest "Transport Dark",
    `https://tile.thunderforest.com/transport-dark/{z}/{x}/{y}.png?apikey={apikey}`, max
    zoom 22, attribution "Maps © Thunderforest, Data © OpenStreetMap contributors";
  - without a key: the chosen provider's tiles, darkened while drawing (inverted, hue
    turned back by 180°, lower brightness and saturation), so stored tiles, the map
    preloader and "Download data for the area" still work offline.
- Which key (owner decision): the user's own key from Options → Map first; else a key
  built into release builds. The release workflows pass the repository secret
  `THUNDERFOREST_API_KEY` as an environment variable of the build (not `RUSTFLAGS`), and
  the code reads it with `option_env!`. Builds without the secret (local, forks) have no
  built-in key and use the darkened tiles. The built-in key is used only for Transport
  Dark, never for OCM Landscape, the preloader or the area download (bulk downloads need
  a paid Thunderforest plan). It is never shown in Options, written to `settings.toml`,
  logged, or put into the repository. It is public in effect (readable from the
  binary); all users share its free quota of 150,000 tiles a month.
- Tested 2026-11-30: the key returns a 256×256 Transport Dark PNG (HTTP 200); an invalid
  key returns HTTP 401 with a JSON body.
- Fallback (owner decision): when Thunderforest refuses the key (HTTP 401, 403 or 429,
  or a body that is not an image, e.g. quota used up or key revoked), the maps switch to
  the darkened tiles of the chosen provider for the rest of the session, without
  further Transport Dark requests. Network errors and other failures count per tile as
  today and do not switch.
- Transport Dark has no GMap `DbId`, so its tiles are not in the tile store, the map
  preloader or "Download data for the area". They load over HTTP into the disk cache.
  Offline, a dark map with a key has only what the disk cache holds; the check box off
  shows the stored tiles of the chosen provider.
- `TERMS-AIRSCOUT-RS` already names tile.thunderforest.com with the key; the sentence
  adds that dark mode uses it too, with the built-in HamRadioOnline key when the user
  has none.

### Tests

- Palette: each pair's light value equals the colour it replaced (a table test); each
  text-on-background pair reaches 4.5:1 in dark mode.
- Settings: default System, missing key gives System, stored values stay.
- Render tests: the main window, Options (every page), the wizard (every page) and the
  dialogs are traced once in light and once in dark mode. Light traces keep matching the
  Designer references. Dark traces check that no traced text has contrast below 4.5:1
  against the colour it is drawn on.
- Maps: in dark mode with the check box on, the probes show the Transport Dark URL with a
  key and the chosen provider's URL with the darkening flag without one. With the box off
  or in light mode, the chosen URL without darkening.

### Docs

- New deviation entries for the theme combo box, the View → Theme menu, the dark map check
  box and the dark basemap.
- `docs/desktop.md`: the theme and the dark map.
- `TERMS-AIRSCOUT-RS`: Thunderforest Transport Dark in dark mode.

## Left to the builder

- The exact dark values of each palette pair, within the contrast rule.
- The grouping of the colour replacements into tasks (by window).
