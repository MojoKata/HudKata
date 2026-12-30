# R1. Platform and architecture

R1.1. HudKata runs on:

- macOS 26, the newest, as two apps: one for Apple silicon (arm64), one for Intel (x86_64). Only up
  to date Macs are a concern (the owner, Dec 22): each new macOS becomes the one supported.
- Windows 10 22H2 and Windows 11, x64.
- Linux x86_64, in an X11 session under any window manager that follows EWMH, and in the Wayland
  sessions of GNOME 48 and newer and KDE Plasma 6 and newer. Other Wayland compositors get what
  their own protocols allow (A4.2).

R1.2. HudKata is one app that runs as the desktop user, with no service and no administrator rights.
It starts at login when the user turns that on (R7.2). Its language and toolkit are in A1.1.

R1.3. One HudKata runs at a time. Starting it again brings up the running one's Settings window.

R1.4. **Local data.** HudKata keeps its settings (its HUDs: each one's id, edge, display and options,
whether it is pinned, what knows its window again, R2.3, and the frame the window had before it was
bound, R2.2) in one file in the platform's settings folder, written within 3 seconds of a change,
and the list of windows it has out of sight (R2.7) beside it, written before each one goes. It keeps
nothing else but its diagnostic log: no pictures (R8.4). What it does, window titles included, goes
to its standard output (nowhere when it is opened as an app; for a developer running it from a
terminal, where Ctrl+C brings every window back and quits), and on macOS to its diagnostic log as
well, `~/Library/Logs/HudKata/hudkata.log`, each line after its local time, for the user to look at
or send when something goes wrong; it never leaves the Mac. While a prefix is set (R3.6), that
includes a line for each change in the modifiers held and each press or release of the single-tap
key, with the system's time for it and what it did to the prefix: its key down, a tap, the prefix,
or the taps let go and why (held past a tap's time, too long after the last, another key or
modifier with it). A key going down has a line only when it lets the taps go, and never says which
key, so nothing typed is kept (the owner, Dec 29). Past 4 MB the log is kept as
`hudkata.1.log`, over the one kept before, and a new one started. It is on unless **Diagnostic
logging** is turned off in the Settings window (R7.2); off, nothing more is written, and what was
written stays (the owner, Dec 28).

R1.5. **Distribution.**

- macOS: a `.dmg` for each of the two, holding `HudKata.app` (bundle id `com.mojokata.hudkata`),
  signed with one identity from release to release, so the permissions the user grants it (R8.1)
  last across updates (A2.7). The `.dmg` opens to its own window: HudKata's icon, an arrow with
  "Drag", and Applications; under them a help file for the first start and the license
  (`docs/mockups/dmg-window`).
- Windows: an installer for the current user, without a UAC prompt.
- Linux: an AppImage, with HudKata's GNOME Shell extension and KWin script for the Wayland sessions
  that need them (A4.2).
