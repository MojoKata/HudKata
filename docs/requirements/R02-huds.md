# R2. HUDs

R2.1. A **HUD** is one window bound to a hotkey (R3), an edge (R4.1) and a display (R6.1). The user
has as many HUDs as they like, each with its own hotkey. A window is in one HUD at most.

R2.2. **Binding.** The user binds the window that has the focus: in HUD mode, by an arrow key, which
picks the edge it slides on (R10.4). It takes the next free name, 1 to 9 then a to z (35 HUDs at
most), and its color, and
slides to its docked place on the HUD's edge (R4.4), and stays shown. The colors are six from the
LCARS palette, HUD *n* taking color (*n* − 1) mod 6, the same in HUD mode, on the frame and on its tab:
blue #5F94D5, amber #E2B149, pale blue #8EB4C8, slate #65809E, rose #BC6D68, grey-blue #718DA8.

R2.3. **Knowing the window again.** While the window lives, HudKata follows it by the system's own
id for it. Once it has gone (its app quit, or HudKata restarted), the HUD finds it again by its app
and its title: the app's bundle id on macOS, its executable path on Windows, its app id or
`WM_CLASS` on Linux; and a title pattern, by default any title.

R2.4. **A window that has gone.** When the HUD's hotkey finds no window:

- if its app runs and has a window that matches (R2.3), the HUD binds that one and slides it in;
- else, if the user turned on **Start the app when it isn't running** for this HUD, HudKata starts
  the app and binds its first window that matches, sliding it in once it shows;
- else HudKata shows a short notice saying the window has gone, near the edge it would have come
  from.

R2.5. **Unbinding.** **⌫** in HUD mode on a HUD's window (R10.4), or **Remove from HUD** in the HUD's
menu (R10.3):
the window comes back into view, at the frame it had before it was bound, and is a normal window
again; its number is free.

R2.6. **A shown HUD stays on its edge.** The user uses it as any other window, but it stays docked
(R4.4):

- **It isn't moved.** HudKata keeps the window from being dragged away from its place; where the
  platform can't stop a drag, HudKata puts the window back on its edge when the user lets go.
- **It is resized on its other sides.** The user can resize the window on every side but the one
  against the edge, and HudKata keeps the size; where the platform can't stop a resize on that
  side, HudKata keeps the window against its edge, at its new size.
- **A drag the system tiles keeps its size.** macOS 15 tiles a window dragged near a display's
  edge (to half the display, say); a HUD's window goes back to its edge at the size it had before
  the drag.

How close each platform comes to this is in A2.8, A3.7 and A4.

R2.7. **Out of sight is remembered.** HudKata writes down each window it puts out of sight, and how
to bring it back, before it does so, and crosses it off once the window is back. A HudKata that
starts and finds the list not empty (it crashed, or the computer lost power) brings each window
still there back into view first.
