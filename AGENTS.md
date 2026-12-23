# eay-notch Engineering Rules

## Architecture

```text
src/
├── main.rs            # Binary entrypoint + integration tests (<= 120 LOC)
├── app.rs             # Notch state, Tab, Msg, update()
├── app/
│   ├── island.rs      # Springs, glass, open/close on hover and file drag
│   ├── gateway.rs     # GatewayMsg: start and update the gateway, open at login
│   └── shelf.rs       # ShelfMsg: dropped files, clipboard history, AirDrop
├── core/              # Pure domain, gateway HTTP/SSE client, persistent prefs
│   ├── gateway.rs
│   ├── look.rs        # Glass presets, layout, material, darkness, tint, edge light
│   ├── prefs.rs
│   ├── shelf.rs       # Clip, Shelf, thumbnails
│   └── theme.rs       # Colour themes, accents, translucent colour tokens
├── platform/          # macOS AppKit windowing & shell integrations
│   ├── window.rs      # Fixed click-through NSWindow, native Liquid Glass view, pointer area
│   ├── tiles.rs       # One native glass view per block of the panel
│   ├── pasteboard.rs  # Watches, reads and writes the clipboard (text, files, images)
│   ├── airdrop.rs     # System AirDrop window
│   ├── gateway.rs     # Finds, starts, restarts and updates eay-gateway
│   ├── login.rs       # Open at login (SMAppService)
│   └── system.rs      # Battery (pmset), pbcopy/pbpaste, notify, quick actions, keep awake
└── ui/                # Pure rendering functions reading `&Notch` snapshots
    ├── mod.rs         # Island surface, compact strip, header with tabs, panel
    ├── controls.rs    # Shared tile, card, pill, icon button, segments, field, group
    ├── agents.rs
    ├── ask.rs
    ├── shelf.rs
    ├── timer.rs
    ├── tools.rs
    └── prefs.rs
```

## Hard Rules

1. **LOC Limit:** Every `.rs` file must stay **<= 450 lines** (hard ceiling **600 lines**, matching `eayui`). Split any growing tab, coordinator, or integration into its own module before crossing the limit.
2. **Layer Boundaries:**
   - `ui/` is **read-only view code**: never call `Command`, `ureq`, or `std::fs` inside `ui/`.
   - `platform/` owns all AppKit (`objc2-*`) and OS subprocess calls.
   - `core/` owns networking (`gateway.rs`) and persistence (`prefs.rs`); it must never import `ui/` or `platform/`.
   - `app.rs` routes `Msg` and dispatches blocking work onto background threads with `eayui_core::spawn`.
3. **Zero Blocking on UI Thread:** Run HTTP requests, `pmset`, `pbcopy`/`pbpaste`, file writes, and timers off the main thread and report results back via `Msg`.
4. **Adding a New Feature Tab:**
   - Add one file `src/ui/<feature>.rs` exposing `pub fn view(app: &Notch, arena: &mut UiArena, t: &EayTheme) -> NodeId`.
   - Register the variant in `Tab` inside `src/app.rs` and match it in `src/ui/mod.rs`.
   - Put any OS/network helpers in `src/platform/` or `src/core/`, not inside the UI file.
5. **Rust Edition 2024:** Avoid reserved keywords like `gen` as identifiers.

## Island and Glass

- The window has a fixed size and never resizes. `Notch::step_island` springs the shape inside it every frame; animate that, not the `NSWindow`.
- Glass is Apple's `NSGlassEffectView` behind eayui's transparent surface (macOS 26+; older versions get a solid panel). Do not use eayui's `liquid_glass`, `GlassPanel` or `.glass(true)` here: they can only refract this window's own pixels, which are empty.
- Two layouts. Panel is one sheet of glass (`window.rs`). Tiles gives every block its own glass like Control Center (`tiles.rs`), with nothing behind them.
- Put every block of a tab on `controls::card` or `controls::tile`. In the Tiles layout anything else floats on the bare desktop and cannot be read.
- Tiles get their place from `track_bounds`, one frame after the content. `step_tiles` asks for that extra frame; keep it.
- Text must keep 4.5:1 on a white desktop with the default look. Raise `darkness` rather than the text size.
- Use the translucent theme tokens (`surface`, `elevated`, `hover`) for fills, and no glass on glass.
- `theme.colors.canvas` must stay transparent black. Any other colour paints over the glass.
- Panel height follows the content. A tab returns its content at natural height and must not add its own scroll area.
- `hide_from_dock` must run before the window exists, or the notch is missing over full-screen apps.

## Gateway

- One gateway per Mac, shared by every eay app: use the one that answers, otherwise start it with `--idle-exit 30`, and never stop it on quit. Only an update the user asked for may restart it, and never one that belongs to another app. The rules are in eay-core's `docs/configuration.md`, "Sharing one gateway between apps".
- An open event stream does not count as use, and a stopping gateway waits for it to close. Keep the `/health` request in `Gateway::follow`: it keeps the gateway up while the notch uses it, and lets go when the gateway is stopping.

## Clipboard

- History stays in memory. Never write it to disk, log it, or send it anywhere without a click.
- Keep skipping the `org.nspasteboard` secret types; password managers rely on them.
- Tests use `pasteboardWithUniqueName`, never the real clipboard.

## Release

1. Set the version in `Cargo.toml`, run `cargo check` to update `Cargo.lock`, and add a `## [x.y.z]` section to `CHANGELOG.md`.
2. Merge to `main`, then push the tag `vx.y.z`.

`release.yml` runs CI and the signed, notarized build side by side, publishes the GitHub release, and updates the cask in `nannndev/homebrew-tap`. A tag with a hyphen (`v0.2.0-rc.1`) becomes a prerelease and leaves the cask alone. Run the workflow by hand to get a signed build without publishing.

## Verification

Run before finishing any change:

```sh
wc -l src/*.rs src/*/*.rs
cargo test
cargo build --release
```
