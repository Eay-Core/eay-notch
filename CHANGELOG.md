# Changelog

All notable changes to eay-notch are documented here.
The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project uses [Semantic Versioning](https://semver.org/).

## [Unreleased]

## [0.6.1] - 2026-12-26

### Changed

- Uses eayui 0.28. On macOS, closing the settings window gives its memory back.
- Screen readers read the texts in the notch and its settings, not only the buttons.

### Fixed

- Memory grew by gigabytes while the graphics card was stuck, for example while another app kept it busy.

## [0.6.0] - 2026-12-25

### Added

- Music tab: the song that is playing on a background in the colours of its cover, with a record that slides out of the cover and turns, buttons for pause, next and previous, and a bar to drag to another place in the song. The closed notch shows the cover and moving bars while music plays. On macOS it follows Spotify and Apple Music, on Windows every app that uses the media controls of the system. It is off until you turn it on, because macOS then asks for permission.
- Settings for the Music tab: the cover plain, as a sleeve with its record, as a record alone, on a turntable or as a cassette. Records come in five kinds, from black vinyl to CD. The background takes the colours of the cover or the theme of the notch, and the words of the lyrics come alive in seven ways.
- Tap the record or the cassette to pause and play, and turn the record by hand to look for a place in the song.
- Buttons that open Spotify or Apple Music while nothing is playing.
- Lyrics that scroll with the song, from lrclib.net. Click a line to hear it. Off until you turn them on: it sends the title, artist and length of each song there.
- Tools: switch between light and dark, copy the text in a part of the screen, format copied JSON, remove the formatting of copied text, and copy the IP address of the computer. The tab also shows how busy the processor and memory are and how much disk space is free.
- GitHub Actions, in the Tools tab: the workflow runs that are not finished, with repository, branch, state and how long they take. Click one to open it on GitHub. It uses the login of the GitHub CLI, or an access token that you enter in the settings and that stays in the keychain of the computer. It looks at the 10 repositories you pushed to last, and at others you add in the settings.
- Usage for 60 days, for everything there is, and for two days of your own from a calendar. Long ranges show weeks.
- The Usage tab shows that it is loading, and remembers the numbers of every range, so that going back to one is instant.
- The closed notch shows who is at work: the logo of each provider in a turning ring, and whether it thinks, writes or uses a tool. When an agent that worked for 30 seconds or more is done, the notch says so for some seconds and sends a notification, which you can turn off. This works for everything that goes through `eay-gateway`, also Claude Code and Codex.
- A face in the closed notch. It blinks and looks around, watches you when an agent waits, and sleeps while the gateway is off. Beside it the time, the tokens of today and a low or charging battery take turns. Each of them has a switch in the settings.
- Timer: turn the dial to set any length up to an hour. The glass empties while the time runs, and the tab shows how long you focused today, on the last seven days, and how many days in a row.
- Shelf: drop files on the AirDrop area to send them right away. Files show a preview and their size. Drag files, copied texts and copied files out of the notch into other apps.
- Clipboard: cards with previews of images, colours and links, a search, a filter by kind, and a pin for what should stay.

### Changed

- The Agents tab shows one row for each agent, with its model and how long it has worked, instead of one for every request.
- Settings have their own window, made of the same glass as the notch, with pages for general settings, appearance, music and updates. Previewing the animation no longer hides them.
- Uses eayui 0.26, with Geist as the font.

### Fixed

- A task or index update in eay-core no longer shows as an agent that never finishes.
- A backslash in the text of a notification on macOS can no longer break it.
- The settings window has the icon of eay-notch in the Windows taskbar.
- The panel closes when the pointer leaves it, also while an agent works or waits for you. News that nobody points at close after ten seconds. The closed notch keeps showing "Approve" or "Question".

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
