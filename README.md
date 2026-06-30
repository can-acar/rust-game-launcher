# wgh — Windows Game Helper

Run Windows games on **macOS Apple Silicon** by orchestrating mature, freely
distributable engines (Wine + DXVK/DXMT + MoltenVK). `wgh` does not reimplement a
translation layer — it manages **bottles** (Wine prefixes), **runners**, **backends**
and **sync modes**, tunes Apple Silicon GPU memory, and launches games with the right
environment.

## Layout

- `core/` — `wgh-core`: all orchestration logic, UI-agnostic and unit-tested.
- `setup/` — `wgh-setup`: Homebrew + GitHub download/extract for Wine, DXVK and DXMT.
- `cli/` — `wgh`: a thin clap front-end over `wgh-core`.
- `gui/` — `wgh-gui`: a native egui/eframe desktop app over the same `wgh-core`.

## Engines

| Layer   | Default (distributable)     | Optional (you download)      |
|---------|-----------------------------|------------------------------|
| Runner  | Wine / Wine-staging         | Apple GPTK (Wine + D3DMetal) |
| Backend | DXVK, DXMT                  | D3DMetal (GPTK only)         |

Apple's GPTK / D3DMetal cannot be redistributed, so it is wired in as a user-provided
runner (`--runner gptk --runner-path <dir>`), never bundled.

## Quick start

```sh
cargo build --release

# Check your environment
wgh doctor

# Create a bottle (Wine + DXVK by default)
wgh bottle create mygame

# Initialize the Wine prefix (runs wineboot)
wgh bottle init mygame

# Install DXVK DLLs into the bottle (from an extracted DXVK x64 folder)
wgh bottle install-dxvk mygame --from /path/to/dxvk/x64

# Install a game from its installer
wgh install mygame /path/to/setup.exe

# Or import an already-installed game folder
wgh import mygame /path/to/GameFolder

# Or use Steam
wgh steam install mygame /path/to/SteamSetup.exe
wgh steam launch mygame --hud

# Run any exe directly (game args after --)
wgh run mygame "drive_c/Games/Game/game.exe" --hud --gpu-limit 20480 -- -windowed

# Save and replay a profile
wgh profile add witcher3 --bottle mygame --exe "<path>/witcher3.exe" --hud --gpu-limit 20480
wgh profile run witcher3
```

## Automatic setup

`wgh-setup` installs the open chain for you (GPTK stays manual due to Apple's license):

```sh
# Install Wine via Homebrew (default cask: wine-stable)
wgh setup wine

# Download + install DXVK / DXMT DLLs from GitHub into a bottle
wgh setup dxvk mygame
wgh setup dxmt mygame

# Do all three for a bottle at once
wgh setup all mygame
```

In the GUI, "Install Wine (Homebrew)" sits at the top of the Bottles tab, and each
bottle row has **DXVK** / **DXMT** buttons that download and install on a background
thread.

## Performance

Each bottle has a **sync mode** controlling how Wine handles synchronization
primitives — the main "kernel-equivalent" bottleneck on macOS (the `wineserver`
round-trip), not the Windows kernel itself:

- `auto` (default) — inherit the Wine build's default.
- `msync` — Mach-semaphore fast sync that bypasses `wineserver` round-trips. Needs a
  CrossOver/GPTK-based Wine build. Often the biggest CPU-side win for sync-heavy games.
- `server` — classic `wineserver` sync (most compatible, slowest).

```sh
wgh bottle create mygame --sync msync
wgh run mygame game.exe --sync msync      # per-run override
```

Verify gains empirically: enable the Metal HUD (`--hud`) and compare FPS before/after,
and pair the sync mode with the right graphics backend (DXMT/D3DMetal).

## GUI

A native desktop app (egui) reuses the same `wgh-core`:

```sh
cargo run -p wgh-gui
```

Tabs: **Doctor** (environment checks), **Bottles** (create/list/remove, prefix init,
DXVK/DXMT install, quick-run an `.exe`), **Profiles** (add/list/run/remove). Games and
downloads run on a background thread, so the window stays responsive.

## Test

```sh
cargo test
```

## Building & distribution

```sh
cargo build --release --workspace

# Bundle the GUI into a macOS .app (writes "dist/Windows Game Helper.app")
bash scripts/bundle-app.sh
```

CI (`.github/workflows/ci.yml`) runs `cargo fmt --check`, `cargo clippy -D warnings`
and `cargo test` on an Apple Silicon runner. Pushing a `vX.Y.Z` tag triggers
`release.yml`, which builds release binaries, tars them as
`wgh-<tag>-macos-aarch64.tar.gz`, and attaches them (plus a `.sha256`) to a GitHub
release.

### Signing & notarization (Developer ID)

Requires the **paid** Apple Developer Program — free accounts cannot create Developer ID
certificates. Find your identity / Team ID:

```sh
security find-identity -v -p codesigning
```

One-time: store notarization credentials in your keychain (app-specific password from
appleid.apple.com):

```sh
xcrun notarytool store-credentials wgh-notary \
  --apple-id you@example.com --team-id TEAMID --password <app-specific-password>
```

Then bundle, sign + notarize, and verify:

```sh
bash scripts/bundle-app.sh
WGH_SIGN_IDENTITY="Developer ID Application: YOUR NAME (TEAMID)" \
  bash scripts/sign-notarize.sh
bash scripts/verify-signature.sh
```

`sign-notarize.sh` signs the `.app` with the hardened runtime, packages a `.dmg`,
submits it to Apple's notary service and staples the ticket. `verify-signature.sh`
checks `codesign --verify`, Gatekeeper acceptance via `spctl --assess` (expect
`source=Notarized Developer ID`) and that the ticket is stapled. No secrets live in the
repo — the password stays in the keychain under the `wgh-notary` profile.

### Homebrew tap

`Formula/wgh.rb` is a template — after a release, fill in the real `url`/`sha256`, push
it to a `homebrew-wgh` tap repo, then: `brew install <you>/wgh/wgh`.

## Notes & limits

- `--gpu-limit <MB>` sets `iogpu.wired_limit_mb` via `sudo sysctl` and resets on reboot.
- Kernel-level anti-cheat (competitive multiplayer) generally does not work under Wine/GPTK.
- Per-game runner/backend/sync overrides exist because no single engine is best for every game.
