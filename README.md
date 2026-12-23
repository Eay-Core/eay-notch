<img src="assets/eay-notch.svg" width="128" alt="eay-notch icon">

# eay-notch

An agentic macOS notch for [`eay-core`](https://github.com/Eay-Core/eay-core), built in Rust with [`eayui`](https://github.com/Eay-Core/eayui).

- **Watch:** the notch shows how many agents are running and what each one is doing.
- **Approve:** when an agent needs permission to run a tool, the notch opens with the full call and Approve / Deny buttons.
- **Delegate:** click the notch, type a task and press Run. Tools that write wait for your approval.

- **Shelf:** drag files onto the notch and send them with AirDrop. The last 20 copied texts, files and images are there too; click one to copy it again.
- **Tools:** screenshot, terminal, mute, lock, keep the Mac awake, a focus timer and a quick note.

The glass is Apple's own Liquid Glass (macOS 26 or newer; older versions get a solid panel). Settings has five presets, Control Center, Crystal, Tinted, Frosted and Smoke, and separate controls for layout, material, darkness, tint and edge light. The tint uses the accent colour.

Clipboard history is kept in memory only and skips items that password managers mark as secret. Turn it off in Settings under "Remember copied items".

## Install

Apple Silicon, macOS 13 or newer:

```sh
brew install --cask nannndev/tap/eay-notch
```

This also installs `eay-gateway`, which runs the agents. If the notch says it is not connected, open it and press **Start eay-gateway**, or turn on "Start eay-gateway automatically" in Settings. The same place updates the gateway and opens the notch at login. Every eay app on the Mac shares that one gateway; it stops by itself after 30 minutes without use.

Or download the zip from [Releases](https://github.com/Eay-Core/eay-notch/releases) and install the gateway separately. The app is signed with a Developer ID and notarized by Apple.

## Run from source

Needs an `eay-gateway` with `/gateway/events` and `/gateway/approvals`. 0.19.0 works; 0.3.0 does not.

```sh
eay-gateway          # in one terminal
cargo run --release  # in another
```

Click the top strip to open or close the panel. The app has no Dock icon; quit it at the bottom of Settings.

## Configuration

| Variable | Default | Effect |
|---|---|---|
| `EAY_GATEWAY_PORT` | `20129` | Port of the local gateway |
| `EAY_GATEWAY_ADMIN_TOKEN` | unset | Set it if the gateway was started with an admin token |
| `EAY_NOTCH_MODEL` | `auto` | Model, combo or agent for tasks, e.g. `agent/builder` |
| `EAY_NOTCH_PROJECT` | unset | Project id (`prj_…`) whose files the agent may work on |

## Code

See [AGENTS.md](AGENTS.md) for the layout and rules.
