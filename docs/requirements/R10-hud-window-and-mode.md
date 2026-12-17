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
remembers the window that had the focus; the HUD window pops out from its corner into a navy
quarter-disc, 108 points deep, HudKata's mark (orange, as when idle) in its middle; the HUDs' rings
spring out round it (R10.3); and it takes the keyboard, without taking the focus from the app in
front any further than the keys (R10.4).

R10.3. **The HUDs on rings.** In LCARS's style (`docs/mockups/hud-mode`, 2 and 3), the HUDs lie on
rings round the HUD window's corner, each a quarter-circle from 12 o'clock to 9 o'clock, the first
starting at the quarter-disc's edge and each 64 points deep, touching, so they look like one solid
circle reaching the display's edges (or the Dock's). A ring holds as many HUDs as keep their sectors
52 points across at its middle (4, then 6, 8, 10, 11), the rest going to the next ring out, and is
split evenly among them, in name order from 12 o'clock. A HUD's sector is in its color (R2.2), with a
2-pixel black line between sectors and rings, its app's icon in it, 70% of its depth or
width, whichever is less, and 4 points out from its middle, clear of its name, and its name, in navy,
on its inner edge in the corner nearest 9 o'clock. They spring out as HUD mode opens and fade back
as it closes. A click on a sector slides its HUD in or out, as its name does (R10.4), going to
its Space if that's another (R6.3.1); a right click
opens the HUD's menu: Left, Top, Right and Bottom, its edge checked, that moves it to another edge
(R4.1); Pin, checked while the HUD is pinned, that pins it (R4.7, R4.9), or, unchecked, only takes
the pin away, the HUD then going as R4.7 has it; and Remove from HUD, that gives it back (R2.5). The round tab of a shown HUD's frame opens
the same menu (R4.9).

R10.4. **The keys in HUD mode.**

| Key | Does |
|---|---|
| 1–9, a–z | Slides that HUD in or out (R3.2); a name with no HUD does nothing |
| ↑ ↓ ← → | Makes the remembered window a HUD on that edge: top, bottom, left or right (R2.2, R4.1); if it is a HUD already, moves it there |
| ⌫ | Gives the remembered window's HUD back (R2.5) |
| Esc | Closes HUD mode |
| Cmd+Q | Quits HudKata, every HUD back in view first (R7.3) |

Other keys do nothing yet.

R10.5. **Closing HUD mode.** A key of R10.4, Esc, the prefix again, a click outside the HUD window, or
five seconds without a key close it: the rings fade back, the HUD window goes back to its tab,
and the focus goes back to the remembered window, unless a HUD slid in, which takes it, or the
remembered window is on another Space, which the user isn't taken back to.
