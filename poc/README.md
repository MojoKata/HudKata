# The macOS proof of concept: HudKata-POC

A throwaway (`DEVELOP.md`, "The macOS proof of concept"): spikes that answer what macOS lets
HudKata do to another app's window. Since Dec 21 the Rust app is HudKata, and this is
**HudKata-POC**: `HudKata-POC.app`, `com.mojokata.hudkata.poc`, its HUDs in
`~/Library/Application Support/HudKata-POC/`. It is kept, but **not built**:
`.github/workflows/poc.yml` runs only when started by hand, when the owner asks to bring it back. A
run builds it and runs a round on an Apple silicon runner; its `poc-results` artifact holds
`results.json`, the pictures, each slide's frames and contact sheets, and a screenshot and recording
of the run.

## On a Mac, from the `poc` draft release

A run on master packages HudKata-POC.app, in a .dmg that opens to its own window
(`docs/mockups/dmg-window`; `poc/packaging/dmg_art.py` draws it and the icon, dmgbuild makes the
.dmg), and puts it in the repository's Releases as the draft pre-release `poc` (only people with
write access see it), with steps for opening it: drag it to Applications, **Open Anyway** once in
System Settings › Privacy & Security, then turn HudKata-POC on under **Accessibility** and **Screen &
System Audio Recording** and open it again. Its menu bar item says how to use it, and **Quit
HudKata-POC** brings the windows back first. It is signed with the development certificate "HudKata
Dev (CI)", so the permissions last from build to build. If HudKata-POC is listed and checked in both
but still asks, an older build's grants are in the way: clear them once with
`tccutil reset Accessibility com.mojokata.hudkata.poc` and
`tccutil reset ScreenCapture com.mojokata.hudkata.poc` (A2.7). HudKata and HudKata-POC take the same
keys, so only one runs at a time: HudKata won't start while HudKata-POC runs, and steps aside when it
starts.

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
other arrows pick the other edges) in a frame of its color, with its id on a round tab at a far
corner, the only way to resize it. The id picker opens on it for 5 seconds: a key or a click there
gives it another id (1–9, 0, A–Z; the dimmed ones are taken), Enter or Esc keeps it. **Cmd, Cmd** then
shows the HUDs on LCARS rings; a HUD's id slides it in or out, **Esc** slides out the HUD that has the
focus, or else closes. **⌫** on a HUD's window, or **Remove from HUD** in its right-click menu, gives it
back as it was; **Change id** there opens the id picker. A HUD slides out when the focus leaves it.
Ctrl, Ctrl and Option, Option work as the prefix too, and so does a click on the HUD window. Ctrl+C in
the terminal, or **Quit HudKata** in the menu bar, brings the windows back.

The HUDs are kept in `~/Library/Application Support/HudKata/huds.json`. Started again, HudKata takes
back each HUD's window while it lives and puts it out of sight (a pinned HUD stays in view); a window
closed and opened again (a document reopened, say) is bound again by its id's key, or as HudKata
starts if its document or its frame matches (R2.3, R2.8).

**Run a round's spikes** (they open TextEdit and Safari, and hide and show them):

```sh
poc/.build/release/HudKata ~/Desktop/hudkata-poc
```
