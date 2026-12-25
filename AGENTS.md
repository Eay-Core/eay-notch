# eay-notch Engineering Rules

## Architecture

```text
src/
├── main.rs            # Binary entrypoint + integration tests (<= 120 LOC)
├── app.rs             # Notch state, Tab, Msg, update()
├── app/
│   ├── actions.rs     # ActionsMsg: workflow runs on GitHub, signing in, repositories
│   ├── agents.rs      # AgentsMsg: runs, approvals, questions
│   ├── ask.rs         # AskMsg: tasks, the answer as it is written, agent and project
│   ├── closed.rs      # ClosedMsg: the clock of the closed notch, news, what takes turns there
│   ├── gateway.rs     # GatewayMsg: install, start and update the gateway, open at login
│   ├── island.rs      # Springs, glass, open/close on hover and file drag
│   ├── music.rs       # MusicMsg: the song, its cover and lyrics, position between two looks
│   ├── prefs.rs       # PrefsMsg, pages, opening and closing the settings window
│   ├── shelf.rs       # ShelfMsg: dropped files, clipboard history, sharing
│   ├── timer.rs       # TimerMsg
│   ├── tools.rs       # ToolMsg: quick actions, clipboard helpers, note, load
│   ├── update.rs      # UpdateMsg: looks for new versions, says so once, starts the update
│   └── usage.rs       # UsageMsg: range and data of the Usage tab, subscription limits
├── core/              # Pure domain, gateway HTTP/SSE client, persistent prefs
│   ├── actions.rs     # Workflow runs in the answers of GitHub, names of repositories
│   ├── ask.rs         # One task: sends it, reads the answer stream, can hang up
│   ├── brand.rs       # Name, logo and colour of a provider, from assets/providers
│   ├── cover.rs       # Cover of a song, the backdrop and the colour taken from it
│   ├── focus.rs       # Minutes of focus per day, saved in focus.json
│   ├── gateway.rs
│   ├── json.rs        # Formats JSON without changing its values
│   ├── limits.rs      # What is left of each subscription account
│   ├── look.rs        # Glass presets, layout, material, darkness, tint, edge light
│   ├── music.rs       # Song, lyrics, reading LRC and the answers of LRCLIB
│   ├── prefs.rs
│   ├── shelf.rs       # Clip, Shelf, thumbnails
│   ├── theme.rs       # Colour themes, accents, translucent colour tokens
│   ├── timer.rs       # Focus, breaks and rounds, counted from the system clock
│   ├── usage.rs       # Ranges, tokens and cost per day, provider, model and app
│   └── work.rs        # Which agents are at work, made from single requests
├── platform/          # Operating system integration
│   ├── mod.rs         # Sizes, shared types, picks macos/ or windows/
│   ├── github.rs      # Login (GitHub CLI or token), asking GitHub for workflow runs
│   ├── gateway.rs     # Finds, installs, starts, restarts and updates eay-gateway
│   ├── hotkey.rs      # Global shortcut
│   ├── music.rs       # When to look at the player, covers, asking LRCLIB
│   ├── update.rs      # Newest versions on GitHub, comparing versions
│   ├── macos/         # AppKit. windows/ has the same files with the same functions (Win32, WinRT)
│   │   ├── window.rs      # Fixed window, its shape and pointer area. macOS: native Liquid Glass
│   │   ├── tiles.rs       # One native glass view per block of the panel. Windows: nothing, eayui does it
│   │   ├── pasteboard.rs  # Watches, reads and writes the clipboard (text, files, images)
│   │   ├── ocr.rs         # Text in a part of the screen (Vision, or Windows OCR)
│   │   ├── player.rs      # What plays and its buttons (AppleScript, or the Windows media controls)
│   │   ├── share.rs       # AirDrop window, or the Windows share window
│   │   ├── installer.rs   # Replaces and restarts the notch: Homebrew, or the zip on Windows
│   │   ├── keychain.rs    # Secrets: login keychain, or the Windows Credential Manager
│   │   ├── layers.rs      # macOS only: frees what a closed window drew on
│   │   ├── login.rs       # Open at login (SMAppService, or the Run registry key)
│   │   └── system.rs      # Clock, battery, notify, quick actions, keep awake, load
│   └── windows/
└── ui/                # Pure rendering functions reading `&Notch` snapshots
    ├── mod.rs         # Island surface, header with tabs, panel
    ├── chart.rs       # Tokens per day, with a tooltip
    ├── closed.rs      # The closed notch: logos at work, news, the face
    ├── controls.rs    # Shared tile, card, pill, icon button, segments, field, group
    ├── actions.rs     # Workflow runs. Opens from Tools, the bar has no room for another tab
    ├── agents.rs
    ├── ask.rs
    ├── lyrics.rs      # Lyrics that scroll with the song
    ├── music.rs       # The song on its stage, and the closed notch while it plays
    ├── settings.rs    # The settings window
    ├── shelf.rs
    ├── timer.rs
    ├── tools.rs
    ├── usage.rs
    └── shots.rs       # Test that draws the panel to target/shots
```

## Hard Rules

1. **LOC Limit:** Every `.rs` file must stay **<= 450 lines** (hard ceiling **600 lines**, matching `eayui`). Split any growing tab, coordinator, or integration into its own module before crossing the limit.
2. **Layer Boundaries:**
   - `ui/` is **read-only view code**: never call `Command`, `ureq`, or `std::fs` inside `ui/`.
   - `platform/` owns all AppKit (`objc2-*`), Win32 (`windows`) and OS subprocess calls. No `cfg(windows)` or `cfg(target_os)` outside it, except for defaults in `core/prefs.rs` and the attribute in `main.rs`.
   - `platform/macos` and `platform/windows` offer the same functions. Change both, and ask for a capability (`has_glass()`, `has_notch()`) instead of the system.
   - `core/` owns networking (`gateway.rs`, `ask.rs`) and persistence (`prefs.rs`); it must never import `ui/` or `platform/`.
   - `app.rs` routes `Msg` and dispatches blocking work onto background threads with `eayui_core::spawn`.
3. **Zero Blocking on UI Thread:** Run HTTP requests, `pmset`, clipboard access, file writes, and timers off the main thread and report results back via `Msg`.
4. **Adding a New Feature Tab:**
   - Add one file `src/ui/<feature>.rs` exposing `pub fn view(app: &Notch, arena: &mut UiArena, t: &EayTheme) -> NodeId`.
   - Register the variant in `Tab` inside `src/app.rs` and match it in `src/ui/mod.rs`.
   - Put any OS/network helpers in `src/platform/` or `src/core/`, not inside the UI file.
5. **Rust Edition 2024:** Avoid reserved keywords like `gen` as identifiers.

## Island and Glass

- The window has a fixed size and never resizes. `Notch::step_island` springs the shape inside it every frame; animate that, not the `NSWindow`.
- Glass is Apple's `NSGlassEffectView` behind eayui's transparent surface (macOS 26+; older versions get a solid panel). On Windows eayui blurs the desktop instead, see below. Do not use eayui's `liquid_glass`, `GlassPanel` or `.glass(true)` here: they can only refract this window's own pixels, which are empty.
- Two layouts. Panel is one sheet of glass (`window.rs`). Tiles gives every block its own glass like Control Center (`tiles.rs`), with nothing behind them.
- Put every block of a tab on `controls::card` or `controls::tile`. In the Tiles layout anything else floats on the bare desktop and cannot be read.
- Tiles get their place from `track_bounds`, one frame after the content. `step_tiles` asks for that extra frame; keep it.
- Text must keep 4.5:1 on a white desktop with the default look. Raise `darkness` rather than the text size.
- Use the translucent theme tokens (`surface`, `elevated`, `hover`) for fills, and no glass on glass.
- `theme.colors.canvas` must stay transparent black. Any other colour paints over the glass.
- Only pinning and unfinished writing keep the panel open. An agent that works or waits does not: the closed notch says so. Open the panel for news with `open_for_news`, never with `set_expanded` alone.
- Panel height follows the content. A tab returns its content at natural height and must not add its own scroll area.
- `hide_from_dock` must run before the window exists, or the notch is missing over full-screen apps.

## Closed Notch

- `Notch::step_closed` is its only clock. It beats every 50 ms while something turns on screen, and otherwise sleeps until the next blink or change (`next_change`). Take every movement from `closed.time`, never from `loop_phase` or an endless spring.
- The face is on screen all day, so it moves in a few pictures (`FACE`), without springs. Idle takes about 2% of a core with it and 1% without, an agent at work about 4%. Measure for more than ten seconds: the first ones after the start are much higher.
- The wings beside the camera housing are narrow. A test in `ui/closed.rs` measures them with the longest content.
- `works` is for showing: one entry per agent, across the requests it sends one after the other. `runs` are the single requests that are not answered yet; the updater uses them.
- An answer that ends with a tool call is not the end: the app runs the tool and goes on. Only an answer that ends with text, and no request in the next four seconds, is "done" (`core/work.rs`).
- Events name the provider by its alias. Providers with an API key are looked up in `/gateway/providers`, subscriptions in the table in `Gateway::provider_ids`.
- Never put a prompt or an answer into a notification.

## Settings Window

- wgpu 27 never frees the layer of a closed window. `platform/macos/layers.rs` adds the missing call; without it every visit to the settings costs 17 MB. A test fails when wgpu changes, because then the file has to go.
- An ordinary eayui window, drawn by `view_for_window`. `settings::sheet` is one sheet of glass over the whole window with the look of the notch, made by eayui's `system_glass` on both systems. On it use the own `section`, not `controls::card` or `tile`, whose glass belongs to the notch window.
- macOS: the content goes up to the top edge below the title bar, so keep `window::TITLE_BAR` free of controls.
- eayui calls `on_frame` for every window without saying which. `is_settings_frame` tells them apart by width; without it the island follows the frames of the settings window. Keep `SETTINGS_SIZE` and `CANVAS` different.
- `platform::window::window()` is always the notch. Never use the first or the key window of the app.
- The test harness only looks into the main window. `ui::alone` shows the settings in one.

## Music

- Off by default, and lyrics are a second switch. Lyrics send the title, artist and length of the song to LRCLIB and nothing else; say so wherever they can be turned on.
- macOS: never ask a player that is not running, because AppleScript would start it. Players announce changes. Looking without news stays rare (`PAUSE_FAST`, `PAUSE_SLOW`), because an `osascript` call costs about 0.15 s of processor time.
- AppleScript writes decimals with the comma of the user's language. Ask for whole milliseconds.
- With `Backdrop::Colours` the stage is dark in every theme, so its text is white. With `Backdrop::Theme` it is a tile like in the other tabs. Take text colours from `music::ink` and `music::faint`, which know both. `core/cover.rs` keeps the backdrop dark enough for white text at 60%.
- The light and the bars move in steps (`STEP`, and `SMOOTH_STEP` while a record turns or words are sung on screen), not with `loop_phase` or a spring: that would draw every frame of the screen and take about 12% of a processor core all day, instead of 1%.
- `VinylRecord` and `CassetteTape` ask for 60 frames a second, and a tone arm that follows the song exactly for 120. `music::cover` drops that request while the song plays, and `Music::groove` moves the arm in steps. Without either an open tab takes 17% of a core instead of 4%.
- `LyricsView` lays out every line of the song in each frame, also those out of sight. Lyrics cost twice as much as the record.
- Everything that is loaded for a song carries its id, and is dropped if another song plays by then.

## GitHub

- Ask GitHub only while the Actions tab is on screen. One look takes a request for each repository, and the user shares 5,000 an hour with their other tools.
- A token goes to `curl` and `security` through stdin, never as an argument, and never into a log, a message or `prefs.json`.
- The login of the GitHub CLI comes first. The token in the keychain is for computers without it.

## Usage

- The gateway needs about 0.4 s to add up everything (140 days of data), and several seconds while the computer is busy, which is often when agents work (Eay-Core/eay-core#136). `UsageTab::data` keeps the answer of each range, and the tab shows `chart::waiting` and `bone` until the first one is there. Never show the numbers of another range meanwhile.

## Provider Logos

- `assets/providers/<provider id>.png`, 64 × 64. `build.rs` puts every file there into the app; the colour comes from the logo itself. Add an id to `known` in `core/brand.rs` only if its name or file differs.
- A logo must be visible on a dark panel: give black marks a white background.

## Subscription Limits

- The gateway asks the providers' own usage pages for them. Load them only while the Usage tab is visible, and never poll in the background.
- Never show the email address or label of an account: the notch is on screen during calls and recordings.

## Updates

- The app asks GitHub for the newest versions at the start and every six hours, and sends nothing about the user. It never installs anything without a click.
- An update restarts the gateway or the notch, so its button is off while an agent or an answer is running. Say why next to it: a grey button alone looks broken.
- A release is on GitHub some minutes before Homebrew has it. Say so instead of "up to date".
- `elevated`, `surface` and `hover` are white with a low alpha. For something that must cover what is below, such as a tooltip, take the opaque theme colour.

## Windows

- eayui draws the glass (`EAYUI_GLASS`): `controls::over_glass` marks a node with `system_glass`, which blurs the desktop behind it on Windows 11. A blur alone does not darken a white desktop, so there is always a layer of at least 50% (Regular) or 35% (Clear), and `darkness` and `tint` go on top. The default look needs 70% for readable text on white.
- Windows 10, and a user who turned transparency effects off, get solid colours. Everything must be readable on them too.
- The window region in `window.rs` lets clicks around the island through. Without Direct3D 12 the window is opaque, and the region also hides that area, so draw no shadows or glow outside `Shape`.
- Start programs with `quiet_command`, or a console window flashes up.
- The `.exe` is not signed yet.

## Gateway

- One gateway per computer, shared by every eay app: use the one that answers, otherwise start it with `--idle-exit 30`, and never stop it on quit. Only an update the user asked for may restart it, and never one that belongs to another app. The rules are in eay-core's `docs/configuration.md`, "Sharing one gateway between apps".
- An open event stream does not count as use, and a stopping gateway waits for it to close. Keep the `/health` request in `Gateway::follow`: it keeps the gateway up while the notch uses it, and lets go when the gateway is stopping.

## Clipboard

- History stays in memory, pinned items too. Never write it to disk, log it, or send it anywhere without a click.
- Keep skipping the `org.nspasteboard` secret types; password managers rely on them.
- Windows: skip `ExcludeClipboardContentFromMonitorProcessing` and the `CanIncludeInClipboardHistory` format in the same way.
- Tests use `pasteboardWithUniqueName`, never the real clipboard. Windows has only one, so that test is ignored by default and runs in CI.

## Release

1. Set the version in `Cargo.toml`, run `cargo check` to update `Cargo.lock`, and add a `## [x.y.z]` section to `CHANGELOG.md`.
2. Merge to `main`, then push the tag `vx.y.z`.

`release.yml` waits for the CI run of that commit on `main`, builds for macOS (signed and notarized) and Windows meanwhile, publishes the GitHub release, and updates the cask in `nannndev/homebrew-tap`. A tag with a hyphen (`v0.2.0-rc.1`) becomes a prerelease and leaves the cask alone. Run the workflow by hand to get a signed build without publishing.

## Verification

A pull request runs CI on Windows only, because macOS runners are often busy. Run the commands below on a Mac before you push; `main` runs both.

Run before finishing any change:

```sh
wc -l src/*.rs src/*/*.rs src/*/*/*.rs
cargo test
cargo clippy --all-targets -- -D warnings
cargo test shots -- --ignored   # then look at target/shots; SHOTS=timer,shelf draws only those
cargo build --release
```

From a Mac, `cargo clippy --target x86_64-pc-windows-msvc --all-targets -- -D warnings` checks the Windows code without linking it. The Windows job in `ci.yml` runs it for real and keeps pictures of the panel and of the screen as the artifact `windows-pictures`.
