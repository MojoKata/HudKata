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

R6.4. **Full-screen apps.** A HUD slides in over an app in full screen, on the display that app fills,
where the platform allows; where it doesn't, the HUD's hotkey shows a short notice instead. Over it,
the HUD takes the focus as any HUD sliding in does, and sliding out gives the focus back to the app
(R3.3), which is left in full screen as it was. A2.6 and A4.1 say what each platform allows.

R6.4.1. The notice, by the HUD's edge of that display, says "HUD 1 can't slide in over a full-screen
app", and the HUD stays out of sight. A HUD whose window had gone (R2.4) is bound to the window found
again where it stands, with the same notice.

R6.5. **A display that goes away.** When a display is unplugged, its shown HUDs move to the same edge
of the main display, and its HUDs that are out of sight come in there next time. Plugged back in,
the display has its HUDs again.
