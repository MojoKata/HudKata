# R5. Moving the window or a picture of it

R5.1. **Three ways to slide,** best first. For each slide HudKata uses the first that works for the
HUD's window and edge on this platform, with the permissions it has (A1.3):

1. **Moving the window.** The real window moves along the slide, drawn by the system as it goes.
2. **A live picture.** HudKata's overlay shows a live copy of the window, kept up to date by the
   system, and slides that, while the real window is out of sight (R5.2).
3. **A still picture.** HudKata's overlay slides a picture of the window taken as it slid out, while
   the real window is out of sight.

When none works (a still picture needs a permission the user hasn't given, or the picture can't be
taken: its capture fails, then fails again), the HUD shows and hides at once, without a slide, so
its hotkey always does what was asked.

R5.2. **Out of sight.** While a HUD is out, its real window is where the user can't see it, put there
by the least disruptive means the platform has for that window and edge: moved beyond every display,
hidden, or (on macOS) its app hidden. On macOS, a window that isn't its app's only one is parked: as
far beyond the bottom-right corner of the right-most display as the system lets it go, with its app
and other windows left as they are; what the system keeps of it on the display is under the HUD window
(R5.6). If the system moves or resizes a parked window, HudKata puts it back where and as it was
parked once it is still; on Linux, a withdrawn window (below) that its app maps again by itself is
withdrawn again, as it was, once it is still (the owner, Dec 31). While another app's panel holds the keyboard without that app being the
active one (iTerm2's hotkey window), an only window is parked too, its app hidden only once the panel
lets the keyboard go: hiding the active app would make the system activate another, and the panel,
losing the keyboard, would close. When the window of a HUD whose app HudKata hid closes, HudKata
shows the app again. On Linux, which hides no apps, every HUD's window is parked past every display,
at the same corner as on macOS: where the window manager keeps part of a window on the display
(xfwm4 does), what it keeps is that corner's, under the HUD window (R5.6) (Dec 30). It is left out
of the taskbar, the pager and the window switcher while it's there, so nothing lists a window that
can't be seen (the owner, Dec 21). Where the window manager keeps more of a parked window in view
than the HUD window covers there (Openbox keeps more, Muffin and Marco all of it), the window is
withdrawn instead, as its own app would withdraw it, so that no window manager holds it or lists
it. Which window managers do so is found by what they do, never by their names, as HudKata starts
and again whenever the window manager is replaced: with a window of HudKata's own, three quarters
of the usable area of the display the parking corner is on, each way (large, since a window
manager keeping a share keeps the most of the largest window, but not filling the display, which
KWin would take for a window in full screen), mapped straight at the parking spot and parked as a
HUD's window would be, never shown in view first, so no app's window ever shows at the corner
(the owner, Dec 31). Where it shows past the HUD
window, every HUD's window is withdrawn from its very first park, never moved first (the owner,
Dec 31). Where it doesn't, or that isn't found (HudKata's window never managed), each window
parked is moved, then looked at; one HudKata moved and finds still in view, more of it than the
HUD window covers, is withdrawn too, and so is every window parked after it that session, at
once, until the window manager is replaced and found to let a parked window go (the owner,
Dec 31). A withdrawn window slides
in by a still picture (R5.1), taken as it slid out, and is mapped back at its shown frame under the
picture, as it was: its size, its states (maximized, kept on top) and its workspace (the owner,
Dec 31). A window is never minimized, whose animation shows. A2.3, A3.5 and A4 say which means each
platform uses.

R5.3. **The handover.** A picture slide hands over to the real window without a visible step:

- Sliding out, the picture appears exactly over the window, in the same frame, before the window
  goes out of sight.
- Sliding in, the window is put at its shown frame under the picture, and the picture goes once the
  window is drawn there.
- One shadow shows at a time: over the real window the picture shows without its shadow, takes it
  on the moment the window leaves the screen, and drops it the moment the window is back (A2.5).

R5.4. **A picture's freshness.** A live picture is the window as it is now. A still picture is the
window as it was when it last slid out: what the app drew while it was out of sight shows once the
real window takes over at the end of the slide.

R5.5. **The user can choose.** A HUD's settings show the way it slides on this platform, and let the
user pick one further down the list of R5.1 instead (a still picture instead of the window, say).

R5.6. **Under the HUD window.** Where a parked window's corner stays on the display (R5.2), the HUD
window (R10.1) covers it and its shadow, and takes the clicks there, so the parked window can't be
clicked. After a HUD slides in, HudKata gives its window the size it had, whatever changed it
while it was parked.
