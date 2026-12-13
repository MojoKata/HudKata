# The macOS proof of concept

A throwaway (`DEVELOP.md`, "The macOS proof of concept"): spikes that answer what macOS lets
HudKata do to another app's window. `.github/workflows/poc.yml` builds it and runs a round on an
Apple silicon runner; the run's `poc-results` artifact holds `results.json`, the pictures, each
slide's frames and contact sheets, and a screenshot and recording of the run.

## On a Mac

macOS 14 or newer, with Xcode's command line tools (`xcode-select --install`). In System Settings ›
Privacy & Security, turn on **Terminal** under **Accessibility** and under **Screen & System Audio
Recording**, then quit and reopen Terminal: a tool started from it has the terminal's permissions.
From the repository's top folder:

```sh
swift build -c release --package-path poc
```

**Try the HUD:**

```sh
poc/.build/release/HudPoC hud
```

Focus any window and press **Ctrl+Option+Cmd+H**, or the double-tap chord: tap **Cmd**, then hold
**Cmd** and press **1**. The window docks to the top edge, centered.
Each press after slides it up under the menu bar, out of sight, or back down. While it is out, an
app's only window goes with its app hidden; one window of several is minimized while its app is
hidden for a moment, so the app's other windows blink. Drag the window and it goes back to its edge. Ctrl+C in the terminal quits and brings the
window back.

**Run a round's spikes** (they open TextEdit and Safari, and hide and show them):

```sh
poc/.build/release/HudPoC ~/Desktop/hudpoc
```
