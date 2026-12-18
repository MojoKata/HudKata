# HudKata: architecture

The [requirements](../requirements/README.md) say what HudKata does. These files say why a part of
it is built the way it is, where that takes more than a sentence: the design, the choices weighed
and the evidence behind them.

They are laid out as the requirements are, with A in place of R: each section has a file of its own,
`AN-name.md`, or a folder, `AN-name/README.md`, once it passes 500 lines, with a file per
first-level item named by its id. `A2.3` is item 3 of the macOS design. Ids are never renumbered or
reused. Like the requirements, they are written in the present tense and carry no dates or status;
git holds the history.

# 1. Overview

[A1](A1-overview.md): the stack and what decides it, the core and the platform drivers, choosing
the way a HUD slides, the overlay, the handover, and never losing a window.

# 2. macOS

[A2](A2-macos.md): hotkeys and double-tap chords, other apps' windows through Accessibility and its
limits, out of sight, pictures with ScreenCaptureKit, the overlay and the handover, Spaces and full
screen, signing, staying docked, the event loop, the HUD window and HUD mode, the frame, and knowing a window
again: what the macOS proof of concept measured.

# 3. Windows

[A3](A3-windows.md): hotkeys, moving other processes' windows, DWM thumbnails as the live picture,
still pictures, out of sight, the overlay, staying docked, and knowing a window again.

# 4. Linux

[A4](A4-linux.md): X11, where HudKata can do everything itself, and Wayland, where the compositor
does it for HudKata, through a GNOME Shell extension or a KWin script; and knowing a window again.
