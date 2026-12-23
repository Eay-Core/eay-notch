# Changelog

All notable changes to eay-notch are documented here.
The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project uses [Semantic Versioning](https://semver.org/).

## [Unreleased]

### Added

- The notch also finds an `eay-gateway` that another EAY app installed in `~/.eay-gateway/bin`.
- Requests name the app (`x-eay-app`), so eay-core can report usage per app.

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
