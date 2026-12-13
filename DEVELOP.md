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
| Code | The macOS proof of concept, in `poc/` |

## The plan of attack

The hard part of HudKata is what each platform lets one app do to another's window, and that is
found by trying it, not by reading. So the order is:

1. **A macOS proof of concept** (below): a throwaway app, in Swift, on Apple silicon, that answers
   the questions the architecture leaves open for macOS, and shows that a slide can look like the
   window moving. Swift is the shortest way to Apple's frameworks; it doesn't choose the stack.
2. **The stack** (A1.1), chosen with what the proof of concept found.
3. **A walking skeleton on macOS:** the core, its fake driver and tests, the macOS driver, one HUD
   bound and slid by its hotkey, and the menu bar item.
4. **Windows**, with a smaller proof of concept first for A3's open questions (moving once a
   refresh, a DWM thumbnail beyond the display).
5. **Linux:** X11 first, then the GNOME Shell extension, then the KWin script.
6. **The first release:** Settings, the rest of the requirements, packaging and signing, with the
   Intel Mac app beside the Apple silicon one.

Later: a setting for a HUD's size against its edge (R4.4), once docking at the window's own size
works on every platform.

## The macOS proof of concept

One app, as small as it can be, that binds the front window to one hotkey and slides it from the
top edge and back. Each question below is a spike: a few lines that answer it, with what was
measured written down.

**Where it runs.** On GitHub's Apple silicon runners, in a workflow that builds the app, starts it
straight from a step (so it runs with the Accessibility and Screen Recording that the runner's
image grants its agent and `/bin/bash`), opens the test apps (TextEdit, Safari and an Electron app),
presses the hotkey with synthetic key events, and keeps what each spike measured, with a screen
recording of each slide, as the run's artifacts. The first job only checks that the two permissions
reach the app; if they don't, the spikes run on the owner's Mac instead. A runner is a virtual
machine with one display at 60 Hz, so what needs real hardware waits for **the final look**: one
session on the owner's Mac, at the end.

| Spike | The question | Architecture | Where |
|---|---|---|---|
| Permissions | Do Accessibility and Screen Recording reach the app, started from a step? | A2.2, A2.4 | CI, first |
| Hotkey | Does `RegisterEventHotKey` toggle reliably, with which modifiers? | A2.1 | CI |
| Accessibility | Bind the front window: list, match and read its frame. How long does one position set take, across apps (a native app, Safari, an Electron app, a busy one)? Moved once a refresh, is it smooth? | A2.2 | CI |
| The walls | How far beyond each edge (top, bottom, left, right) will the system let a window go, read back after the set? | A2.2 | CI; two displays at the final look |
| Out of sight | Moved beyond an edge, its app hidden, minimized: what does each look like, and does the window come back exactly (frame, focus, order, Space)? | A2.3 | CI |
| Pictures | `SCScreenshotManager` of one window: how long, with its shadow and corners? Can a window be captured once out of sight? Does an `SCStream` of it stay live? | A2.4 | CI |
| The slide | An `NSPanel` overlay with a `CALayer` sliding from under the menu bar, clipped to the display | A2.5 | CI, recorded; 120 Hz ProMotion at the final look |
| The handover | Window to picture and back with no step, flash or double: how long to wait, and how to know the window was drawn | A1.5 | CI, recorded and checked frame by frame |
| Staying docked | A docked window dragged or resized on its docked side: how soon can it be put back, without fighting the mouse? | A2.8 | CI, with synthetic drags |
| Spaces | A HUD whose window is on another Space, and over a full-screen app: what can be done? | A2.6 | CI where it can be scripted; the final look |
| Signing | Do the grants last across rebuilds signed with one development identity? | A2.7 | The final look |

**Done** when the hotkey slides a bound window of each of the three test apps out of the top edge
and back, ten times in a row, the recordings show no jump, flash or double, and at the final look
the owner can't tell that a picture moved instead of the window. What it finds goes into A2 and
these requirements. Its code lives in `poc/` while it runs, and is removed once what it found is
written down.
