# A4. Linux

A4.1. **X11.** HudKata can do it all itself: the XInput 2 extension's raw key events for the prefix
(R3.6), seen from every window and passed on; `_NET_MOVERESIZE_WINDOW` (EWMH),
or `XMoveWindow`, to move any window, beyond the display if the window manager allows (most do);
unmapping or `_NET_WM_STATE_HIDDEN` for out of sight; and the Composite extension's pixmap of a
window for pictures. Staying docked (R2.6) is as on Windows: HudKata hears the move
(`ConfigureNotify`) and puts the window back on its edge.
[tdrop](https://github.com/noctuid/tdrop) shows any window as a drop-down this way, without the
slide.

A4.2. **Wayland.** A Wayland client can't move another client's window or see it, and has no global
hotkeys of its own. So:

- **The prefix** can't come from the GlobalShortcuts portal, which GNOME 48 and KDE Plasma 6 provide
  ([GNOME 48](https://release.gnome.org/48/developers/)) for held shortcuts, not double taps; the
  helper below sees the modifiers' presses inside the compositor and tells the app.
- **The slide** is done by the compositor, through a helper HudKata ships: a GNOME Shell extension,
  which moves the window (`Meta.Window`) and animates its actor with Clutter, and a KWin script for
  KDE. Here the real window slides, drawn by the compositor itself (the first way of R5.1, at its
  best), and the helper also hides it and clips it to its display. The compositor can also refuse
  a move, and a resize on the docked side, so there R2.6 holds fully.
- **The app talks to the helper** over D-Bus: bind the front window, slide this HUD, bring back.
- **Other compositors** get what their own interfaces allow (Sway's and Hyprland's IPC can move
  floating windows), and pictures through the ScreenCast portal with the user's consent; where
  none of it is there, HudKata says so when a HUD is bound.

A4.3. **Knowing a window again** (R2.3). While it lives: on X11 its XID, with `_NET_WM_PID` and the
process's start time; under KWin the script's `window.internalId`, a UUID, and under GNOME
`Meta.Window.get_id()`, both kept by the compositor, which outlives HudKata. Once it has gone: the app
id or `WM_CLASS`, then `WM_WINDOW_ROLE`, which ICCCM's session management defines for knowing a
window again, then the title, then the last shown frame.

