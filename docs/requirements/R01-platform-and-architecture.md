# R1. Platform and architecture

R1.1. HudKata runs on:

- macOS 14 and newer, as two apps: one for Apple silicon (arm64), one for Intel (x86_64).
- Windows 10 22H2 and Windows 11, x64.
- Linux x86_64, in an X11 session under any window manager that follows EWMH, and in the Wayland
  sessions of GNOME 48 and newer and KDE Plasma 6 and newer. Other Wayland compositors get what
  their own protocols allow (A4.2).

R1.2. HudKata is one app that runs as the desktop user, with no service and no administrator rights.
It starts at login when the user turns that on (R7.2). Its language and toolkit are in A1.1.

R1.3. One HudKata runs at a time. Starting it again brings up the running one's Settings window.

R1.4. **Local data.** HudKata keeps its settings (its HUDs: each one's id, edge and options, whether it is pinned, and
what knows its window again, R2.3) in one file in
the platform's settings folder, and the list of windows it has out of sight (R2.7) beside it. It
keeps nothing else: no pictures (R8.4), no logs of what the user does.

R1.5. **Distribution.**

- macOS: a `.dmg` for each of the two, holding `HudKata.app` (bundle id `com.mojokata.hudkata`),
  signed with one identity from release to release, so the permissions the user grants it (R8.1)
  last across updates (A2.7). The `.dmg` opens to its own window: HudKata's icon, an arrow with
  "Drag", and Applications; under them a help file for the first start and the license
  (`docs/mockups/dmg-window`).
- Windows: an installer for the current user, without a UAC prompt.
- Linux: an AppImage, with HudKata's GNOME Shell extension and KWin script for the Wayland sessions
  that need them (A4.2).
