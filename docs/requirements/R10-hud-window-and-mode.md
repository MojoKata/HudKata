# R10. The HUD window and HUD mode

R10.1. **The HUD window.** While HudKata runs, the HUD window is on screen: a tab flush with the
bottom-right corner of the right-most display (the one no other display joins), rounded on its open
side, dark, with HudKata's own mark (`docs/mockups/hud-mode`, 1). Its size never changes: it is just
large enough to cover the corner of a window parked there, and its shadow (R5.6). Where the Dock lies
over that corner, it sits just above a Dock along the bottom, or just left of a Dock on the right,
and it follows the Dock when the Dock moves, changes size or goes to another display. A click on it
opens HUD mode: it is the prefix's equal (R3.1), and the way in while secure input keeps the double tap
from HudKata. A right click on it opens its menu, with Quit HudKata (R7.3).

R10.2. **Opening HUD mode.** The prefix (R3.6), or a click on the HUD window, opens HUD mode: HudKata
remembers the window that had the focus; the HUD window brightens to orange and pops up 20% in size,
from the display's corner; the HUDs pop out of it (R10.3); and it takes the keyboard, without taking
the focus from the app in front any further than the keys (R10.4).

R10.3. **The HUDs as teardrops.** Each HUD is a teardrop with its tip at the HUD window: filled with a
muted shade of the HUD's color, a thick border in the bright one, its app's icon filling the round
end, and its number, in the bright color, in the tapered end toward the HUD window
(`docs/mockups/hud-mode`, 5). They lie round the HUD window from 12 o'clock to 9 o'clock, in number
order, close together and as close to the HUD window as they fit, no tip reaching under it: up to 4
on one arc, evenly from end to end; 5 to 9, the first 4 on an inner arc and the rest on an outer
one, each outer tip in a gap of the inner arc or at its ends. They stay above a Dock along the
bottom, which draws over them (`docs/mockups/hud-mode`, 2 and 3). They spring out as HUD mode opens and fall back into the HUD window as it closes. A click on
a teardrop slides its HUD in or out, as its number does (R10.4); a right click opens the HUD's menu,
of Left, Top, Right and Bottom, its edge checked, that moves it to another edge (R4.1). The tab of a
shown HUD's frame opens the same menu (R4.9).

R10.4. **The keys in HUD mode.**

| Key | Does |
|---|---|
| 1–9 | Slides that HUD in or out (R3.2); a number with no HUD does nothing |
| H | Makes the remembered window a HUD (R2.2), on the top edge; if it is a HUD already, gives it back (R2.5) |
| ↑ ↓ ← → | Makes the remembered window a HUD on that edge: top, bottom, left or right (R4.1); if it is a HUD already, moves it there |
| Esc | Closes HUD mode |
| Cmd+Q | Quits HudKata, every HUD back in view first (R7.3) |

Other keys do nothing yet.

R10.5. **Closing HUD mode.** A key of R10.4, Esc, the prefix again, a click outside the HUD window, or
five seconds without a key close it: the teardrops fall back, the HUD window dims and shrinks back,
and the focus goes back to the remembered window, unless a HUD slid in, which takes it.
