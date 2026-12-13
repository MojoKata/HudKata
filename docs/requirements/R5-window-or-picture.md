# R5. Moving the window or a picture of it

R5.1. **Three ways to slide,** best first. For each slide HudKata uses the first that works for the
HUD's window and edge on this platform, with the permissions it has (A1.3):

1. **Moving the window.** The real window moves along the slide, drawn by the system as it goes.
2. **A live picture.** HudKata's overlay shows a live copy of the window, kept up to date by the
   system, and slides that, while the real window is out of sight (R5.2).
3. **A still picture.** HudKata's overlay slides a picture of the window taken as it slid out, while
   the real window is out of sight.

When none works (a still picture needs a permission the user hasn't given), the HUD shows and hides
at once, without a slide.

R5.2. **Out of sight.** While a HUD is out, its real window is where the user can't see it, put there
by the least disruptive means the platform has for that window and edge: moved beyond every display,
hidden, or (on macOS) its app hidden. On macOS, a window that isn't its app's only one is parked: as
far beyond the bottom-right corner of the right-most display as the system lets it go, with its app
and other windows left as they are; what the system keeps of it on the display is under the HUD tab
(R5.6). A window is never minimized, whose animation shows. A2.3, A3.5 and A4 say which means each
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

R5.6. **The HUD tab.** Where a parked window's corner stays on the display (R5.2), a small tab covers
it, and its shadow: flush with the display's edges and rounded on its other side, on the system's
HUD material, it shows the HUD's app's icon and a chevron to the edge the HUD slides from, clear of
the Dock where the Dock lies over the corner. It takes the clicks there, so the parked window can't
be clicked; a click on it slides the HUD in, as its hotkey does; hovering it names the HUD and its
hotkey. With several HUDs parked, one tab shows them all: the latest one's icon and how many, opening
into a column of their icons on hover.
