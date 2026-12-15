# The macOS proof of concept

A throwaway (`DEVELOP.md`, "The macOS proof of concept"): spikes that answer what macOS lets
HudKata do to another app's window. `.github/workflows/poc.yml` builds it and runs a round on an
Apple silicon runner; the run's `poc-results` artifact holds `results.json`, the pictures, each
slide's frames and contact sheets, and a screenshot and recording of the run.

## On a Mac, from the `dev` draft release

Each merge to master packages HudKata.app, in a .dmg that opens to its own window
(`docs/mockups/dmg-window`; `packaging/dmg_art.py` draws it and the icon, dmgbuild makes the .dmg), and
puts it in the repository's Releases as the draft
pre-release `dev` (only people with write access see it), with steps for opening it: drag it to
Applications, **Open Anyway** once in System Settings › Privacy & Security, then turn HudKata on under
**Accessibility** and **Screen & System Audio Recording** and open it again. Its menu bar item says how
to use it, and **Quit HudKata** brings the window back first. It is signed with the development
certificate "HudKata Dev (CI)", so the permissions last from build to build. If HudKata is listed and
checked in both but still asks, an older build's grants are in the way: clear them once with
`tccutil reset Accessibility com.mojokata.hudkata` and
`tccutil reset ScreenCapture com.mojokata.hudkata` (A2.7).

## On a Mac, from source

macOS 14 or newer, with Xcode's command line tools (`xcode-select --install`). In System Settings ›
Privacy & Security, turn on **Terminal** under **Accessibility** and under **Screen & System Audio
Recording**, then quit and reopen Terminal: a tool started from it has the terminal's permissions.
From the repository's top folder:

```sh
swift build -c release --package-path poc
```

**Try the HUD:**

```sh
poc/.build/release/HudKata hud
```

The HUD window, HudKata's mark, sits in the bottom-right corner of the right-most display. Focus a
window, then **Cmd, Cmd** (tap Cmd twice) and **↑**: it becomes HUD 1, docked to the top edge (the
other arrows pick the other edges) in a frame of its color, with its number on a round tab at a far
corner, the only way to resize it. **Cmd, Cmd** then shows the HUDs on LCARS rings; **1**–**9** and
**a**–**z** slide one in or out, **Esc** closes. **⌫** on a HUD's window, or **Remove from HUD** in its
right-click menu, gives it back as it was. A HUD slides out when the focus leaves it. Ctrl, Ctrl and
Option, Option work as the prefix too, and so does a click on the HUD window. Ctrl+C in the terminal,
or **Quit HudKata** in the menu bar, brings the windows back.

**Run a round's spikes** (they open TextEdit and Safari, and hide and show them):

```sh
poc/.build/release/HudKata ~/Desktop/hudkata-poc
```
