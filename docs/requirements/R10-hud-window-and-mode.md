# R10. The HUD window and HUD mode

R10.1. **The HUD window.** While HudKata runs, the HUD window is on screen: a tab flush with the
bottom-right corner of the right-most display (the one no other display joins), rounded on its open
side (on all four, beside the Dock), dark, with HudKata's own mark (`docs/mockups/hud-mode`, 1). Its size never changes: it is just
large enough to cover the corner of a window parked there, and its shadow (R5.6). Where the Dock lies
over that corner, it sits just above a Dock along the bottom, or just left of a Dock on the right,
and it follows the Dock when the Dock moves, changes size or goes to another display (when the
displays change, and otherwise within 3 seconds, as the system says nothing of the Dock). A click on it
opens HUD mode: it is the prefix's equal (R3.1), and the way in while secure input keeps the double tap
from HudKata. A right click on it opens its menu, with Quit HudKata (R7.3); in HUD mode, it closes
HUD mode first.

R10.2. **Opening HUD mode.** The prefix (R3.6), or a click on the HUD window, opens HUD mode: HudKata
remembers the window that had the focus (whatever held the keyboard, R3.3), and closes an id picker
that is open; the HUD window pops out from its corner into a navy
quarter-disc, 108 points deep, HudKata's mark (orange, as when idle) in its middle; the HUDs' rings
spring out round it (R10.3); and it takes the keyboard, without taking the focus from the app in
front any further than the keys (R10.4).

R10.3. **The HUDs on rings.** In LCARS's style (`docs/mockups/hud-mode`, 2 and 3), the HUDs lie on
rings round the HUD window's corner, each a quarter-circle from 12 o'clock to 9 o'clock, the first
starting at the quarter-disc's edge and each 64 points deep, touching, so they look like one solid
circle reaching the display's edges (or the Dock's). A ring holds as many HUDs as keep their sectors
52 points across at its middle (4, then 6, 8, 10, 11), the rest going to the next ring out, and is
split evenly among them, in id order (R2.2) from 12 o'clock. A HUD's sector is in its color (R2.2), with a
1-point black line between sectors and rings, its app's icon in it, 70% of its depth or
width, whichever is less, and 4 points out from its middle, clear of its id, and its id, in navy,
on its inner edge in the corner nearest 9 o'clock. They spring out as HUD mode opens, each ring 50 ms
after the one inside it, and fade and shrink back over 0.15 s as it closes. The sector under the
mouse brightens, 35% toward white, at once; after the mouse rests on it half a second, its label
shows beside it, above and left of the mouse: a navy pill holding, in the HUD's color, its line in
the menu bar item's menu (R7.1), its id, app and window's title. Once a label shows, moving onto
another sector shows that one's at once. A click on a sector slides its HUD in or out, as its id does (R10.4), going to
its Space if that's another (R6.3.1); a right click
opens the HUD's menu: Left, Top, Right and Bottom, its edge checked, that moves it to another edge
(R4.1); the displays, by name, its own checked, that move it to the same edge of another display
(R4.1), shown when there is more than one; Pin, checked while the HUD is pinned, that pins it (R4.7, R4.9), or, unchecked, only takes
the pin away, the HUD then going as R4.7 has it, and which, unlike the menu's other choices, leaves
HUD mode open; Change id, that opens the id picker on it (R10.6); and Remove
from HUD, that gives it back (R2.5). The round tab of a shown HUD's frame opens
the same menu (R4.9).

R10.4. **The keys in HUD mode.**

| Key | Does |
|---|---|
| 1–9, 0, A–Z | Slides that HUD in or out (R3.2), and closes HUD mode; a letter with Shift is the same; an id with no HUD does nothing, leaving HUD mode open for the right one |
| ↑ ↓ ← → | Makes the remembered window a HUD on that edge: top, bottom, left or right (R2.2, R4.1), and opens the id picker on it (R10.6); if it is a HUD already, moves it there |
| ⌫ or ⌦ | Gives the remembered window's HUD back (R2.5) |
| Esc | Slides out the remembered window's HUD, if it is shown, pinned or not, giving the focus back as its id would (R3.3), or turns it back out on its way in (R4.6); on any other window, only closes HUD mode |
| TAB (Shift+TAB) | Closes HUD mode and opens the rolodex (R10.7) on the card of the HUD shown with the focus (R3.2), either way; with none, on its first card (Shift+TAB, its last); with no HUDs, does nothing, leaving HUD mode open |
| Cmd+Q | Quits HudKata, every HUD back in view first (R7.3) |

Other keys do nothing yet.

R10.5. **Closing HUD mode.** A key of R10.4 that acts, Esc, the prefix again, a click outside the HUD
window, or, opened by the prefix, five seconds since the last key close it: the rings fade back, the HUD window goes back to
its tab, and the focus goes back to the remembered window, unless a HUD slid in, which takes it, or
the remembered window is on another Space, which the user isn't taken back to. A click outside
leaves the focus where the click put it. Opened by a click on the HUD window, HUD mode waits, never
closing by itself; opened by the prefix, it waits too once the mouse comes onto the HUD window or
its rings, the hand having gone to the mouse.

R10.6. **The id picker** (`docs/mockups/hud-mode`, 7). A disc in LCARS's style, 360 points across,
centered on the HUD's window and moved where needed to stay on its display. The digits are in its
navy core, in four rows (0 1, 2 3 4, 5 6 7, 8 9), and the letters on two rings round it, 13 each,
from A at 12 o'clock clockwise, the inner ring first; each id is in its color (R2.2), with navy
between them. The HUD's id has a 2-point border in its color, 60% toward white, and it and its border
pulse together, 0.6 s each way: its fill from 25% darker than its color to 60% toward white, its border
from 60% to 90% toward white. The ids of the other HUDs are dimmed, and can't be picked; an id that
can be picked brightens under the mouse, as a sector does (R10.3).
It takes the keyboard, as HUD mode does (R10.2): an id's key, or a click on the id, gives the HUD that
id and its color, and closes the picker; Enter or Esc closes it, keeping the HUD's id. Opened by an
arrow binding a new HUD (R10.4), it closes by itself after 5 seconds, unless the mouse has moved into
it or near it (its square); opened by **Change id** in the HUD's menu (R10.3, R4.9), it waits, even
through a click elsewhere. As it closes, the focus goes back to the HUD's window, if the HUD is shown.
On a HUD that's out of sight, it opens in the middle of the HUD's display.

R10.7. **The rolodex** (`docs/mockups/rolodex`), as Windows' 3D Alt+Tab shows windows. TAB in HUD
mode (R10.4) closes HUD mode, still remembering the window it was opened from, and shows every HUD as
a card, in id order (R2.2), six at a time, over the display under the mouse, darkened (black at 55%),
the cards centered on it. Each card is turned 28° in true perspective, its right side away, and
stacked in depth, each one behind the one before it further up and to the left; the selected card is
in front, behind it the cards after it, round to the first again. It opens with the card of the HUD
whose window has the focus (the window HUD mode remembered, R10.2) selected, by TAB or Shift+TAB
alike; when that window is no shown HUD's (a HUD out of sight isn't focused, though its window,
parked, may still hold the focus), TAB opens it on the first card and Shift+TAB on the last. A
card is its window's picture: the one taken as it slid out (R5.1), or, for a HUD in view, one taken
as the rolodex opens, kept only while it is open (R8.4); as large as fits a card's box (40% of the
display's width, five-eighths as tall, or less to keep it to 45% of the display's height), its shape
kept, on the box's bottom. A HUD
whose window has gone, or a launcher with none yet (R2.4), shows its app's icon, large, on a navy card
bordered in its HUD's color. The
selected card's HUD id is at the left of its picture, aligned to the picture's bottom: its HUD's own
tab (R4.9), larger (the owner, Dec 28): a circle in the HUD's muted color, bordered in its bright one,
the id bright; the two flipped while the HUD is pinned. Its border and id are as wide and as large,
for its size, as the HUD tab's.

| Key or mouse | Does |
|---|---|
| ↓, TAB, the scroll wheel toward the user | Rolls forward: the next card comes to the front, round from the last to the first, animated (0.25 s, easing out); the card leaving the front fades as it comes in again at the back |
| ↑, Shift+TAB, the scroll wheel away | Rolls back, the same way |
| Enter, or a click on a card | Closes the rolodex, and does what the card's HUD's id does (R3.2): slides it in, out, or gives it the focus; with no window, finds one or starts its app (R2.4) |
| Esc, a click outside the cards, the prefix, or a click on the HUD window | Closes it, the focus back to the remembered window (R10.5) |

Another window taking the keyboard closes it, leaving the focus there; so does anything else of
HudKata's that takes the keyboard or the mouse: a menu, the id picker, a press on a HUD's tab, the
window a HUD waits for (R2.4) sliding in as it comes. One
card doesn't roll. Other keys do nothing. The rolodex waits, never closing by itself.

