# Port version scheme — design

Status: approved by the owner on 2026-12-01.

## Intent

The port carries the version of its upstream base (C# AirScout 1.4.5.1) plus a
port counter, so users see which upstream release it follows and which port
release they run: `1.4.5.1.001`. The first stable release is `v1.4.5.1.001`.

## Goals

- One source of truth for the version in the repository.
- Everything a person reads shows the display version `U1.U2.U3.U4.PPP`
  (`PPP` = three-digit, zero-padded port counter, 001–999).
- Every machine-compared version grows with each release, also across a new
  upstream base (1.4.5.1.xxx < 1.4.5.2.001 < 1.4.6.0.001).
- Tag check, packaging and workflows accept the new tag forms.

## Non-goals

- No WinGet publication (skipped while `WINGET_TOKEN` is unset; the workflow
  stays as is).
- No change to how betas are built or published, beyond the tag form.

## Anti-goals

- A Cargo version that sorts wrong (a SemVer pre-release such as `1.4.5-1.1`
  sorts below `1.4.5`).
- Two version sources that can drift apart unchecked.

## Constraints

- No new crates, no `Cargo.lock` change beyond the workspace's own version
  entries, no `cargo update`.
- MSI: major ≤ 255, minor ≤ 255, build ≤ 65535, fourth field ≤ 65535 and
  ignored by upgrade detection.
- GHCR tags: no `+`; at most 128 characters.
- Signed commits; frozen files stay untouched.

## Approaches

1. **Display version in metadata, technical versions derived (chosen).**
   `[workspace.metadata.airscout] version = "1.4.5.1.001"`; the Cargo
   version is derived and checked. One source, every format gets a number it
   accepts.
2. Cargo pre-release (`1.4.5-1.1`): rejected, sorts below `1.4.5`.
3. Cargo `1.4.5` and the port counter only in tags: rejected, cannot tell
   port releases on the same upstream base apart and cannot carry `U4`.

## Design

### Source and derivation

- `Cargo.toml` `[workspace.metadata.airscout] version = "U1.U2.U3.U4.PPP"`.
- Cargo workspace version = `U1.U2.(U3·1 000 000 + U4·1000 + PPP)`;
  for 1.4.5.1.001 that is `1.4.5001001`. Bounds: U4 ≤ 999, PPP 1–999.
- A test (Rust) and `check-tag.sh` verify that the Cargo version is the
  derivation of the display version.

### Where each number goes

| Place | Version |
|-------|---------|
| Git tag, release title, artefact file names | `v1.4.5.1.001` / `1.4.5.1.001` |
| `airscout --version`, Info page, wizard, feed settings, User-Agent (`as-net`) | `1.4.5.1.001` |
| Web API `/version.json` | `1.4.5.1.001` |
| MSI `ProductVersion` | `U1.U2.U3.(U4·1000 + PPP)` → `1.4.5.1001` |
| macOS `CFBundleShortVersionString` / `CFBundleVersion` | `1.4.5` / `1.4.5001001` |
| deb, rpm, AUR `pkgver`, Flatpak metainfo, Homebrew, AppImage | `1.4.5.1.001` |
| GHCR image tag / precedence check | `1.4.5.1.001` / derived SemVer |

Rust code gets the display version through the existing `build.rs` files
(reading the workspace `Cargo.toml` metadata) as a compile-time env var, in
place of `CARGO_PKG_VERSION`.

### Tags

- Stable: `vU1.U2.U3.U4.PPP`.
- Beta: `beta-vU1.U2.U3.U4.PPP-<suffix>`; alpha likewise.
- The tag's version must equal the display version.

## Left to the builder

- Exact env var name and how the `build.rs` files share the parsing code.
- How packaging scripts read the display version (shared helper vs. per
  script), as long as there is one parser per language and tests cover it.
- Test fixtures that hard-code `0.1.0` move to the new scheme.

## Rollout

1. Implement and pass all gates.
2. Owner-approved beta tag `beta-v1.4.5.1.001-1` as a dry run.
3. Owner-approved stable tag `v1.4.5.1.001`.
