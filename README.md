<img src="assets/eay-notch.svg" width="128" alt="eay-notch icon">

# eay-notch

An agentic notch for macOS and Windows, for [`eay-core`](https://github.com/Eay-Core/eay-core), built in Rust with [`eayui`](https://github.com/Eay-Core/eayui).

- **Watch:** the notch shows which agents are at work, also Claude Code, Codex and others that go through `eay-gateway`, and tells you when one is done.
- **Approve:** when an agent needs permission to run a tool, the notch opens with the full call and Approve / Deny buttons.
- **Answer:** when an agent has a question, the notch shows it with the suggested answers and room for your own.
- **Delegate:** click the notch, type a task and watch the answer as it is written. Pick the agent and the project, ask follow-up questions, or stop it. Tools that write wait for your approval.
- **Usage:** tokens, requests and estimated cost for today, 7, 30 or 60 days, everything, or two dates of your own, split by provider and model, and with eay-core 0.20 or newer also by app. It also shows what is left of your subscriptions, such as the 5-hour and weekly limits of Claude and Codex, and when they reset.
- **Shelf:** drop files on the notch to send them with AirDrop, or with the share window on Windows, or keep them there and drag them out later. The last 20 copied texts, files and images are there too, with search and pins; click one to copy it again.
- **Music:** the song that is playing in Spotify or Apple Music with its cover, buttons and lyrics that follow it. On Windows also from browsers and other players.
- **Tools:** screenshot, terminal, mute, lock, dark mode, keep the computer awake, copy text from the screen, format JSON, remove formatting, IP address, a quick note, how busy the computer is, and the GitHub Actions that are running.
- **Timer:** focus sessions with short breaks and a longer rest after four of them. Turn the dial to set the time, and see how much you focused this week.

Turn on the shortcut in Settings (⌥ Space, or Ctrl+Alt+Space on Windows) to open the notch with the cursor in the task field. Esc closes it.

The glass is Apple's own Liquid Glass on macOS 26 or newer, and a blur of the desktop on Windows 11. Older versions of both get a solid panel. Settings has five presets, Control Center, Crystal, Tinted, Frosted and Smoke, and separate controls for layout, material, darkness, tint and edge light. The tint uses the accent colour.

Clipboard history is kept in memory only and skips items that password managers mark as secret. Turn it off in Settings under "Remember copied items".

Music is off until you turn it on in its tab. macOS then asks whether the notch may control Spotify or Music. Lyrics are a second switch: they come from [LRCLIB](https://lrclib.net), and the notch sends it the title, artist and length of each song. LRCLIB does not have every song.

On a screen without a camera housing the notch can tuck itself away until you point at the top edge. That is on by default on Windows. There the notch also stays behind full-screen apps.

## Install

### macOS

Apple Silicon, macOS 13 or newer:

```sh
brew install --cask nannndev/tap/eay-notch
```

This also installs `eay-gateway`, which runs the agents. If the notch says it is not connected, open it and press **Start eay-gateway**, or turn on "Start eay-gateway automatically" in Settings. The same place opens the notch at login, and shows and installs new versions of the notch and the gateway. To know about them, the notch asks GitHub when it starts and every six hours. Every eay app on the computer shares that one gateway; it stops by itself after 30 minutes without use.

Or download the zip from [Releases](https://github.com/Eay-Core/eay-notch/releases) and press **Install eay-gateway** in the notch. The app is signed with a Developer ID and notarized by Apple.

### Windows

Windows 10 or 11, 64-bit. Download the `windows-x64` zip from [Releases](https://github.com/Eay-Core/eay-notch/releases), unpack it and start `eay-notch.exe`. The app is not signed yet, so Windows warns at the first start: choose **More info**, then **Run anyway**.

Point at the thin handle at the top of the screen to open the notch. If it says it is not connected, press **Install eay-gateway**.

The install button downloads the gateway from the eay-core releases into `.eay-gateway` in your home folder, and refuses it unless it has the signature of the eay-core release key. Releases have that signature from 0.20.0 on.

## Run from source

Needs an `eay-gateway` 0.19.0 or newer.

```sh
eay-gateway          # in one terminal
cargo run --release  # in another
```

Click the top strip to open or close the panel. The app has no Dock icon or taskbar button; quit it in the settings window.

## Configuration

| Variable | Default | Effect |
|---|---|---|
| `EAY_GATEWAY_PORT` | `20129` | Port of the local gateway |
| `EAY_GATEWAY_ADMIN_TOKEN` | unset | Set it if the gateway was started with an admin token |
| `EAY_NOTCH_MODEL` | `auto` | Model, combo or agent for tasks when no agent is picked, e.g. `agent/builder` |
| `EAY_NOTCH_PROJECT` | unset | Project id (`prj_…`) whose files the agent may work on when none is picked |

## Logos

The provider logos in `assets/providers` belong to their owners and only show which provider was used.

## Code

See [AGENTS.md](AGENTS.md) for the layout and rules.
