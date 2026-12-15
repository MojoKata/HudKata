# R6. Displays and desktops

R6.1. **Which display.** A HUD slides in on the display it was on when it slid out, by default, or,
if the user chooses, on the display with the pointer. A window too big for that display is resized
to fit it as it slides in; no other window is resized.

R6.2. **Shared edges.** Where the HUD's edge is shared with another display (a display above another,
say), the slide is clipped to the HUD's own display (R4.2.1), so the window seems to come out from
the edge between them.

R6.3. **Spaces and virtual desktops.** A HUD slides in on the Space (macOS) or virtual desktop
(Windows, Linux) the user is on, and the user stays there. A2.6 says what macOS allows.

R6.3.1. On macOS, a HUD's window stays on its own Space. Sliding in from another Space takes the user
to it; pressed again there, it slides out.

R6.3.2. A HUD in view when the user goes to another Space is put away there: out of sight at once, with
no slide, as there's no seeing one.

R6.4. **Full-screen apps.** A HUD slides in over an app in full screen, on the display that app fills,
where the platform allows; where it doesn't, the HUD's hotkey shows a short notice instead.

R6.5. **A display that goes away.** When a display is unplugged, its shown HUDs move to the main
display, and its HUDs that are out of sight come in on the main display next time.
