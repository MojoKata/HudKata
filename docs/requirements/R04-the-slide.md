# R4. The slide

R4.1. **The edge and the display.** Each HUD slides from one edge of one display: the top by
default, or the bottom, left or right. A HUD takes the display its window is on as it is bound (the
one holding most of the window), and keeps it (R6.1); its edges are that display's, so any display
can have HUDs on each of its edges, and nothing needs setting. A right click on its sector in HUD
mode (R10.3) picks another edge, or another display; moving there, a HUD that's out slides in first,
and its window is made no more than 90% of that display's width and height (never larger), then
docked on the new edge.

R4.2. **The path.** Sliding in, the window moves straight from just beyond its edge to its shown
frame (R4.4), along the line square to the edge, and sliding out it goes back the same way. It
doesn't change size on the way.

R4.2.1. The slide is clipped at the edge of the HUD's display: no part of the window shows on a
display beside it, even where that display shares the edge (R6.2).

R4.2.2. At the top edge of a display with a menu bar, the window slides from under the menu bar,
which stays in front of it.

R4.2.3. A HUD slides in over every app's windows, and out from where its window is among them: a window
that covers the HUD covers its slide out too.

R4.3. **Duration and easing.** A slide takes 200 ms by default, and the user can set 0 to 1000 ms
for each HUD; 0 shows and hides it at once. Sliding in eases out (fast, then settling); sliding out
eases in.

R4.4. **Docked.** A HUD always shows docked to its edge: flush with its edge of the display's usable
area (below the menu bar at the top, clear of the Dock on its side; with the Dock hidden, the
display's own edge), centered along it, at the window's own size. It has no other place to show: a slide from an edge only looks right for a
window that comes to rest against that edge. The window keeps the size it had when bound, or that
the user gave it since (R2.6).

R4.5. **Smooth.** A slide draws a frame at each of the display's refreshes, and the window's place
in each frame follows the easing curve from the slide's start time, so a late frame never slows the
slide down. A way of sliding (R5.1) that can't keep up for a window is not used for it.

R4.6. **Reversing.** The hotkey pressed during a slide reverses it from where the window is, taking
the time that is left in proportion to the distance.

R4.7. **Sliding out when the focus leaves.** A shown HUD slides out when the focus leaves its window,
for another of its app's windows or another app, once the focus has settled (a quarter second). That
includes another app's panel taking the keyboard without that app becoming the active one, as
iTerm2's hotkey window does. The HUD window pressed, HUD mode or the id picker (R10.6) taking the
keyboard doesn't count: the HUD stays in view until they close, and the focus is judged then; nor
does the focus moving in the 600 ms after the HUD slid in or the user changed Space, while the
system settles it. A HUD that slides out this way gives no focus back (R3.3): the focus has gone
where the user put it, another HUD brought in over it included (the owner, Dec 22). **Slide out
when the focus leaves** turns it off for a HUD.
Pinning a HUD (R4.9, R10.3) turns it off until the pin is taken away, through every slide in and out
by other means; taking the pin away judges the focus at once.

R4.8. **A picture looks like the window.** When a picture slides (R5.1), it has the window's size,
corners and shadow, so the user can't tell it from the window.

R4.9. **The frame.** A shown HUD has a frame in its color on its three sides away from the display's
edge, and a round tab with its id at a far corner: for the top edge, the bottom right; the left,
the bottom right; the right, the bottom left; the bottom, the top right. The tab is drawn as a
circle, 38 points across (a bold border in the HUD's color, the muted fill, the id
in the bright color), 45 degrees out from the frame's corner, over its curve so there's no gap, and
under the window, which cuts its corner out of it (`docs/mockups/hud-mode`, 6). The cursor over it is
a hand, which grabs as it drags. A right click on the tab opens the same menu as the HUD's
sector (R10.3). A click on the tab (let go within 3 points of where it was pressed) pins the HUD
(R4.7); a click on a pinned HUD's tab takes the pin away and slides the HUD out. A pinned HUD's tab
has its colors flipped: the bright fill, the id in the muted color. The tab is the only way
to resize the window: dragging it moves the window's free sides, the window staying docked; the
window's own edges don't resize it (A2.11). The frame shows only while the HUD's window has the
focus (which another app's panel can take without that app becoming the active one, as iTerm2's
hotkey window does): it goes as the mouse is pressed on another window, or else the moment the focus
leaves, before any slide out (R4.7), and comes back with the focus. A pinned HUD's frame stays without
the focus, just above its own window among the others, so a window in front of the HUD covers its
frame too, and the tab is there to click. The frame goes as the HUD slides out
(`docs/mockups/hud-mode`, 4).
