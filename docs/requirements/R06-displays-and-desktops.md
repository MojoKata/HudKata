# R6. Displays and desktops

R6.1. **Which display.** A HUD slides on its own display (R4.1): the one its window was on as it was
bound, or the one its menu moved it to. HudKata knows the display again after a restart, and when
it is unplugged and plugged back. Each slide in checks that the window fits the display's usable
area (R4.4), and a window too big for it is resized to fit as it slides in; no other window is
resized.

R6.2. **Shared edges.** Where the HUD's edge is shared with another display (a display above another,
say), the slide is clipped to the HUD's own display (R4.2.1), so the window seems to come out from
the edge between them.

R6.3. **Spaces and virtual desktops.** A HUD slides in on the Space (macOS) or virtual desktop
(Windows, Linux) the user is on, and the user stays there. A2.6 says what macOS allows.

R6.3.1. On macOS, a HUD's window stays on its own Space. Sliding in from another Space takes the user
to it; pressed again there, it slides out.

R6.3.2. A HUD in view when the user goes to another Space is put away there: out of sight at once, with
no slide, as there's no seeing one. On macOS it is parked (R5.2) even when it's its app's only
window, as an app can't be hidden from another Space; a minimized window is left as it is.

R6.4. **Full-screen apps.** A HUD comes in with an app in full screen on its display as the platform
allows, takes the focus as any HUD sliding in does, and, told to go, gives the focus back to the app
(R3.3), which is left in full screen as it was. What covers its display is looked at only as a HUD
starts in from out of sight (R4.6). A2.6 and A4.1 say what each platform allows.

- **On Linux** (X11), it slides in over the app, docked against the work area, on the display the
  app fills.
- **On macOS,** an app in full screen (one Accessibility says is, `AXFullScreen`) has a Space of its
  own, where no other app's window goes: the HUD's id takes the user to the HUD's own Space and
  slides it in there; told to go, it gives the focus back to the app, which takes the user back to
  the app's Space. Where the HUD's Space can't be reached, its id shows the notice (R6.4.1) instead.
- **On macOS,** a window above HudKata's own covering the display, or a display an app has captured
  (a game, a presentation), shows nothing of HudKata's over it: the HUD's id there shows a notice
  (R6.4.1) instead.

R6.4.1. **The notices.** Where a HUD can't come in, a notice by the HUD's edge of that display says
why, with its id, and the HUD stays out of sight: "HUD 1 can't slide in over a full-screen app:
Mission Control keeps it on another Space", or, under a window over the display, "HUD 1 can't show
over this app". A HUD whose window had gone (R2.4), its window found again under a window over the
display, is bound to it where it stands, with the notice.

R6.5. **A display that goes away.** When a display is unplugged, its shown HUDs move to the same edge
of the main display, and its HUDs that are out of sight come in there next time. Plugged back in,
the display has its HUDs again. A display the system still lists for a while after it has gone counts
as gone: a window an app opens where it was is docked on the main display (the owner, Dec 28).

R6.6. **The display's scale.** HudKata's own windows (the HUD window, HUD mode, the id picker, the
rolodex, the menus, the frames and the notices) are the same size to the eye at the scale the
desktop sets: on macOS, each display's backing scale; on Linux (X11), the desktop's scale, `Xft.dpi`
over 96, as KDE, GNOME and Cinnamon set it, one for every display (none set, 1). They are drawn at
it, crisp, not made larger: on a 2x desktop the HUD window is 64 x 108 points, 128 x 216 pixels.
Window frames, the displays and the pointer are measured in those points (the owner, Dec 30).
