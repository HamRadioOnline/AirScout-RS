# Port Version Scheme Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Replace the `0.1.0` version with the display version `1.4.5.1.001` (upstream base + port counter) everywhere, with a derived, monotonic technical version per format.

**Architecture:** One source, `[workspace.metadata.airscout] version` in the root `Cargo.toml`. Rust gets it via `build.rs` as `AIRSCOUT_VERSION`. Python packaging gets it from shared helpers in `packaging/release/collect.py`, and shell/PowerShell scripts use the same regex. Formats that only take three numbers get derived values (Cargo, MSI, macOS).

**Tech Stack:** Rust 2021 + `build.rs` (no new crates), Python 3 stdlib (`unittest`), bash, PowerShell, GitHub Actions.

**Spec:** `docs/superpowers/specs/2026-12-01-port-version-scheme-design.md`

## Global Constraints

- Display version: `U1.U2.U3.U4.PPP`. The first release is `1.4.5.1.001`.
  - `U1`–`U4` are decimal with no leading zeros. `U4` ≤ 999.
  - `PPP` is exactly three digits, 001–999.
- Display regex, used in every language:
  `(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]{0,2})\.(00[1-9]|0[1-9][0-9]|[1-9][0-9]{2})`
- Cargo workspace version = `U1.U2.(U3*1000000 + U4*1000 + PPP)`. For the first release that is `1.4.5001001`.
- MSI `ProductVersion` = `U1.U2.U3.(U4*1000 + PPP)`, which is `1.4.5.1001`.
  - Bounds: U1 ≤ 255, U2 ≤ 255, U3 ≤ 65535, `U4*1000+PPP` ≤ 65535.
  - Out of bounds: fail with a clear error.
- macOS: `CFBundleShortVersionString` = `U1.U2.U3` (`1.4.5`), `CFBundleVersion` = the Cargo version (`1.4.5001001`).
- Tags:
  - stable `v<display>`
  - beta `beta-v<display>-<suffix>`
  - alpha `alpha-v<display>-<suffix>`
  - The suffix rules stay as today.
- Everything a person reads shows the display version: file names, `--version`, Info page, wizard, feed settings, User-Agent, `/version.json`, deb/rpm/AUR/Flatpak/Homebrew/AppImage versions, GHCR tag.
- Env var name in Rust: `AIRSCOUT_VERSION`.
- No new crates, no `cargo update`. `Cargo.lock` may change only in the workspace members' own `version` lines.
- Frozen, never edit:
  - `crates/as-golden` golden files
  - `upstream_commit`
  - `docs/gui-reference/*.json` (except `*.allow.json`)
  - `crates/airscout/assets/TERMSANDCONDITIONS`
- Signed commits only: `SSH_AUTH_SOCK="$HOME/Library/Containers/com.bitwarden.desktop/Data/.bitwarden-ssh-agent.sock" git commit -S`. No amend.
- Tests use synthetic data only. No network.
- Gates, run with env `CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0`:
  - `cargo fmt --all --check`
  - `cargo clippy --workspace --all-targets --locked -- -D warnings`
  - `cargo test --workspace --locked`
  - `python3 -m unittest discover -s packaging/tests </dev/null`

## Review Focus

1. **Legacy GHCR annotation.** GHCR still carries `beta-v0.1.0-10` on the `beta` tag. A new beta must promote over it, not fail "cannot verify". Legacy 3-part annotations rank as `(X,Y,Z,0,0)`. Test: Task 5.
2. **Drift.** The metadata says `1.4.5.1.002` but the Cargo version is still `1.4.5001001`. The Rust build must fail with a message naming both, and `check-tag.sh` must fail too. Tests: Task 1, Task 2.
3. **Malformed display versions** are rejected in Rust, Python and bash alike: `1.4.5.1.000`, `1.4.5.1.01`, `1.4.5.01.001`, `1.4.5.1`, `1.4.5001001`. Tests: Task 1, Task 2.
4. **Upgrade from installed `0.1.0` builds.** Every new technical version must compare greater than the old one:
   - MSI `0.1.0` < `1.4.5.1001`
   - deb `0.1.0~beta.10` < `1.4.5.1.001~beta.1`
   - AUR `0.1.0` < `1.4.5.1.001`

   Tests: Task 3, Task 4.
5. **AUR `-git` `pkgver()`** must read the display version from the metadata, not the first `version = ` line (now `1.4.5001001`). Test: Task 4.

---

### Task 1: Version source and Rust consumers

**Files:**
- Modify: `Cargo.toml`. Add `[workspace.metadata.airscout] version = "1.4.5.1.001"` and set `[workspace.package] version = "1.4.5001001"`.
- Modify: `Cargo.lock`. Only the workspace members' version lines change, via `cargo metadata --format-version 1 >/dev/null`, never `cargo update`.
- Create: `packaging/release/version.rs`. This is the shared build helper, included with `#[path]` like `packaging/windows/embed-icon.rs`.
- Modify: `crates/airscout/build.rs` and `crates/airscout-planeserver/build.rs`.
- Create: `crates/as-net/build.rs`.
- Modify: replace `env!("CARGO_PKG_VERSION")` with `env!("AIRSCOUT_VERSION")` in:
  - `crates/airscout/src/main.rs:14`
  - `crates/airscout/src/ui/options/info.rs:94`
  - `crates/airscout/src/ui/dialogs/feed_settings.rs:48`
  - `crates/airscout/src/ui/dialogs/wizard/mod.rs:55`
  - `crates/airscout/src/web_api.rs:361`
  - `crates/as-net/src/lib.rs:55`
- Modify: `crates/airscout-planeserver/src/main.rs:17`. Change `#[command(version, about)]` to `#[command(version = env!("AIRSCOUT_VERSION"), about)]`.
- Test: `crates/airscout/tests/version_scheme.rs`. It includes the helper via `#[path = "../../../packaging/release/version.rs"] mod version;`.

**Interfaces:**
- Produces, in `packaging/release/version.rs`. No external crates; plain string parsing.
  - `pub fn parse_display(s: &str) -> Result<[u32; 5], String>`: enforces the display regex rules.
  - `pub fn cargo_version(display: &str) -> Result<String, String>`
  - `pub fn display_from_manifest(manifest: &str) -> Result<String, String>`: reads `version` inside the `[workspace.metadata.airscout]` table.
  - `pub fn emit(manifest_path: &Path)`: does the following, in order.
    1. Reads the file.
    2. Prints `cargo:rerun-if-changed=<path>`.
    3. Checks that `CARGO_PKG_VERSION == cargo_version(display)`. If not, panic with `workspace version {cargo} is not the Cargo form {expected} of display version {display}`.
    4. Prints `cargo:rustc-env=AIRSCOUT_VERSION=<display>`.
- Produces: the env var `AIRSCOUT_VERSION` in `airscout`, `airscout-planeserver` and `as-net`.

- [ ] **Step 1: Write the failing tests** in `crates/airscout/tests/version_scheme.rs`:
  - `cargo_form_of_the_first_release`: `cargo_version("1.4.5.1.001") == Ok("1.4.5001001")`.
  - `cargo_form_grows_with_every_release`: compare the parsed Cargo patch numbers, `1.4.5.1.999` < `1.4.5.2.001` < `1.4.6.0.001`.
  - `malformed_display_versions_are_rejected`: each of `1.4.5.1.000`, `1.4.5.1.01`, `1.4.5.01.001`, `1.4.5.1`, `1.4.5001001`, `1.4.5.1000.001` is `Err`.
  - `the_manifest_display_version_matches_the_workspace_version`: read `../../Cargo.toml`. Assert that `display_from_manifest` gives `1.4.5.1.001`, that its `cargo_version` equals `env!("CARGO_PKG_VERSION")`, and that `env!("AIRSCOUT_VERSION") == "1.4.5.1.001"`.
  - `the_manifest_table_is_found_not_the_package_version`: a synthetic manifest with `[workspace.package]\nversion = "9.9.9"` before `[workspace.metadata.airscout]\nversion = "1.4.5.1.002"` yields `1.4.5.1.002`. A manifest without the table is `Err`.
- [ ] **Step 2: Run the tests to verify they fail.**
  - Run: `cargo test -p airscout --test version_scheme --locked`
  - Expected: compile error, because `packaging/release/version.rs` is missing.
- [ ] **Step 3: Implement** the helper and the three `build.rs` files.
  - Each `build.rs` calls `version::emit(Path::new("../../Cargo.toml"))` in addition to its existing work.
  - Set the `Cargo.toml` versions, refresh the lock, and replace the consumers listed above.
- [ ] **Step 4: Run the tests to verify they pass.**
  - Run: `cargo test -p airscout --test version_scheme --locked`. Expected: 5 passed.
  - Then run all four gates. Expected: green. Update any Rust test that asserted `0.1.0` or `CARGO_PKG_VERSION` so it expects the display version.
- [ ] **Step 5: Check drift by hand.**
  - Temporarily set the metadata to `1.4.5.1.002` and run `cargo build -p as-net`.
  - Expected: build fails with the panic message from `emit`. Revert the change.
- [ ] **Step 6: Commit.** Message: `feat(version): display version 1.4.5.1.001 from workspace metadata`.

### Task 2: Tag check, staging and Python helpers

**Files:**
- Modify: `packaging/release/check-tag.sh`
  - New tag regexes built from the display regex.
  - Read the display version from `[workspace.metadata.airscout]`, then compare the tag's version to it.
  - Compute the Cargo form with bash arithmetic and compare it to `[workspace.package] version`.
  - The GHCR canonical check validates the display regex and the 128-character limit.
  - Output `version=<display>`.
- Modify: `packaging/release/stage.sh:45-46`. Read the display version, not the Cargo version. `stage.json` `version` = display.
- Modify: `packaging/release/collect.py`.
  - Make `tag_info` accept the new tag forms.
  - Add the helpers listed below.
- Modify: `packaging/release/publish.py` and `packaging/release/notes.py` only if they parse versions, and then through `collect.py`.
- Test: `packaging/tests/test_release.py` and `packaging/tests/test_stage.py`. Move `0.1.0` fixtures to `1.4.5.1.001` and the tags to `v1.4.5.1.001` / `beta-v1.4.5.1.001-1`.

**Interfaces:**
- Consumes: the Task 1 `Cargo.toml` layout.
- Produces, in `packaging/release/collect.py`:
  - `DISPLAY_VERSION = r"..."`: the regex from Global Constraints.
  - `display_parts(version: str) -> tuple[int, int, int, int, int]`: raises `ValueError` on a mismatch.
  - `cargo_version(version: str) -> str`
  - `msi_version(version: str) -> str`: raises `ValueError` out of MSI bounds.
  - `macos_versions(version: str) -> tuple[str, str]`: returns `(short, bundle)`.
  - `tag_info(tag) -> (version, channel)`: same return shape as today.
- Produces: `stage.json` and the `tag` work file carry `version=<display>`.

- [ ] **Step 1: Write the failing tests.**
  - `test_release.py`:
    - `test_display_helpers`:
      - `cargo_version("1.4.5.1.001") == "1.4.5001001"`
      - `msi_version("1.4.5.1.001") == "1.4.5.1001"`
      - `macos_versions("1.4.5.1.001") == ("1.4.5", "1.4.5001001")`
      - `msi_version("1.4.5.66.001")` raises `ValueError`
      - `display_parts` raises for every malformed value in Review Focus 3
    - `test_tag_info_accepts_display_tags`:
      - `v1.4.5.1.001` → `("1.4.5.1.001", "stable")`
      - `beta-v1.4.5.1.001-1` → `(…, "beta")`
      - `v0.1.0` and `v1.4.5.1` raise
  - `test_stage.py` (or wherever `check-tag.sh` is tested today): run `check-tag.sh` against a temp root copy whose `Cargo.toml` has:
    - matching metadata and Cargo version → passes and writes `version=1.4.5.1.001`
    - metadata `1.4.5.1.002` but Cargo `1.4.5001001` → exits 1 with a message containing `1.4.5001002`
    - tag `v1.4.5.1.002` against metadata `1.4.5.1.001` → exits 1
- [ ] **Step 2: Run the tests to verify they fail.**
  - Run: `python3 -m unittest discover -s packaging/tests -k display -k tag_info -k check_tag </dev/null`
  - Expected: FAIL or ERROR.
- [ ] **Step 3: Implement** the shell and Python changes listed under Files.
- [ ] **Step 4: Run the full Python gate.**
  - Run: `python3 -m unittest discover -s packaging/tests </dev/null`
  - Expected: green, except tests owned by Tasks 3–5. Each such test must be named in the commit body as moved to its task.
- [ ] **Step 5: Commit.** Message: `feat(release): tags and staging carry the display version`.

### Task 3: Windows and macOS technical versions

**Files:**
- Modify: `packaging/windows/build-msi.ps1:17-22` and `packaging/windows/build-zip.ps1:14`.
  - Tag regex from the display regex.
  - The MSI computes `ProductVersion` = `U1.U2.U3.(U4*1000+PPP)` and enforces the bounds, throwing `Version <display> does not fit an MSI ProductVersion`.
- Modify: `.github/workflows/release-windows.yml:143,333,341`. Tag regex and smoke fixture tags (`beta-v<display>-smoke`, `v<display>`).
- Modify: `packaging/macos/build-signed-dmg.sh:151,192-193`.
  - Stage regex = display regex.
  - `CFBundleShortVersionString` = `U1.U2.U3`.
  - `CFBundleVersion` = Cargo form.
- Test: `packaging/tests/test_macos.py`, plus the existing Windows packaging tests (`git grep -l build-msi packaging/tests`).

**Interfaces:**
- Consumes: the Task 2 `stage.json` `version` (display) and the `collect.py` helpers. Tests may call `msi_version` / `macos_versions` as the oracle.

- [ ] **Step 1: Write the failing tests.**
  - `test_macos.py`, `test_bundle_versions_from_display`: run the plist-version part of `build-signed-dmg.sh`, as existing tests already do, on a `1.4.5.1.001` stage. Assert `CFBundleShortVersionString == "1.4.5"` and `CFBundleVersion == "1.4.5001001"`.
  - Windows test, `test_msi_product_version`:
    - The script source maps `1.4.5.1.001` to `1.4.5.1001`. Follow the existing static or pwsh-based test style. If tests run pwsh only on Windows, assert the formula text and bounds message statically.
    - `1.4.5.66.001` is rejected.
- [ ] **Step 2: Run the tests to verify they fail.**
  - Run: `python3 -m unittest discover -s packaging/tests -k macos -k msi </dev/null`
  - Expected: FAIL.
- [ ] **Step 3: Implement** the changes listed under Files.
- [ ] **Step 4: Run the full Python gate.** Expected: green, except Task 4–5 tests.
- [ ] **Step 5: Commit.** Message: `feat(packaging): MSI and macOS versions derived from the display version`.

### Task 4: Linux packages, AppImage, Flatpak and AUR

**Files:**
- Modify: switch the stage regex to the display regex and keep `version` = display in:
  - `packaging/linux/package.sh:34-73`. deb `1.4.5.1.001~beta.<suffix>`; rpm and archlinux as today with the display base.
  - `packaging/appimage/build.sh`
  - `packaging/flatpak/stage.sh:100`
  - `packaging/container/build.sh:103`
- Modify: `.github/workflows/release-linux.yml`. Every 3-part regex becomes the display regex. The smoke tag is `beta-v<display>-smoke`.
- Modify: `packaging/aur/render.py:121`. The `-git` `pkgver()` reads `version` from the `[workspace.metadata.airscout]` table, for example with `awk` that enters on that header and exits at the next `[`.
- Modify: the checked-in `packaging/aur/*/PKGBUILD` and `.SRCINFO` files. Re-render them with the repo's existing render command, using version `1.4.5.1.001`.
- Modify: `packaging/homebrew/render.py` only if it validates a 3-part version.
- Test:
  - `packaging/tests/test_linux.py`
  - `packaging/tests/test_appimage.py`
  - `packaging/tests/test_aur.py`
  - `packaging/tests/test_hosted_contract.py`
  - `packaging/tests/test_container.py` (build part)

**Interfaces:**
- Consumes: the Task 2 `stage.json` / `tag` file with the display `version`.

- [ ] **Step 1: Write the failing tests.**
  - `test_linux.py`:
    - `test_deb_version_for_display_beta`: tag `beta-v1.4.5.1.001-1` produces deb version `1.4.5.1.001~beta.1`.
    - The stable tag produces `1.4.5.1.001`.
  - `test_aur.py`:
    - `test_git_pkgver_reads_metadata`: run the rendered `pkgver()` `BASE` line in bash against a temp `Cargo.toml` whose `[workspace.package]` version is `1.4.5001001` and whose metadata is `1.4.5.1.001`. Expect `BASE=1.4.5.1.001`.
    - `test_bin_and_source_pkgver`: render with tag `v1.4.5.1.001`. Expect `pkgver=1.4.5.1.001`.
  - Upgrade order: where `vercmp` or `dpkg` are on PATH, assert they rank `1.4.5.1.001` above `0.1.0`. Otherwise skip with a reason.
- [ ] **Step 2: Run the tests to verify they fail.**
  - Run: `python3 -m unittest discover -s packaging/tests -k linux -k aur -k appimage </dev/null`
  - Expected: FAIL.
- [ ] **Step 3: Implement** the changes listed under Files.
- [ ] **Step 4: Run the full Python gate.** Expected: green, except Task 5 tests.
- [ ] **Step 5: Commit.** Message: `feat(packaging): Linux, Flatpak and AUR carry the display version`.

### Task 5: GHCR publication and docs

**Files:**
- Modify: `packaging/container/publish.sh:78-95` and `:186-205`.
  - The `core` check uses the display regex, and so does the tag check `v<display>` / `beta-v<display>-<suffix>`.
  - `precedence()` parses new annotations as `(U1,U2,U3,U4,PPP)`.
  - **Remote** legacy annotations `X.Y.Z` / `beta-vX.Y.Z-<suffix>` rank as `(X,Y,Z,0,0)`.
  - A new annotation must be a display version.
- Modify: `.github/workflows/release.yml:3-7`. The tag comment shows `v<U1.U2.U3.U4.PPP>`.
- Modify: release and packaging docs that name the tag forms or `0.1.0`. Find them with `git grep -nE 'vX\.Y\.Z|0\.1\.0' -- docs packaging README* ':!docs/superpowers'`.
- Modify: `docs/gui-deviations.md`. Add a short entry: the version shows `1.4.5.1.001` (upstream `1.4.5.1` plus port counter).
- Test: `packaging/tests/test_container.py`

**Interfaces:**
- Consumes: Task 2 tag forms.

- [ ] **Step 1: Write the failing tests** in `test_container.py`:
  - `test_beta_promotes_over_legacy_annotation`: the remote `beta` annotation `beta-v0.1.0-10`, candidate `beta-v1.4.5.1.001-1` → `promote`.
  - `test_stable_display_tag`: version `1.4.5.1.001` with tag `v1.4.5.1.001` is accepted. Version `1.4.5001001` is rejected as invalid.
  - `test_older_display_beta_does_not_promote`: remote `beta-v1.4.5.1.002-1`, candidate `beta-v1.4.5.1.001-3` → `skip`.
- [ ] **Step 2: Run the tests to verify they fail.**
  - Run: `python3 -m unittest discover -s packaging/tests -k container </dev/null`
  - Expected: FAIL.
- [ ] **Step 3: Implement** `publish.sh` and the doc edits.
- [ ] **Step 4: Run all four gates.** Expected: all green, nothing excepted.
- [ ] **Step 5: Commit.** Message: `feat(container): GHCR tags and precedence for the display version`.
