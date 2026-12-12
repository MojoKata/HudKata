# Developing HudKata

Where the build stands, and the plan of attack. What HudKata does is in the
[requirements](docs/requirements/README.md), and why it is built so in the
[architecture](docs/architecture/README.md). HudKata is free software under the GPL, version 3 or
later ([`LICENSE`](LICENSE)).

## Status

| Area | State |
|---|---|
| Requirements R1 to R9, architecture A1 to A4 | First draft |
| The stack (A1.1) | Open until the macOS proof of concept reports |
| Code | None yet |

## The plan of attack

The hard part of HudKata is what each platform lets one app do to another's window, and that is
found by trying it, not by reading. So the order is:

1. **A macOS proof of concept** (below): a throwaway app on Apple silicon that answers the questions
   the architecture leaves open for macOS, and shows that a slide can look like the window moving.
2. **The stack** (A1.1), chosen with what the proof of concept found.
3. **A walking skeleton on macOS:** the core, its fake driver and tests, the macOS driver, one HUD
   bound and slid by its hotkey, and the menu bar item.
4. **Windows**, with a smaller proof of concept first for A3's open questions (moving once a
   refresh, a DWM thumbnail beyond the display).
5. **Linux:** X11 first, then the GNOME Shell extension, then the KWin script.
6. **The first release:** Settings, the rest of the requirements, packaging and signing.

## The macOS proof of concept

One app, as small as it can be, that binds the front window to one hotkey and slides it from the
top edge and back. Each question below is a spike: a few lines that answer it, with what was
measured written down.

| Spike | The question | Architecture |
|---|---|---|
| Hotkey | Does `RegisterEventHotKey` toggle reliably, with which modifiers? | A2.1 |
| Accessibility | Bind the front window: list, match and read its frame. How long does one position set take, across apps (a native app, Safari, an Electron app, a busy one)? Moved once a refresh, is it smooth? | A2.2 |
| The walls | How far beyond each edge (top, bottom, left, right) will the system let a window go, read back after the set, on one display and on two? | A2.2 |
| Out of sight | Moved beyond an edge, its app hidden, minimized: what does each look like, and does the window come back exactly (frame, focus, order, Space)? | A2.3 |
| Pictures | `SCScreenshotManager` of one window: how long, with its shadow and corners? Can a window be captured once out of sight? Does an `SCStream` of it stay live? | A2.4 |
| The slide | An `NSPanel` overlay with a `CALayer` sliding from under the menu bar, clipped to the display, at 120 Hz on ProMotion | A2.5 |
| The handover | Window to picture and back with no step, flash or double: how long to wait, and how to know the window was drawn | A1.5 |
| Spaces | A HUD whose window is on another Space, and over a full-screen app: what can be done? | A2.6 |
| Signing | Do the grants last across rebuilds signed with one development identity? | A2.7 |

**Done** when the hotkey slides a bound window of each of three apps (a native one, Safari, an
Electron app) out of the top edge and back, ten times in a row, and a person watching can't tell
that a picture moved instead of the window. What it finds goes into A2 and these requirements, and
the proof of concept's code is not kept.
