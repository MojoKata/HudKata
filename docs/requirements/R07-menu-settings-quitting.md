# R7. Menu, settings and quitting

R7.1. **The menu.** HudKata has an item in the menu bar (macOS) or the system tray (Windows, and
Linux desktops that have one), and no window of its own until the user opens one. Its menu lists
the HUDs, each with its hotkey, to slide in or out; then **Make the front window a HUD**,
**Settings…**, and **Quit HudKata**.

R7.2. **Settings.** One window, with:

- a list of the HUDs, and for each: its id, edge, display (R6.1), duration (R4.3), **Slide out
  when the focus leaves** (R4.7), **Start the app when it isn't running** (R2.4), its title pattern
  (R2.3), and the way it slides (R5.5);
- HudKata's own: the prefix's modifier (Cmd, Ctrl, Option, or off) and side (left, right, either)
  (R3.6), **Start at login**, and **Reduce motion** (R9.1);
- each permission HudKata uses on this platform, whether it has it, and a button that opens the
  system's setting for it (R8).

It's opened from the menu bar item's menu and the HUD window's (**Settings…**), and its changes take
effect when saved. Built so far (Dec 21): the prefix's modifier, or off; **Start at login** (Linux);
and each HUD's edge. The rest come with their features.

R7.3. **Quitting** brings every HUD that is out of sight back into view, at its shown frame, before
HudKata ends. So does logging out, or shutting down, when the system lets HudKata see it coming.
