# FluffyFrame

FluffyFrame is a Rust port of [WFHelper](https://github.com/WFHelper/WFHelper), the unofficial
Warframe companion app. It is a native egui app with no Electron and no Node.

## Comparison

| Stats | AlecaFrame | WFHelper | FluffyFrame |
|---|---|---|---|
| System availability | Windows only | Windows and Linux AppImage | Windows, Linux and macOS Binary |
| Code solution | Proprietary Overwolf plugin | Open-source Electron App | Open-source Rust Binary |
| RAM usage | Idk, but consider that it also uses Overwolf itself | 400MB-1GB | 100-200MB(current release) |
| Features | Relic and Riven Overlays | Same, but lacking language support | Reroll analyzer(API level, no language dependency), relic reward OCR overlay, invgoration forecast, 1999 calendar, vendor tracker, loadout sharing via Underframe etc. |

## Run

There are portable binaries on [releases](https://github.com/FluffyPunk/FluffyFrame/releases). Just download and open.

On Linux there are also packages with a menu entry and icon: a `.deb` (Debian, Ubuntu), an `.rpm` (Fedora), a `.pkg.tar.zst` (Arch, CachyOS: `sudo pacman -U fluffyframe-*.pkg.tar.zst`), and a tarball laid out like `~/.local`:

```sh
tar -xzf fluffyframe-*-linux-x86_64.tar.gz --strip-components=1 -C ~/.local
```

The Arch package is signed, so it can also be installed straight from its release link once you trust the signing key:

```sh
curl -LO https://github.com/FluffyPunk/FluffyFrame/releases/latest/download/fluffyframe.asc
sudo pacman-key --add fluffyframe.asc
sudo pacman-key --lsign-key "$(gpg --show-keys --with-colons fluffyframe.asc | awk -F: '/^fpr/ {print $10; exit}')"
sudo pacman -U https://github.com/FluffyPunk/FluffyFrame/releases/download/vX.Y.Z/fluffyframe-X.Y.Z-1-x86_64.pkg.tar.zst
```

```sh
cargo run --release
```

On Linux, reading the game's memory is blocked by Yama `ptrace_scope` on most
distributions. To allow it, do one of these:

```sh
sudo setcap cap_sys_ptrace+ep target/release/fluffyframe   # per binary
sudo sysctl kernel.yama.ptrace_scope=0                     # until reboot
```

If you can't allow it, import an `inventory.json` or an AlecaFrame `lastData.dat`
in Settings instead.

On macOS, the release has a `.dmg` with `FluffyFrame.app` (Apple silicon and Intel) for
Warframe running in CrossOver or Whisky: drag it to Applications. It isn't notarized: open
it the first time with right-click → Open, or `xattr -dr com.apple.quarantine FluffyFrame.app`. The game's
memory is read by a [wf-api](https://github.com/FluffyPunk/wf-api-rust) server
running in the game's bottle (Settings → Inventory source → "Read from a wf-api server").
The relic reward reader needs Screen Recording access (System Settings → Privacy &
Security → Screen Recording); macOS asks the first time a reward screen is read.
To build the app yourself: `cargo build --release && packaging/macos/bundle.sh target/release/fluffyframe`
(it lands in `target/macos/FluffyFrame.app`).

Environment overrides (the pre-rename `WFHELPER_*` names still work):

| Variable | Purpose |
|---|---|
| `FLUFFYFRAME_DATA_DIR` | Data folder (settings, snapshot, caches). Defaults to the platform data dir; a pre-rename `wfhelper-rust` folder there is moved over on first launch. |
| `FLUFFYFRAME_EE_LOG` | EE.log path, overriding discovery. |
| `FLUFFYFRAME_DEBUG` | Debug logging. |
| `FLUFFYFRAME_VIEW` | Opens a specific view on launch (`inventory`, `relics`, …), handy for screenshots. |

## Layout

The structure follows the original repository:

| Original | Here |
|---|---|
| `main.ts` (Electron bootstrap) | `src/main.rs`, `src/app.rs` |
| `ipc/*` + main process | `src/ipc/`: worker threads (data, inventory, prices, market, EE.log router) |
| `src/views/*.svelte` | `src/views/*.rs` |
| `src/components/*` | `src/components/` |
| `src/stores/*` | `src/stores/` |
| `src/styles/tokens.css`, `src/lib/theme/*` | `src/theme.rs` (same color tokens, Rajdhani/Barlow fonts) |
| `src/lib/assetUrls.ts`, `assets/` | `src/assets.rs`, `assets/` (embedded at build time) |
| `config/*` | `crates/fluffyframe-core/src/config/` |
| `services/*` | `crates/fluffyframe-core/src/services/` (each file names the TS file it replaces) |
| warframe-api-helper download + `gameMemory*.ts` | [wf-api-rust](https://github.com/FluffyPunk/wf-api-rust) as a git dependency (`wf_api`) |

wf-api-rust's library returns typed errors in place of the CLI's exit codes; it is
used with default features off, which leaves out the CLI-only dependencies.

### Data sources

- DE public export (`content.warframe.com/PublicExport`): items, recipes, relics,
  nodes and icons, cached per manifest hash.
- DE world state (`api.warframe.com/cdn/worldState.php`), parsed locally.
- warframe.market v1/v2: catalog, 48h closed-volume average prices, order books,
  your orders, and riven auctions. Requests are rate-limited to about 3 per second.
- browse.wf `arbys.txt` for the arbitration schedule, and its oracle's job manifests, from which the
  Zariman, Cavia and Hex bounties are worked out locally with the world state's seed. Fornax's manifests come
  from calamity-inc's `warframe-packages-bin-data`.
- drops.warframestat.us for drop locations, and DE's [drop tables](https://www.warframe.com/droptables) for Fornax bounty rewards.

## Assets

`assets/` holds the original's icons, planet and relic art (from the MIT-licensed
WFHelper repo; game art belongs to Digital Extremes) and the Rajdhani and Barlow
fonts (SIL OFL, licenses in `assets/fonts/`), converted from WOFF2 to TTF because
egui reads TTF/OTF only. The Rajdhani files have the original's `.03em` letter
spacing built into their advance widths, since egui has no global letter spacing. Everything is embedded in the binary.

## Feature status

Ported:

- **Dashboard**: widget cards for cycles, fissures, Baro, wallet, est. value,
  foundry, trades and the current arbitration

- **Inventory**: card grid or rows, category tabs, include chips, value
  estimate, full sets, the Market Listings side panel (best WTS/WTB/spread,
  rank view, sort, Post WTS/WTB, whisper/profile per order), bulk sell
  
- **Item detail modal** from any view: tags (Prime, Vaulted, Mastered, Parent
  owned), "Part of" navigation with back stack, colored components list with a
  side panel per component, drops, relics, crafting tree
  
- **Relic Planner**: cards with owned-reward highlighting, and a detail modal
  with refinement tabs and Solo/2P/3P/4P expected value (feature diff: proper name sorting, WIP)

- **Foundry** (filters, cards open the item modal), **Mastery** (roadmap,
  detailed breakdown, collection grid), **Stats**, **Syndicates**, **Market**,
  **Wiki / Drop Data**, **Settings**, **Setup** wizard
  
- **Rivens**: fully implemented Riven gallery: rolls, stats, grading, market comparison and listing. Also implemented API-level reroll analyzer.
> [!NOTE]
> For those, who kinda know and who doesn't at all - Original project(WFHelper) uses OCR for reading stats from both sides of reroll to compare. Pros: time, cons: accuracy. I(using Claude ofc) found a spot in inventory API response, when reroll is pending. Pros: 100% accuracy, cons: needs to read debug log to make it instant(which is kinda same for original)

- **Relic rewards overlay**: when the log says the reward screen is up, your own card comes straight from the log and the others are read off the screen (OCR, pure Rust, its ~12 MB models download once), matched only against the rewards of the squad's relics, which the log also names. Shows each card's price and ducats and stars the best one. The OCR engine is loaded only while a screen is read. Cards are read in every game language but Thai, matched against warframe.market's names in the game's language: Latin-script ones with ocrs's own model, Russian and Ukrainian, Korean, and Chinese and Japanese with PaddleOCR's models (8–17 MB, only the one the game's language needs is downloaded); in Thai only your own card shows. Linux: the game must run through XWayland (Proton's default). macOS: needs Screen Recording access.
 
- **World**: revamped dashboard about all the general stats: planet cycles, reset timers, invasion, alerts, Circuit etc.
Unique solutions: invirogations forecast(same as browse.wf)

- **Spoiler covers** (new): features the inventory shows as not unlocked yet (Steel Path, rivens, Archon Hunts,
  open worlds, Duviri…) are covered with what it takes to unlock them, per the Warframe wiki. Settings → Appearance → Spoilers turns it off.

- **Background mode** (new, off by default; in the Setup wizard and Settings → General → Startup): closing the
  window leaves the app in the system tray, where hotkeys, the overlay and notifications keep working; the tray
  icon's click shows the window, its menu quits. Linux: needs a StatusNotifierItem tray (KDE, waybar…; GNOME with
  the AppIndicator extension).

- All 16 theme presets from the original, plus corner style

- EE.log tailing (Steam/Proton, Heroic, Lutris, Bottles, Wine, CrossOver, Whisky, Windows) for
  logins, whispers and trades, with desktop notifications for whispers, trades,
  favorite arbitrations and fissure rules

WIP:

- Market Analytics and Missions/Enemies views
- the custom theme builder and custom CSS
- dashboard layout editing and pop-out widgets
- Mastery "Planned"/"Codex"/"Incarnon" tabs

## Tests

```sh
cargo test --workspace
cargo run -p fluffyframe-core --example smoke   # live check against the real endpoints
```

# Credits

- [WFHelper](https://github.com/WFHelper/WFHelper) - used as a starting base for the project
- [calamity-inc](https://github.com/calamity-inc) - most unofficial data. Invigorations forecast and Zariman/Cavia/Hex bounties were ported from their [oracle](https://github.com/calamity-inc/wf.browse.oracle/tree/senpai)
- [warframe.market](https://warframe.market) - direct market integration. Everybody uses, everybody owes them
- [DE's Public export](https://content.warframe.com/PublicExport/index_en.txt.lzma), [world state](https://api.warframe.com/cdn/worldState.php) - official info
- all the other guys who are included in OG project and known in community

# Disclaimer

Project is not affiliated with Digital Extremes. Warframe and all its assets are property of Digital Extremes Ltd.

# License

Code is under the [MIT License](LICENSE). That covers the code only: the fonts in `assets/fonts/` are under the SIL OFL (license files alongside them), and game art is Digital Extremes' (see the disclaimer above).
