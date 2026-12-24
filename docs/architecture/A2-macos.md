# A2. macOS

The measures below come from the macOS proof of concept (`DEVELOP.md`), run on GitHub's Apple
silicon runners: macOS 15, one virtual display of 1024 × 768 points at 60 Hz, with TextEdit, Safari
and an Electron app.

A2.1. **The prefix** (R3).

- **A double tap,** seen by global and local event monitors (`NSEvent.addGlobalMonitorForEvents`, for
  `.flagsChanged` and `.keyDown`), which see other apps' events with Accessibility, and drop nothing:
  a key between the taps, a tap too long, or two different modifiers reset them. A tap is timed by
  the event's own `timestamp` (a hot key's by `GetEventTime`), not by when the core, busy, gets to
  it (as on Linux, A4.1). A `.flagsChanged` event's key code tells the left key from the right
  (`kVK_Command`, `kVK_RightCommand`, and so on), for the side Settings picks. Round 11 opened HUD
  mode with Cmd, Cmd, Ctrl, Ctrl and Option, Option alike, and Ctrl, Ctrl also brought up macOS's
  "Do you want to enable Dictation? … press the Control key twice": on a keyboard without a Globe
  key (the runners'), it is Dictation's default shortcut. Its prompt took the focus, and once
  closed HUD mode as it opened.
- **No global hotkeys.** HudKata registers none (`RegisterEventHotKey` would, with no permission;
  macOS 15 refuses one whose only modifiers are Option, or Option and Shift,
  [Apple's forums](https://developer.apple.com/forums/thread/763878)). The proof of concept also tried
  an event tap (`CGEvent.tapCreate`) that swallowed a chord's key (Cmd, Cmd+1); it worked, near misses
  and all, but HUD mode takes the keys by taking the keyboard (A2.10), so nothing needs swallowing.
- **Secure input:** while it is on, the monitors see no keys, so the double tap stops; a click on the
  HUD window still opens HUD mode, which takes the keyboard as its own window.
- **Listening first:** the monitors, and the handlers of Ctrl+C and of the Settings window's SIGHUP,
  are set up before HudKata starts, as on Linux, so a tap the moment its state shows is seen, and a
  signal while it starts waits for it. Set up after, the huds test's prefix pressed as HudKata's
  restart showed went unseen once on Apple silicon. Listening first didn't end it: in run 51464703694
  (Dec 23) two prefixes after the restart, 30 s apart, went unseen, HudKata noting no prefix at all,
  and the next, once the test had activated TextEdit, was seen; its rerun passed. The cause isn't
  known: the check, failed, now keeps what HudKata noted, the modifiers' changes and keys it last
  saw (the report's `keys`), secure input and the app with the keyboard, so the next one says
  whether the taps reached HudKata.

A2.2. **Other apps' windows.** The Accessibility API (`AXUIElement`), with the Accessibility
permission, lists an app's windows and reads and sets their position and size
(`kAXPositionAttribute`, `kAXSizeAttribute`), raises one (`kAXRaiseAction`), minimizes it
(`kAXMinimizedAttribute`) and hides its app (`kAXHiddenAttribute`, A2.3).

- **A move is cheap, but a request.** A position set took 0.06–0.1 ms for TextEdit and 2.6 ms for
  Safari (median; 4.3 ms p95), and one set a frame kept 16–17 ms frames. Each set is a round trip
  to the window's app, which moves its own window, so a busy app can still lag.
- **No edge lets a window go.** The system keeps a window's top below the menu bar
  ([Electron's report](https://github.com/electron/electron/issues/42104),
  [Mozilla's](https://bugzilla.mozilla.org/show_bug.cgi?id=1303299)); on the left and right it
  stops with 40 points still on the display, and at the bottom with 87 (above the Dock). So on macOS
  no slide moves the window itself: every slide is a picture (R5.1, 3), and the window is put out
  of sight by other means (A2.3).
- **Matching a window.** An Accessibility window and ScreenCaptureKit's window are matched by app
  and frame, among the windows on screen; the private `_AXUIElementGetWindow` isn't relied on.

A2.3. **Out of sight** (R5.2).

- **An app's only window: its app hidden,** through Accessibility (`kAXHiddenAttribute` on the
  app): hidden in 14–90 ms and shown in 20–100 ms, with no animation, and the window comes back
  exactly where it was. `NSRunningApplication.hide()` is refused for another app (it returns false).
  The app's hidden attribute turns true before its window has left the screen (an Electron window
  stayed a few frames), so HudKata waits for the window itself to leave the window list.
- **An only window while another app's panel holds the keyboard: parked, its app hidden later.** A
  non-activating panel (iTerm2's hotkey window) takes the keyboard while the HUD's app stays the
  active one; hiding the active app makes macOS activate another, the panel loses the keyboard, and
  iTerm2 closes its hotkey window then. So the window is parked as one of several is, and its app
  hidden once the watch on the keyboard (A2.11) sees the panel let it go; coming back, the app is
  shown and the window put back at its frame.
- **One window of several: parked in a corner,** under the HUD window (R5.6, R10.1). Its top-left
  goes to the bottom-right corner of the right-most display (where no display joins), and macOS
  holds it short on both axes at once: on the runners' 1024 × 768 display at (984, 681), 40 × 87
  points of it on screen. A window taller than that display's room, coming from another display, is
  instead made to fit it and left at its top, 40 points showing down its whole side; sent to the
  corner again, it goes. So HudKata reads where it went, and sends it again while more shows than
  the HUD window covers. The app isn't hidden, so its other windows stay as they are. The HUD
  window, a panel at the overlay's level, covers that corner and its shadow (or, where the Dock lies
  over the corner, sits beside the Dock: A2.10), and takes the clicks there; it accepts the first
  click, since HudKata is never the active app. macOS sometimes moves a parked window: the HUD hears
  it, as it hears a shown one move (A2.8), and once the window has been still 400 ms puts it back at
  its parked frame. Coming back, the window is put at its frame under the picture, size as well as
  position (on a real Mac a parked window came back shorter): position, size, then position again.
  The window server's bounds say when it is there.
- **Not minimized.** Minimized while its app is hidden, a window plays no animation in the virtual
  runners, but on a real Mac the Dock's genie plays as the app is shown again, worst coming back;
  macOS holds the animation until then, and no public setting turns it off. Minimized in view, it
  plays the genie outright, 540–570 ms out and 530 ms back.
- The system's private calls that set another app's window's alpha or Space need the Dock's own
  connection, which a normal app can't get with System Integrity Protection on, so HudKata doesn't
  use them.

A2.4. **Pictures.** ScreenCaptureKit, with Screen Recording; macOS 15 asks the user again each month
to keep allowing it
([TidBITS](https://tidbits.com/2024/08/19/apple-reduces-excessive-sequoia-permission-requests-shifts-to-monthly)),
which R8.1 tells the user. `CGWindowListCreateImage` is gone in macOS 15.

- **The still,** with the window's own shadow, 1:1: `SCScreenshotManager` with a display filter that
  includes only the window (`SCContentFilter(display:including:)`), over the window's frame and a
  60-point margin for its shadow (`sourceRect`), on a clear background. A still of the window alone
  with its shadow (`desktopIndependentWindow`) comes back squeezed into the window's size (to
  70–79%). A still takes 10–15 ms (median; 31 ms p95), but the first a process takes is slow,
  0.75–1.3 s, while ScreenCaptureKit starts.
- **The background color must be the system's constant** (`CGColor.clear`): a `CGColor` made for the
  configuration was freed before ScreenCaptureKit read it, and crashed it.
- **Only windows in view can be captured.** A capture of a hidden or minimized window never answers;
  nor, after a window is minimized and restored, does one of the stale entry left for it off screen.
  So the still is taken while the window is in view, from windows on screen, and every capture has a
  time limit.
- **A capture waits behind a stream.** While the same process runs an `SCStream`, a still never
  answers, and one that hung holds up the next ones for a while. HudKata runs no stream of its own;
  the proof of concept records its slides only after the picture is taken.
- **No live picture.** A hidden or minimized window can't be captured at all, so there's nothing live
  to show while it is out; the still taken as it goes is the picture (R5.1, 3; R5.4).

A2.5. **The overlay.** An `NSPanel` for each HUD's picture, over its display: borderless, non-activating, ignoring the mouse, on
every Space and over full-screen apps (`canJoinAllSpaces`, `fullScreenAuxiliary`), covering the
display below the menu bar, at the level just below the Dock's: above other windows, below the menu
bar and the Dock, as a real window is. (Above the Dock, a picture covered the Dock's edge where the
real window lies under it.) Its content view's layer clips to the panel, so a picture slides out
from under the menu bar (R4.2.2) and under the Dock. Sliding out (R4.2.3), the panel is at the normal
level instead, ordered just above the HUD's window by its number (`order(.above, relativeTo:)`, which
takes another app's window), so it lies under whatever covers that window. The picture is a `CALayer`, and the slide a Core
Animation animation of its position, run by the window server: about 60 frames a second on the
runners' 60 Hz display. Each HUD's panel slides on its own, so several move at once (R4.10), and
nothing waits on one: the app's event loop runs on, and a timer tells the core it has arrived.
Turned back (R4.6), the running animation is taken off with the layer left where its presentation
shows it, and the new one starts from there.

- **The handover can't be seen.** The picture without its shadow over the window changed 0–8
  pixels (frames compared at 256 wide, below the menu bar) for TextEdit, Safari and Electron; over
  ten toggles, Safari's handovers changed none at all, both ways.
- **One shadow at a time.** The picture with its shadow over the window doubles the shadow (330–1,450
  pixels at each handover). So over the window the picture shows without its shadow, cut from the
  still; it takes the shadow on the moment the window leaves the screen, and drops it the moment
  the window is back, both seen in the window list by the window's number
  (`CGWindowListCopyWindowInfo`). TextEdit's swap changed 20 pixels; Electron's changed about 1,300
  within the window, a difference between its picture and the window that the final look is to
  find.
- **What the system changes:** the menu bar, as the hidden app's name gives way to the next app's,
  and the title bars of the windows that turn active or inactive with it. That is the system's, and
  not the HUD's to hide.
- **Reduced motion** (R9.1): the same picture, fading instead of sliding. Accessibility can't set
  another app's window's alpha (and the private call that can needs the Dock's connection, A2.3),
  so what fades is HudKata's own picture of it, with the same handover as a slide: going out, the
  picture over the window, the window out of sight under it, then the picture's layer's opacity
  animated to clear where the window was; coming in, the picture clear where the window comes,
  its opacity animated to whole, then the window back under it and the picture gone. Core Animation
  runs it, 100 ms, easing as the slide would, and it turns back as a slide does (R4.6): the running
  animation taken off with the opacity its presentation shows, a new one started from there in the
  share of 100 ms the alpha left is. The system's setting is
  `NSWorkspace.accessibilityDisplayShouldReduceMotion`, read as HudKata starts and again at each
  `NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification`, and told to the core
  (`crates/macos/src/monitors.rs`). The rolodex under reduced motion lays its cards out in their new
  places at once, with no frames between.

A2.6. **Spaces and full screen.** There is no public way to move another app's window to the Space
the user is on, and the private one no longer works for apps other than the Dock. So a HUD's window
stays on its own Space (R6.3.1). Nor can it go to a full-screen app's Space, which is that app's
alone, so with one on its display a HUD shows on its own Space instead, the user taken there (R6.4).
That is built, and waits on the owner's Mac to show it works
([#39](https://github.com/MojoKata/HudKata/issues/39), #48's 24.3).

- **Whether a window is on the user's Space:** it is in the window server's on-screen list
  (`CGWindowListCopyWindowInfo`), by its number, or else by its app and frame. A press slides a shown
  HUD out only then. Otherwise it raises the window and activates its app, and macOS goes to its
  Space. Sliding in from another Space does the same, the picture staying over the display (the
  overlay is on every Space) until the window is on the screen under it.
- **Going to another Space** (`activeSpaceDidChangeNotification`), a shown HUD's window no longer on the
  screen: its frame, whose panels are on every Space, is hidden, and the window is parked on its own
  Space (A2.3) with no slide (R6.3.2). It is parked even as its app's only window: Accessibility lists
  an app's windows on the user's Space alone, so whether it has others isn't known, and hiding the app
  would hide them. The picture for its next slide in is of the window alone, without its shadow.
- **Closing HUD mode** gives the focus back only to a window on the user's Space, as activating its app
  would go to another.
- **An app in full screen** (R6.4, `cover` in `crates/macos/src/driver.rs`): a display shows one
  when the window server's front-most app window on it (level 0, not HudKata's, its middle on the
  display) is of an app Accessibility says has a window there in full screen (`AXFullScreen`), on a
  Space of its own: the app's own word, never the window's size, so a window an app makes fill the
  display some other way (a full screen of its own, on the desktop's Space) isn't one, and a HUD
  slides over it as over any window. With one on its display, a HUD's id, sending it in from out of
  sight, takes the user to the HUD's own Space: an only window, out of sight with its app hidden, is
  parked first (A2.3), so its app can be shown there with the window still out of sight; then the
  window is raised and its app activated, and macOS goes to its Space, the user there once the
  window is on the screen (1.5 s at most). The picture slides in there, the overlay being on every
  Space. Told to go by command, the HUD gives the focus back to the app in full screen (R3.3), and
  macOS takes the user back to its Space. Not there in time, the notice says Mission Control keeps
  the HUD on another Space (R6.4.1), and the HUD stays out of sight.
- **Over the display** (R6.4, `cover`): a display an app has captured (`CGDisplayIsCaptured`, which
  Apple marks deprecated with nothing in its place), or a window above HudKata's own level (just
  below the Dock's, A2.5) covering it that isn't the system's own (the Dock draws itself in one
  display-sized window at its level, A2.10; nor the Window Server's, Control Center's, Notification
  Center's): nothing of HudKata's shows over it, so a HUD's id there shows R6.4.1's other notice.

A2.7. **Signing.** macOS ties a grant of Accessibility or Screen Recording to the app's signature.
An ad-hoc signature changes with each build, so each update would lose the grants; HudKata is signed
with one identity, kept from release to release (R1.5), and the same holds for builds during
development.

- **A grant for an old signature stays listed, checked,** and the new build is asked again: turning
  it off and on keeps the old signature. `tccutil reset Accessibility <bundle id>` and
  `tccutil reset ScreenCapture <bundle id>` (or the list's **−**) clear it, and the app asks afresh.
- **Development builds** (the `dev` draft, and HudKata-POC's `poc`, DEVELOP.md) are signed with a self-signed
  certificate, "HudKata Dev (CI)" (SHA-256 `145B30D7…44200BE1`, valid to Dec 12 2031), held in the
  repository's secrets (`HUDPOC_SIGNING_P12`, `HUDPOC_SIGNING_PASSWORD`). It was made on a
  development machine and every copy there destroyed, so it is for development only: a release is
  signed with an identity the owner makes and holds (a Developer ID, which also spares the first
  start's **Open Anyway**), and the first build signed with it asks for the grants once more. A
  self-signed certificate isn't a trusted identity, so `codesign` finds it by its SHA-1 in a
  keychain made for the step.
- **A fork's pull request** gets no secrets, so its build is signed ad hoc.

A2.8. **Staying docked** (R2.6). macOS has no way for one app to stop another's window from being
moved or resized. An Accessibility observer on the window (`kAXMovedNotification`,
`kAXResizedNotification`, on the main run loop) tells HudKata when it was; once the mouse is up and
the window has been still for 400 ms, HudKata puts it back on its edge.

- A drag by the title bar, by the docked side and by another side each ended docked: a resize from
  the docked top edge (the window's top moved 60 points down) went back up at its new height; a
  resize from the right went back to center at its new width.
- **Tiling.** macOS 15 tiles a window dragged near a display's edge, and a docked window starts
  there: a title-bar drag of a top-docked window was tiled to the display's right half. Its size is
  set after the drag ends, so HudKata waits 400 ms of stillness (150 ms was too soon), and a drag
  that began as a move and changed the size gets the size from before (R2.6).
- A synthetic drag doesn't show as a pressed button (`NSEvent.pressedMouseButtons`), so the wait is
  for stillness as well as for the mouse.

A2.9. **The event loop.** Hotkeys and observers arrive through AppKit's event loop, so `NSApp.run()`
is called from plain top-level code, and the work runs as tasks on the main actor inside it. Called
from inside Swift's async `main`, which holds the main queue, nothing queued on the main queue ever
runs.

A2.10. **The HUD window and HUD mode** (R10).

- **Two panels** at the overlay's level, on every Space: the HUD window (`NSPanel`, non-activating,
  its `canBecomeKey` true), a square as deep as the tab is tall in HUD mode, so the tab can become
  its quarter-disc, from the tab's bottom right (its layers' anchor); and, over the quarter of the
  display it opens onto, the rings' panel. That panel takes clicks only on a sector (its view's
  `hitTest` finds the sector by radius and angle from the corner, so clicks elsewhere pass through),
  accepts the first click, and, being borderless, never takes the keyboard. A click there slides that
  HUD; a right click pops up an `NSMenu` of the four edges and Remove from HUD.
- **Quitting:** HudKata is never the active app, so its menu's Cmd+Q never reaches it; HUD mode's
  panel, holding the keyboard, takes Cmd+Q itself, and quits as the menu does (every HUD back in
  view, R7.3). A right click on the HUD window pops up an `NSMenu` with Quit HudKata.
- **Another edge** (R4.1): the HUD's display follows its edge (the main display for the top and the
  bottom, the left-most or right-most for the sides), and so does its overlay, which covers that
  display; its window's size is capped to 90% of that display before it docks there.
- **The HUD window's place:** a fixed 64 × 108 points (a parked window's 87 points and shadow) in the
  bottom-right corner of the right-most display, unless the Dock lies over that spot. The Dock is
  found through Accessibility, as its bar, the Dock app's list (`AXList`), with its place and size,
  which show the display it is on, its side and its reach. Not from the window list: the Dock draws
  itself in one display-sized window at its level. Nor from the screen's visible frame, which takes
  off the Dock's height or width whether or not the Dock reaches the corner, and only on the Dock's
  display. Over the spot, the HUD window goes just above a Dock along the bottom, or just
  left of one on the right. An answer that fails, or has no bar (the Dock restarting, busy, or
  between layouts as it changes), is unread, not hidden: the Dock is taken as last seen, each call
  waiting half a second at most; unless the corner's display keeps no room for a Dock along its
  bottom or sides (its visible frame short of its frame there by `places::DOCK_LEAST`, 12 points, or
  more), when none is there. That an auto-hidden Dock keeps fewer points than that, and a shown one
  more, is reasoned, not measured: a real Mac's check (#48's checklist). It is placed again when the displays change
  (`didChangeScreenParametersNotification`), and when a look every 3 seconds finds the Dock moved.
- **Taking the keyboard without the focus:** HUD mode makes the HUD window the key window
  (`makeKeyAndOrderFront`); being non-activating, it takes the keys without making HudKata the active
  app, so the app in front stays in front. It closes when it stops being key (a click elsewhere), and
  gives the focus back to the window remembered at Cmd, Cmd (Accessibility's focused window of the
  focused app). A press on the HUD window gives it the keyboard before HUD mode opens, so there the
  window is the frontmost app's focused one.
- **Drawing:** the mark, the quarter-disc and the sectors are Core Animation shape layers
  (`CAShapeLayer`) with paths, so their curves are smooth at any scale; a sector is two arcs round the
  corner, filled, with a 1-point black stroke that neighbors share. The pop, the mark moving into the
  disc (its path animated: the same path, moved and scaled), and the rings springing out are
  `CASpringAnimation`s; going back, an ease-in fade. The app's icon is `NSRunningApplication.icon`.
- **The rolodex** (R10.7, `crates/macos/src/rolodexui.rs`): a key panel, as the id picker's, over
  the display under the mouse, its layer black at 55%, holding a Core Animation layer per card with
  a `CATransform3D` the core makes (`crates/core/src/rolodex.rs`): the turn, the place in depth and
  the perspective (`m34`, from the eye 2.2 boxes in front of the display) in one matrix, about the
  middle of the card's box, so Core Animation draws it in true perspective. Its picture is the
  window alone, cut from its still as the overlay cuts it. A roll is laid out a frame at a time, 60
  a second, as the core's roll has it, rather than left to Core Animation, which would tween the
  matrices themselves and not move a card along its path; a card leaving the front fades in a second
  layer of its own as it comes in at the back. Its keys, clicks and scroll wheel are posted, the
  wheel toward the user rolling forward whichever way the system is set to scroll
  (`isDirectionInvertedFromDevice`), as on X11, and a scroll sideways nothing; its panel resigning
  the keyboard closes it.

A2.11. **The frame** (R4.9). Four small panels, about the overlay's level: one over each of the
window's three free edges, straddling it where macOS's resize zones are, so the window's own edges
can't be dragged; and the tab, whose right click pops up the HUD's menu, as its sector's, whose
click (let go within 3 points of the press; a drag past them resizes, and nearer, the window isn't
touched) pins the HUD or takes the pin away, and whose
drag sets the window's size through Accessibility (the size it had when the tab was grabbed and the
whole drag since, as an app rounds its window's size, and a drag added a point at a time lost the
fractions; away from the tab's corner; twice the drag along the edge, the window staying centered on
it), within the display's visible part. The tab is a level above the strips, as a press on a panel
brings it in front of the others at its level, and a pressed strip then took the tab's presses. One
line, open on the docked side, is drawn whole in each strip, which shows its part, so its rounded
corners are never cut where strips meet. It is above every window, not only the HUD's: macOS
attaches a window to another only within one app, and an order just above another app's window lasts
until that window is next brought forward. So it goes as soon as another window is coming to the
front: a global monitor of mouse presses hides it when the front window under the pointer is neither
the HUD's, a sheet or menu of its app, the menu bar nor the Dock. The monitor hears the press as the
window's app does, so the frame can still show over that window: for about 33 ms on the runners (two
frames), against 167 ms when only the focus moving hid it. The tab is round: its panel is clear, its
layer masked (even-odd) by the window's rounded rect, so it seems to lie under the window, and its
view takes clicks only inside the circle and outside the window. Cursor rects work only in the
active app's key window, and HudKata is never the active app, so the cursor (a hand on the tab,
grabbing as it drags; the arrow over a strip) is set by a tracking area that works always, as the
mouse enters and moves. The window server ignores a cursor set by an app that isn't the active one
unless its connection has the private property "SetsCursorInBackground"; HudKata sets it, looked up
at run time (no public way exists), so a macOS without it only loses the cursor. The strips are 1%
opaque: macOS passes a click on a window's fully clear pixels through to the window under it, and a
clear strip let the window be resized by its own edge. They follow the window as it is resized and
redocked, and go as it slides out. Being above every app's windows, they go too the moment the
window loses the focus (its app's focused-window, deactivated and activated notifications; and,
while the HUD is in view, a look four times a second at the app Accessibility's system-wide element
says has the keyboard, since another app's non-activating panel, such as iTerm2's hotkey window,
takes it with no notification from the HUD's app; HudKata's own panels don't count), so another
app's window never shows under a frame that isn't its own, nor has its clicks taken by the strips;
they come back with the focus. A pinned HUD's frame doesn't go: at the press on another window, or
the focus leaving, its panels go to the windows' level, ordered just above the HUD's window
(`order(.above, relativeTo:)` with its window number: the strips, then the tab above the front one),
so the window coming forward covers them as it covers the HUD. That order lasts only until the HUD's
window is brought forward, which gives it the focus, and the frame goes above every window again.
A press on one of them brings it in front of its level's windows, so each is ordered back as it is
let go.

A2.12. **Knowing a window again** (R2.3, R2.8).

- **While it lives:** its `CGWindowID` (`kCGWindowNumber`), which the window server gives a window
  when it's made and doesn't reuse soon, and its process: the pid and the process's start time
  (`sysctl` with `KERN_PROC_PID`, `p_starttime`), as a pid alone may be another process's after a
  restart. HudKata finds the number in `CGWindowListCopyWindowInfo` with `.optionAll` (a window on
  another Space, or of a hidden app, is listed too), then its Accessibility window among the app's by
  frame (A2.2). A window parked in the corner, or of a hidden app, is out of sight already, as a
  crash left it (R2.7).
- **Once it has gone:** the app's bundle id, then `AXDocument`, the file URL a document window shows
  (TextEdit, Preview, Xcode), then the title, then the last shown frame. A window that is closed and
  opened again has a new number, but the same document.
- **Seeing it go:** `kAXUIElementDestroyedNotification` on the window, and
  `NSWorkspace.didTerminateApplicationNotification` for its app.

