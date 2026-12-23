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

**HudKata is written in Rust:** the core, and a driver for each platform, in one language.

- **Windows:** Microsoft's own `windows` crate reaches Win32, DWM and DirectComposition first hand.
- **Linux:** `x11rb` (X11) and `zbus` (D-Bus) are written in Rust, so there is little C to wrap or to
  carry in the AppImage. What must run inside a Wayland compositor (A4.2) is JavaScript whatever the
  app's language.
- **macOS:** `objc2` reaches AppKit, Accessibility, ScreenCaptureKit and Core Animation, with more
  code and more `unsafe` than Swift needs. This is Rust's weak side here.
- **Everywhere:** small binaries with no runtime to ship, and one set of tests for the core.
- **Settings** (R7.2): one window in `egui`, the same code on every platform, which screen readers
  reach through AccessKit (R9.2), styled after HUD mode (the owner, Dec 21). It runs as a program of
  its own, the same binary (`hudkata settings`), so `egui`'s event loop never meets HudKata's (AppKit's
  on macOS, X's on Linux), and a crash in it can't take the HUDs with it (decided while the owner
  was away, Dec 21). Each file has one writer (the owner, Dec 22): the window writes `settings.json`
  beside the HUDs' file, which HudKata only reads, and each save's changes to HUDs as requests, a
  file of their own in `requests/`, each saying what the HUD is to be; it tells the running HudKata
  (SIGHUP), which takes each requests' file by renaming it, makes them as their menu choices would,
  and removes it. Starting at login is the system's own, which the window reads and sets itself.
  HudKata opens one Settings window at a time, and brings it to the front when asked again.

What was weighed against it:

- **Swift everywhere.** The best fit on macOS, and it builds on Linux and Windows too, but X11 and
  D-Bus would go through their C libraries, and DirectComposition, a COM interface, is awkward to
  reach. That cost would last as long as the app does; porting the proof of concept's Swift is paid
  once, and what it found (A2) holds in any language.
- **A Rust core with the macOS driver in Swift.** Each platform at its best, at the cost of a second
  language and a boundary that every macOS feature crosses. It is the fallback should the macOS
  driver go badly in Rust, and three calls show it doesn't; all three work in Rust (`crates/macos`,
  run by the `ci` workflow's `macos` job on an Apple silicon runner):
  - **The still of a window** (`SCScreenshotManager`, A2.4): its answer comes on a thread of
    ScreenCaptureKit's, and is carried back over a channel, with a time limit. The capture takes a
    median of 14 ms, as the proof of concept's does.
  - **An Accessibility observer** (A2.8): its `AXMoved` arrives on the main run loop 1–2 ms after
    the move.
  - **The cursor's private property** (A2.11): looked up at run time and set.
- **Each platform's own language,** with the shared core written three times.
- **Python with PySide6.** Qt gives the overlay, settings window and animation on all three, but
  every system call goes through a binding (PyObjC, `ctypes`, `python-xlib`), and a resident Python
  and Qt cost far more memory than the work needs.

A1.2. **The core and the drivers.** The core holds no platform code: the HUDs and their settings,
the list of windows out of sight (R2.7), each HUD's state (out of sight, on its way in, shown, on its
way out) and what each impulse does in it (R4.10, `toggle.rs`), the clock and easing of a slide
(R4.3, R4.5), turning back (R4.6), the two windows the focus goes back to (R3.3), and the choice of
A1.3. A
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
on Linux's Wayland sessions), not a redraw by HudKata each frame, so a busy HudKata can't make a slide
stutter. X11 has no such animation (A4.1): there HudKata moves the picture itself each frame, the
one platform where it does, and keeps that work small and apart from the rest. Each HUD's picture is
a layer of its own (the core's `LayerRef`), so several move at once (R4.10), and nothing waits on
one: the driver runs it, and the core, which keeps its clock (`slide.rs`), is woken by a timer as it
arrives (`Timer::Arrive`), when what comes of it is done; whatever comes meanwhile is handled as it
comes. Turned back (R4.6), the picture slides back from where it shows, a new animation started
there for the time left. Under reduced motion (R9.1) the picture fades where it is instead, the
same moves with its alpha for its place.

A1.5. **The handover** (R5.3). Sliding out: the overlay shows the picture at the window's frame, the
compositor has drawn it, and only then does the window go out of sight. Sliding in: when the
picture's slide ends, the window is put at its shown frame under it, HudKata reads the frame back
and waits for the window to be drawn there, and then the picture goes. Each driver says how it knows
a frame was drawn (A2.5, A3.6).

A1.6. **Never losing a window** (R2.7, R7.3). Before a window goes out of sight, the driver's way of
bringing it back (its id, its app, the frame, the means used) is written to the list on disk, and
flushed; once it is back, it is crossed off. Starting up, HudKata brings back what the list holds
first.
