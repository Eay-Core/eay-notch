# Changelog

All notable changes to eay-notch are documented here.
The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project uses [Semantic Versioning](https://semver.org/).

## [0.5.0] - 2026-12-24

### Added

- Glass on Windows 11: the desktop shows through the panel, blurred, with the same presets and controls as on macOS. Windows 10 keeps the solid panel.

## [0.4.0] - 2026-12-24

### Added

- Settings show the installed versions of eay-notch and `eay-gateway` and update both with one button. The notch looks for new versions when it starts and every six hours, and tells you once with a notification and a dot on the settings button.
- The timer knows focus, breaks and a longer rest after four sessions, gets the next one ready by itself, and shows when it ends. The closed notch shows its progress as a ring.
- Pointing at a day in the Usage tab shows its tokens, requests and cost.

### Changed

- The chart in the Usage tab has a scale, a label for each day and slimmer columns.
- The update button says when it waits for a running agent. It used to be grey without a reason.

### Fixed

- Updating `eay-gateway` said "up to date" when Homebrew did not have the new release yet.
- The timer ran too fast after a quick pause and start, and stood still while the computer slept.

## [0.3.0] - 2026-12-24

### Added

- Windows 10 and 11: the same notch as a solid panel at the top of the main screen. It tucks itself away when idle and stays behind full-screen apps. Files go to the Windows share window instead of AirDrop.
- Questions from agents open the notch. Pick a suggested answer, type your own, or skip.
- Ask shows the answer as it is written, can be stopped, and remembers the conversation for follow-up questions.
- Ask lets you pick the agent and the project.
- Usage tab: tokens, requests and estimated cost for today, 7 or 30 days, with a chart per day and a split by provider and model in the colours and with the logos of the providers. eay-core 0.20 and newer also split it by app.
- The Usage tab shows what is left of each connected subscription and when it resets, the tightest first. Accounts are numbered, not shown by email address.
- A global shortcut opens the notch with the cursor in the task field: ⌥ Space, or Ctrl+Alt+Space on Windows. It is off by default. Esc closes the notch.
- "Tuck away when idle" for screens without a camera housing. On by default on Windows.
- The notch also finds an `eay-gateway` that another EAY app installed in `~/.eay-gateway/bin`.
- Requests name the app (`x-eay-app`), so eay-core can report usage per app.

### Changed

- If `eay-gateway` is missing, one button installs and starts it. It used to copy a command for the terminal. The download must have the signature of the eay-core release key, which releases have from 0.20.0 on.

## [0.2.0] - 2026-12-23

### Added

- When the notch is not connected, a button starts `eay-gateway`, or copies the install command if it is missing.
- Settings can update `eay-gateway` through Homebrew and switch to the new version. It waits until no agent is running.
- Settings can open the notch at login and start `eay-gateway` whenever none is running. Both are off by default.
- Homebrew installs `eay-gateway` together with the notch.

### Fixed

- A gateway started with `--idle-exit` no longer stops while the notch is using it.
- The notch lets go of a gateway that is shutting down. It used to keep it half open, so no other gateway could start.

## [0.1.0] - 2026-12-23

First release.

### Added

- Live view of the agents running in `eay-gateway`, with Approve and Deny for tool calls that need permission.
- Ask: hand a task to an agent from the notch.
- Shelf: drop files on the notch and send them with AirDrop, and copy again from the last 20 copied texts, files and images. History stays in memory and skips items marked as secret.
- Focus timer, quick note, and tools for screenshot, terminal, mute, lock and keeping the Mac awake.
- Apple's Liquid Glass on macOS 26 and newer, with five presets and separate controls for layout, material, darkness, tint and edge light. Older versions get a solid panel.
- Color themes, accent colors, and settings for motion and hover behavior.
