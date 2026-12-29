# CLAUDE.md

FluffyFrame: a native (egui/eframe) Warframe companion app, a Rust port of the Electron app
[WFHelper](https://github.com/WFHelper/WFHelper). Binary name `fluffyframe`; the repo folder and
some env vars still carry the old `wfhelper-rust` name. User-facing overview and feature status
live in [README.md](README.md).

## Commands

```sh
cargo run --release                 # run the app
cargo build --release --locked      # what CI builds (Linux, Windows, macOS)
cargo test --workspace              # all tests (includes the locale-file check)
cargo run -p fluffyframe-core --example read_rewards   # OCR a saved reward-screen screenshot
cargo run -p fluffyframe-core --example runs [EE.log]  # print the log's runs with each timing's calculation
cargo run -p fluffyframe-core --example invigorations -- <player> [--week N|DATE] [--count N] [--last A,B,C | --rolled A,B,C] [--without A,B,...]  # predict Helminth invigorations
cargo run -p fluffyframe-core --example replay -- <EE.log> <target> [--speed N] [--from S] [--to S]  # replay a saved log for the app (FLUFFYFRAME_EE_LOG=<target>)
cargo run -p fluffyframe-overlay --example show        # overlay demo
cargo run -p fluffyframe-overlay --example capture     # game-window capture demo
```

The README mentions a `smoke` example; it does not exist in the tree.

Linux runtime: reading game memory needs `ptrace` (`setcap cap_sys_ptrace+ep` on the binary or
`kernel.yama.ptrace_scope=0`); without it, inventory comes from an imported file.

Env overrides (all read via `app_meta::env_var`, which accepts `FLUFFYFRAME_*` or legacy `WFHELPER_*`):
`FLUFFYFRAME_DATA_DIR`, `FLUFFYFRAME_EE_LOG`, `FLUFFYFRAME_DEBUG`, `FLUFFYFRAME_VIEW` (open a view on launch).
At build time, `FLUFFYFRAME_BUILD_VERSION` replaces Cargo.toml's version in `app_meta::APP_VERSION`
(the release workflow sets it from the tag).

## Workspace layout

| Crate | Path | Role |
|---|---|---|
| `fluffyframe` (app) | `src/` | egui UI, worker threads, hotkeys, overlay panels, i18n |
| `fluffyframe-core` | `crates/fluffyframe-core` | GUI-free services and config: game data, inventory, warframe.market, world state, EE.log, OCR |
| `fluffyframe-overlay` | `crates/fluffyframe-overlay` | Click-through in-game overlay (software-drawn with tiny-skia) and game-window capture; Windows, X11, Wayland, macOS backends |

The app and `fluffyframe-core` share `workspace.package.version` (core reports it as the
User-Agent version). Release bumps are a `chore: bump to X.Y.Z` commit editing root `Cargo.toml`.

The structure deliberately mirrors the original TS repo, and module doc comments name the
original file they replace (`//! ... (original: services/jsonCache.ts)`). Keep that convention
when adding a ported module.

## Architecture

- **`src/main.rs` / `src/app.rs`**: bootstrap and the app shell (`FluffyFrameApp`, implements `eframe::App`).
- **`src/ipc/`**: background workers replacing Electron's main process. The UI sends per-worker
  commands (`DataCmd`, `InventoryCmd`, `PriceCmd`, `MarketCmd`, `LogCmd`, `PresenceCmd`, `RewardCmd`)
  over crossbeam channels; workers reply with `ipc::Event` through an `Emitter`, which also wakes the
  egui context. `Backend` owns the senders, `Shared` holds state both sides read
  (`RwLock<Settings>`, the `ItemDb`, `PriceCache`). Heavy data travels as `Arc<...>`.
  New background work → a new `Event` variant and a command on the right worker, not a thread spawned from a view.
- **`src/stores/`**: `AppState`, the UI-side state, updated only by applying `Event`s.
- **`src/views/`**: one module per screen; `ViewName` enum + `ViewName::SIDEBAR` order and `id()`
  (the ids `FLUFFYFRAME_VIEW` accepts). Shared widgets in `src/components/`.
- **`src/relic_overlay.rs`, `src/riven_overlay.rs`**: build `fluffyframe_overlay::overlay::Panel`s for the
  relic reward screen and riven reroll. `Event::Notice` shows on the overlay if enabled, else as a desktop notification.
- **`src/hotkey.rs`**: global hotkeys — `global-hotkey` on Windows/X11/macOS, the XDG desktop portal
  (`ashpd`) on Wayland, with Hyprland-specific bind lookup.
- **`src/image_loader.rs`**: custom egui bytes loader for `http(s)://` item art, backed by the core's on-disk image cache.
- **`src/theme.rs`, `src/theme_presets.rs`**: color tokens, fonts, the 16 presets.
- **`src/memory.rs`**: glibc `mallopt` arena tuning and `malloc_trim` (Linux gnu only; the data worker trims once a minute). **`src/console.rs`**: Windows release console attach.
- **`src/graphics.rs`**: wgpu backend choice with one retry: Windows default then Vulkan, Linux Vulkan then GL (skipping
  GL's setup keeps Mesa's GL driver out of memory).

Core (`fluffyframe-core`):
- `config/`: `paths` (data dir, legacy-folder migration), `settings` (`Settings::load/save`),
  `constants` (timeouts, warframe.market endpoints and rate limit), `game_tables`, `app_meta`.
- `services/`: grouped in `services/mod.rs` (infrastructure, game data, inventory, derived views,
  relic reward OCR, warframe.market `wfm_*`, world, EE.log/trackers, desktop). Use the shared helpers:
  `http::client()` (one blocking reqwest client), `json_cache` (disk cache with max age),
  `atomic_file::write` (temp + rename) for anything persisted, `wfm_client::request` for every
  warframe.market call (it enforces the ~3 req/s gap and cooldown).
- EE.log: `ee_log_path` discovers the log (Steam/Proton, Heroic, Lutris, Bottles, Wine, Windows);
  `ee_log_monitor` parses it into `LogEvent`s; `proton_log` (non-Windows), `debug_output`
  (Windows) and `server_log` (a wf-api server's `/log`, with the server as inventory source and
  `Settings::wf_api_log` on: the macOS path) get lines sooner than EE.log's ~10 s batching.
- OCR (`ocr`, `relic_rewards`): ocrs/rten with ONNX models downloaded on first use and checked by SHA-256;
  engine is loaded only while reading a screen.

Game memory reading (auth token, inventory download) is `wf_api`: the [wf-api-rust](https://github.com/FluffyPunk/wf-api-rust)
library as a git dependency in the root `Cargo.toml` (package renamed to `wf-api`, default features off);
`Cargo.lock` pins the commit. Fix it upstream, push, then `cargo update -p wf-api-rust`. For local work on both, add
`[patch."https://github.com/FluffyPunk/wf-api-rust"] wf-api-rust = { path = "../wf-api-rust" }` (don't commit it).

Platform-specific code is gated with `cfg(target_os = "linux")` / `cfg(windows)` / `cfg(target_os = "macos")` in both
`Cargo.toml` and source; keep Linux (X11 and Wayland), Windows and macOS building. On macOS the game runs in Wine
(CrossOver, Whisky) and memory is read by a wf-api server in its bottle; AppKit calls in the overlay crate go through
`dispatch2::run_on_main`, since the overlay runs on its own thread. Without a Mac, type-check with
`cargo clippy --target aarch64-apple-darwin` and `CC_aarch64_apple_darwin`/`AR_aarch64_apple_darwin` pointing at stub
tools (only C build scripts need the macOS SDK, and `check` never links).

## i18n

English text in code is the key. Wrap display text with `tr`, `trf` (`{}` / `{0}` placeholders),
`trn` (plurals) or `tkey` (text that is also data). Every new string must be added to every file in
`assets/locales/` (13 languages), in the section of the view that shows it — the
`locale_files_match_the_code` test in `src/i18n.rs` fails on missing, unused or duplicated strings.
Core enum labels shown in the UI are registered in `src/core_text.rs`. Item names are translated at run time from DE's export in the
interface language (`public_export::load_names`, `ItemDb::translated_names`); world state text (nodes, sortie modifiers,
factions, shards, Nightwave acts, listed items) from WFCD's API
(api.warframestat.us, cached under `cache/wfcd-api/`; `services::wfcd_text`). The data worker merges both into one table: core values stay English, and views show game text with `tr_any`
(or `format::node` / `format::reward`). Details: [assets/locales/README.md](assets/locales/README.md).

## Assets

Everything under `assets/` is embedded at build time (`include_image!`/`include_bytes!` in
`src/assets.rs`, `include_str!` for locales). Fonts must be TTF/OTF (egui can't read WOFF2).
`build.rs` embeds the Windows icon only.

## Conventions

- Rust 2024 edition; long lines (~120+) are normal here; no rustfmt config.
- Doc comments explain *why* in plain prose; keep that style.
- Commits: conventional style with scopes, e.g. `feat(riven): ...`, `fix(back): ...`, `chore(gh): ...`
  (scopes in use: `riven`, `relic`, `inv`, `ui`, `app`, `back`, `world`, `settings`, `gh`).
- Releases: `.github/workflows/release.yml` (manual dispatch with a tag) builds Linux, Windows and macOS and
  packages `.deb`/`.rpm`/tarball from `[package.metadata.*]` in `Cargo.toml`; Arch PKGBUILD in `packaging/arch/`;
  a universal `FluffyFrame.app` in a `.dmg`, made by `packaging/macos/bundle.sh` (from `packaging/macos/Info.plist`;
  on a Mac, `packaging/macos/bundle.sh target/release/fluffyframe` makes one locally).
