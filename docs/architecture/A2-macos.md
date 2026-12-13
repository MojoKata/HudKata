# A2. macOS

A2.1. **Hotkeys.** Carbon's `RegisterEventHotKey` registers a global hotkey with no permission, and
the app in front never sees the key. macOS 15 refuses a hotkey whose only modifiers are Option, or
Option and Shift, to stop key loggers
([Apple's forums](https://developer.apple.com/forums/thread/763878)), so R3.5 asks for Command or
Control. A `CGEventTap` would allow any key, but needs Input Monitoring, a permission HudKata
otherwise has no use for.

A2.2. **Other apps' windows.** The Accessibility API (`AXUIElement`), with the Accessibility
permission, lists an app's windows and reads and sets their position and size
(`kAXPositionAttribute`, `kAXSizeAttribute`), raises one (`kAXRaiseAction`) and minimizes it
(`kAXMinimizedAttribute`); `NSRunningApplication` activates and hides an app. Its limits shape
HudKata:

- **A move is a request.** Each set is a round trip to the window's app, which moves its own window,
  so a busy or slow app lags or skips moves. Moving a window once a refresh (A1.3, 1) is to be
  measured, and isn't counted on.
- **The menu bar is a wall.** The system keeps a window's top below the menu bar
  ([Electron's report](https://github.com/electron/electron/issues/42104),
  [Mozilla's](https://bugzilla.mozilla.org/show_bug.cgi?id=1303299)), so a window can't slide out of
  the top edge itself: a top-edge HUD slides as a picture. How far a window may go beyond the other
  edges is to be measured.
- **Matching a window.** An Accessibility window and the window id that ScreenCaptureKit and the
  window list use are matched by app, frame and title; the private `_AXUIElementGetWindow`, which
  window managers use for it, isn't relied on.

A2.3. **Out of sight** (R5.2). The means, each to be tried in the proof of concept:

- **Moved beyond the display,** on an edge the system allows (A2.2), when the slide moves the
  window itself;
- **its app hidden** (`NSRunningApplication.hide`), instant and public, but it hides all the app's
  windows, so only for a HUD whose window is its app's only one;
- **minimized**, which plays the Dock's animation to the Dock, and so only when the user has
  turned that animation down, or it can be hidden behind the overlay;
- the system's private calls that set another app's window's alpha or Space need the Dock's own
  connection, which a normal app can't get with System Integrity Protection on, so HudKata doesn't
  use them.

A2.4. **Pictures.** ScreenCaptureKit: `SCScreenshotManager` takes a still of one window (macOS 14),
and an `SCStream` filtered to one window gives a live picture. `CGWindowListCreateImage`, the older
way, is deprecated in macOS 14 and gone in 15. Both need Screen Recording, and macOS 15 asks the user
again each month to keep allowing it
([TidBITS](https://tidbits.com/2024/08/19/apple-reduces-excessive-sequoia-permission-requests-shifts-to-monthly)),
which R8.1 tells the user. Whether a window can be captured once it is out of sight (moved beyond
the display, its app hidden) is to be found; a still is taken while it is still in view, just before
it goes (A1.5).

A2.5. **The overlay.** An `NSPanel` per display: borderless, non-activating, ignoring the mouse, on
every Space and over full-screen apps (`canJoinAllSpaces`, `fullScreenAuxiliary`), at a level above
normal windows and below the menu bar. Its content is a `CALayer` holding the picture, in a layer
that clips to the display, and the slide is a Core Animation animation of its position, which the
window server runs at the display's refresh rate. A `CATransaction` completion says the last frame
was committed (A1.5).

A2.6. **Spaces and full screen.** There is no public way to move another app's window to the Space
the user is on, and the private one no longer works for apps other than the Dock. What a HUD does
when its window is on another Space (R6.3), or when the user is in a full-screen app (R6.4), is for
the proof of concept to find: the overlay can show there, but the real window might not.

A2.7. **Signing.** macOS ties a grant of Accessibility or Screen Recording to the app's signature.
An ad-hoc signature changes with each build, so each update would lose the grants; HudKata is signed
with one identity, kept from release to release (R1.5), and the same holds for builds during
development.

A2.8. **Staying docked** (R2.6). macOS has no way for one app to stop another's window from being
moved or resized. An Accessibility observer on the window (`kAXMovedNotification`,
`kAXResizedNotification`) tells HudKata when it was, and HudKata puts it back on its edge, keeping
a new size. How soon after a drag HudKata can do that without fighting the user's mouse is to be
found.
