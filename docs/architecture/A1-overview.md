# A1. Overview

A1.1. **The stack.** Nearly all of HudKata is platform code: hotkeys, other apps' windows, captures,
an overlay animated by the system's compositor. What is shared (the HUDs, their settings, the state
of each slide, choosing the way to slide) is small. What decides the stack:

| Need | Why it matters here |
|---|---|
| The platforms' own APIs, first hand | Accessibility, ScreenCaptureKit and Core Animation on macOS; Win32, DWM and DirectComposition on Windows; X11, D-Bus and the portals on Linux |
| Small and quick | A utility that runs all day: little memory, a start in well under a second, a hotkey handled at once |
| One language for what is shared | The state machine and the choice of A1.3, tested once |
| Settings UI on three platforms | One small window (R7.2), simple enough to write three times if need be |
| Tests without a display | The core runs against a fake driver (A1.2) |

The candidates:

- **Rust**, with `objc2` (AppKit, ScreenCaptureKit, Quartz Core), the `windows` crate (Win32, DWM,
  DirectComposition) and `x11rb` and `zbus` on Linux. One language and small binaries, with
  first-hand bindings, though the macOS ones lag Swift's in ease.
- **Swift on macOS, and the platform's own language elsewhere.** The best fit on each platform, at
  the cost of the shared core written three times.
- **Python with PySide6.** Qt gives the overlay, settings window and animation on all three, but
  every system call goes through a binding (PyObjC, `ctypes`, `python-xlib`), and a resident Python
  and Qt cost far more memory than the work needs.

What the macOS proof of concept finds (`DEVELOP.md`) settles which: how much of HudKata turns out to
be system calls, and how well each candidate reaches them.

A1.2. **The core and the drivers.** The core holds no platform code: the HUDs and their settings,
the list of windows out of sight (R2.7), each HUD's state (out of sight, sliding in, shown, sliding
out), the clock and easing of a slide (R4.3, R4.5), reversing (R4.6), and the choice of A1.3. A
driver per platform (A2, A3, A4) does the rest, behind one interface:

- hotkeys: register, unregister, and report a press;
- windows: the front window, a window's app, title and frame; set its frame; raise and focus it;
  put it out of sight and back (R5.2); keep it docked (R2.6); report it moved, resized or gone;
- pictures: a still of a window, and a live picture to show in the overlay;
- the overlay (A1.4);
- displays: their frames, the edges they share, menu bars, and changes;
- what it can do, for a window and an edge (A1.3), and which permissions it has (R8).

A fake driver, whose windows are records, runs the core's tests.

A1.3. **Choosing the way to slide** (R5.1). Before each slide the core asks the driver, for this
window and edge, in R5.1's order:

1. **Moving the window:** can the window go to every frame of the slide, including beyond the edge,
   and can it be moved once a refresh? On macOS a window can't go above the menu bar, and a move is
   a request to its app (A2.2); on Windows and X11 most windows can; on GNOME and KDE the compositor
   moves it (A4.2).
2. **A live picture:** can the driver show a live copy of the window while it is out of sight?
3. **A still picture:** can it take one (permissions)?

A driver answers from what it knows of the platform, and of this window from the slides before; a
way that failed for a window (a move refused, a picture that came back blank) isn't asked again for
it until HudKata restarts.

A1.4. **The overlay.** A picture slides in an overlay: a window of HudKata's per display, that covers
the display, has no frame, takes no clicks or focus, sits above other windows (and under the menu bar,
R4.2.2), and clips to the display (R4.2.1). The picture is a layer in it, and the slide is an
animation the system's compositor runs (Core Animation, DirectComposition, or Clutter and KWin
on Linux), not a redraw by HudKata each frame, so a busy HudKata can't make a slide stutter.

A1.5. **The handover** (R5.3). Sliding out: the overlay shows the picture at the window's frame, the
compositor has drawn it, and only then does the window go out of sight. Sliding in: when the
picture's slide ends, the window is put at its shown frame under it, HudKata reads the frame back
and waits for the window to be drawn there, and then the picture goes. Each driver says how it knows
a frame was drawn (A2.5, A3.6).

A1.6. **Never losing a window** (R2.7, R7.3). Before a window goes out of sight, the driver's way of
bringing it back (its id, its app, the frame, the means used) is written to the list on disk, and
flushed; once it is back, it is crossed off. Starting up, HudKata brings back what the list holds
first.
