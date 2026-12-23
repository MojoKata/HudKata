# R2. HUDs

R2.1. A **HUD** is one window bound to a hotkey (R3), an edge (R4.1) and a display (R4.1, R6.1). The user
has as many HUDs as they like, each with its own hotkey. A window is in one HUD at most.

R2.2. **Binding.** The user binds the window that has the focus: in HUD mode, by an arrow key, which
picks the edge it slides on (R10.4). It takes the next free **id**, 1 to 9, then 0, then A to Z (36
HUDs at most), and that id's color, and is docked at once on the HUD's edge of the display it is
on (R4.1, R4.4), and stays shown; the id picker then opens on it, to choose another id (R10.6).
HudKata keeps the frame the window had before it was bound, so giving the HUD back (R2.5) puts the
window there, even after a restart. Letters are typed in either
case and shown in capitals. The colors are six from the LCARS palette, the id in place *n* of that
order taking color (*n* − 1) mod 6, the same in HUD mode, on the frame, on its tab and in the id
picker: blue #5F94D5, amber #E2B149, pale blue #8EB4C8, slate #65809E, rose #BC6D68, grey-blue
#718DA8.

R2.3. **Knowing the window again.** A HUD knows its window in two ways:

- **While the window lives: by the system's own id for it,** and the process that owns it, by its
  process id and when it started (the system reuses process ids). HudKata keeps both in its
  settings (R1.4), so after HudKata quits, is updated or crashes, a HUD takes back exactly its
  window, for as long as that window lives: its `CGWindowID` on macOS (A2.12), its `HWND` on Windows
  (A3.8), its XID on X11, and its id in KWin or Mutter on Wayland (A4.3). A window closed and opened
  again is a new window, with a new id.
- **Once the window has gone** (it was closed, its app quit, the user logged out): **by its
  fingerprint.** The window's app must match: its bundle id on macOS, its executable path on
  Windows, its app id or `WM_CLASS` on Linux. Then the windows of that app are scored, in this
  order, by the strongest hint the platform gives (on macOS the file a document window shows,
  `AXDocument`; on X11 `WM_WINDOW_ROLE`; on Windows the window's class), the title (the very title
  the window last had above one its title pattern, below, stands for; a pattern of wildcards alone,
  such as `*`, stands for any title, so it is no hint), and the window's last shown frame (an app
  that restores its windows puts them back where they were). Every running copy of the app is
  searched, and a minimized window isn't a candidate. The best score wins; of windows that tie, the
  front-most.
- **The title pattern** is learned: from the titles the window shows while bound, HudKata keeps
  what stays the same and makes what changes `*` (having seen `Inbox (3) — Mail` and
  `Inbox (7) — Mail`, `Inbox (*) — Mail`). A title seen once teaches nothing, so the pattern starts
  as that title, and a window bound whose title the pattern doesn't stand for (found by its app,
  document or frame alone) starts it again from its own title, rather than widening it with a title
  the HUD's window may never have had. The user can set it in Settings (R7.2); one set by hand wins
  and is no longer learned over, and emptied there, it is learned again. `*` is any text and `?` one
  character, ignoring case, and the pattern matches the whole title (the owner, Dec 22). A `*`, `?`
  or `\` of the title's own is written `\*`, `\?` or `\\` in the pattern, as it is learned and as it
  may be typed; a `\` before any other character is itself.

R2.4. **A window that has gone.** When a HUD's id (R10.4) finds no window:

- if its app runs and has a window that matches its fingerprint (R2.3), the HUD binds the best one
  and slides it in from its edge, as its id slides any HUD in: its picture taken where it stands,
  the window put out of sight, then slid in;
- else, if the user turned on **Start the app when it isn't running** for this HUD, HudKata starts
  the app and binds its first window that matches, sliding it in once it shows;
- else HudKata shows a short notice saying the window has gone, near the edge it would have come
  from.

R2.5. **Unbinding.** **⌫** in HUD mode on a HUD's window (R10.4), or **Remove from HUD** in the HUD's
menu (R10.3):
the window comes back into view, at the frame it had before it was bound, and is a normal window
again; its id is free.

R2.6. **A shown HUD stays on its edge.** The user uses it as any other window, but it stays docked
(R4.4):

- **It isn't moved.** HudKata keeps the window from being dragged away from its place; where the
  platform can't stop a drag, HudKata puts the window back on its edge when the user lets go.
- **It is resized by its frame's tab** (R4.9), staying docked and centered on its edge, never by its
  own edges; where the platform can't stop a resize by an edge, HudKata puts the window back on its
  edge at its new size. Dragged, the tab changes the window's width and height on every edge; it
  keeps the window at least 160 × 120 points, and at most 90% of its display either way, as a moved
  HUD (R4.1), within the display's usable area (R4.4) (the owner, Dec 22).
- **A drag the system tiles keeps its size.** macOS 15 tiles a window dragged near a display's
  edge (to half the display, say); a HUD's window goes back to its edge at the size it had before
  the drag.

How close each platform comes to this is in A2.8, A3.7 and A4.

R2.7. **Out of sight is remembered.** HudKata writes down each window it puts out of sight, and how
to bring it back, before it does so, and crosses it off once the window is back. A HudKata that
starts and finds the list not empty (it crashed, or the computer lost power) brings each window
still there back into view first.

- **The list** is a file beside the HUDs' (R1.4), `out-of-sight.json`, on Linux one for each X
  display (`out-of-sight_0.json` for `:0`), as a HudKata runs on each, written whole and to the
  disk each time it changes, before the window it adds goes. Each window in it has its process (its
  id, and when it started), the system's id for the window (R2.3), its title, and how to bring it
  back: its app shown again, where HudKata hid the app; moved back to the frame it showed and listed
  again (A4.1), where HudKata parked it; or both, where its app was hidden while it was parked
  (R5.2). A window whose app the user hid isn't in it: HudKata didn't put it out of sight. A window
  the list can't be written for (the disk full, its folder read-only) isn't put out of sight: it
  stays in view, with no slide, and HudKata says why, in a short notice by its edge ("HUD 1: can't
  remember it out of sight: ...").
- **Crossed off** once the window is back: slid in, brought back as HudKata quits (R7.3), given
  back (R2.5); or gone, closed or its app quit.
- **As HudKata starts,** each window in the list whose process still runs is brought back, at the
  frame it showed, or, that frame's display gone, centered on the main display; an app that runs
  still is shown again though its window has gone; what has gone is skipped. The list is then empty,
  and the HUDs are taken back as after any restart (R2.8), each that goes out of sight again
  written down again.

R2.8. **After a restart.** When HudKata starts, each HUD in its settings (R1.4) takes back its window
(R2.3): by the system's id while the window lives; by its fingerprint only on a strong match, the
hint or the last shown frame. A weaker match waits for the HUD's id (R2.4), so a wrong guess never
hides a window the user didn't ask for. Each HUD that has its window then goes out of sight with no
slide (docked first, for its picture), but a pinned one (R4.9), which stays shown at its docked
place, with no slide, and a minimized one, which is left as it is. A HUD whose window isn't found
keeps its id, and waits for it.
