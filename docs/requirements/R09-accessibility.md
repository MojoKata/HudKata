# R9. Accessibility

R9.1. **Reduced motion.** When the system's reduce-motion setting is on, or HudKata's own **Reduce
motion** (R7.2), a HUD fades in and out in 100 ms where it is, instead of sliding.

Built (Dec 23, [#57](https://github.com/MojoKata/HudKata/issues/57)):

- **The system's setting** is macOS's Reduce motion (System Settings › Accessibility › Display); on
  Linux, KDE Plasma's animation speed at **Instant**, or, on GNOME, its animations turned off. A
  change takes effect at once.
- **HudKata's own Reduce motion** on reduces motion whatever the system says; off, HudKata follows
  the system.
- **The fade** is 100 ms whatever the HUD's duration (R4.3), easing as its slide would; a HUD whose
  duration is 0 still shows and hides at once, as it has no motion to reduce. Its window's picture
  fades out where the window was, or in where the window comes, never past the edge, and the window
  is put out of sight or back under it, as in a slide (R5.3).
- **Reversing** (R4.6): a fade reverses as a slide does: the HUD's id, its sector, its card or its
  line in the menu pressed during it sends it back from the alpha it has, in the share of 100 ms
  the alpha back is; Esc reverses only a fade in; what waits for a slide's end waits for a fade's.
- **The rolodex** (R10.7) doesn't turn: a roll puts the cards in their new places at once.

R9.2. **The keyboard and screen readers.** Every control of the menu and the Settings window can be
reached and used with the keyboard, and has a name that screen readers read.

R9.3. **The keys are the user's.** HudKata takes no key from another app: its one global key, the
prefix (R3.6), is a double tap that drops nothing, and its modifier and side can be changed, or the
double tap turned off, in Settings (R7.2), for an assistive tool that needs it; the HUD window opens
HUD mode by a click as well.
