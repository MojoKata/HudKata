# R7. Menu, settings and quitting

R7.1. **The menu.** HudKata has an item in the menu bar (macOS) or the system tray (Windows, and
Linux desktops that have one), and no window of its own until the user opens one. Its menu lists
the HUDs, each with its hotkey, to slide in or out; then **Make the front window a HUD**,
**Settings…**, and **Quit HudKata**.

R7.2. **Settings.** One window, with:

- a list of the HUDs, and for each: its id, edge, display (R6.1), duration (R4.3), **Slide out
  when the focus leaves** (R4.7), **Start the app when it isn't running** (R2.4), its title pattern
  (R2.3), and the way it slides (R5.5);
- HudKata's own: the prefix (a modifier's double tap, Cmd, Ctrl or Option, and its side; one tap of
  Scroll Lock or Pause; or None) (R3.6), **Start at login**, **Reduce motion** (R9.1), and on macOS
  **Diagnostic logging**, on unless turned off, what it keeps and where in its tooltip (R1.4);
- each permission HudKata uses on this platform, whether it has it, and a button that opens the
  system's setting for it (R8).

It's opened from the menu bar item's menu and the HUD window's (**Settings…**); opened again while it
is open, the window comes to the front. **Save**, at its bottom right, writes the changes, which take
effect at once, and closes it; **Discard** beside it, or the window's close button, closes it with
nothing written. With nothing changed (or every change undone), **Discard** is disabled and **Save**
reads **Close**, which closes it with nothing written (the owner, Dec 28). **Start at login** is the system's own (an autostart entry on Linux, a login item
on macOS), read when the window opens, so the box can't say other than what will happen.

Built (Dec 22, Reduce motion, the way it slides and the prefix's side Dec 23; `docs/mockups/settings`, and the mockups on #54 and #53): two tabs, **Settings**
and **HUDs**, chosen at the top, with **Discard** and **Save** covering both, so the changes on both
are kept or dropped together. Its text is 15 points (egui's own 13 read small; the owner, Dec 28).

- **Settings:** the prefix, a dropdown: its modifier's double tap, Scroll Lock, Pause or None; and
  for a double tap its **Side**, a dropdown beside it: **Either** (the default), **Left** or
  **Right** (R3.6); with R3.6's two
  notes on macOS beside it (Ctrl's double tap is also Dictation's; while secure input is on, read as
  the window opens, the taps can't be seen and a click on the HUD window still opens HUD mode);
  **Start at login**; **Reduce motion** (R9.1), on to reduce motion whatever the system says, off
  to follow the system's own setting; and on macOS the permissions (R8.1), Accessibility and Screen
  Recording, each with whether HudKata has it and a button to its place in System Settings.
- **HUDs:** the id picker, drawn as R10.6's, to choose a HUD: ids no HUD has are dim, the chosen
  HUD's id has the picker's own-id border and pulse, a HUD with changes not yet saved is lit, as on
  hover, and hover lights a piece. It opens on the HUD whose window had the focus when Settings was
  opened, else the lowest id. Beside it, the chosen HUD's app, its window's title, edge, display
  (with more than one), pin, duration (R4.3: a slider, 0 to 1000 ms in steps of 50), **Slides by**,
  the way it slides on this platform (R5.5): on Linux **A live picture** (the best, the default)
  or **A still picture**, on macOS **A still picture** alone, shown with no choice, as it is the
  one way there; **Slide out when the focus leaves** (R4.7), title pattern (R2.3), and **Start the app when it isn't running**
  (R2.4), kept with the HUD. What the way it slides means, and how the title pattern is set
  (learned, or by hand) and written (`*`, `?`, their escapes), are tooltips on their labels and
  controls, not text below them (the owner, Dec 28).
- **Launchers** (R2.4): a dim id, chosen, sets up a launcher there, its fields those above, with
  Start the app on. Its **App**'s **Choose…** lists the user's apps: on macOS the system's open
  panel, on Applications and limited to apps; on Linux the apps' desktop entries, from the XDG data
  folders, but those run in a terminal (`Terminal=true`), with a field to find one by name. Once its app is chosen its id is no longer dim, and
  Save makes it. A HUD with no window can be given another app the same way.

A HUD's id is changed in the id picker (R10.6).

R7.3. **Quitting** brings every HUD that is out of sight back into view, at its shown frame, before
HudKata ends. So does logging out, or shutting down, when the system lets HudKata see it coming.
