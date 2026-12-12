# R4. The slide

R4.1. **The edge.** Each HUD slides from one edge of its display: the top by default, or the bottom,
left or right.

R4.2. **The path.** Sliding in, the window moves straight from just beyond its edge to its shown
frame (R4.4), along the line square to the edge, and sliding out it goes back the same way. It
doesn't change size on the way.

R4.2.1. The slide is clipped at the edge of the HUD's display: no part of the window shows on a
display beside it, even where that display shares the edge (R6.2).

R4.2.2. At the top edge of a display with a menu bar, the window slides from under the menu bar,
which stays in front of it.

R4.3. **Duration and easing.** A slide takes 200 ms by default, and the user can set 0 to 1000 ms
for each HUD; 0 shows and hides it at once. Sliding in eases out (fast, then settling); sliding out
eases in.

R4.4. **Where a HUD shows.** Each HUD shows either:

- **where the user left it** (the default): the frame the window had when it last slid out, or
  when it was bound; or
- **docked**: flush with its edge, across the whole display along it, and as deep into the display
  as the user set (half of it by default). The window is resized to that frame when it is bound and
  when the setting changes.

R4.5. **Smooth.** A slide draws a frame at each of the display's refreshes, and the window's place
in each frame follows the easing curve from the slide's start time, so a late frame never slows the
slide down. A way of sliding (R5.1) that can't keep up for a window is not used for it.

R4.6. **Reversing.** The hotkey pressed during a slide reverses it from where the window is, taking
the time that is left in proportion to the distance.

R4.7. **Hiding when the focus leaves.** With **Slide out when I click elsewhere** turned on for a
HUD (off by default), the HUD slides out when another window takes the focus.

R4.8. **A picture looks like the window.** When a picture slides (R5.1), it has the window's size,
corners and shadow, so the user can't tell it from the window.
