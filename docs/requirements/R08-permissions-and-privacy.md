# R8. Permissions and privacy

R8.1. **macOS.** HudKata needs **Accessibility** to move, hide and focus other apps' windows, and
**Screen Recording** for its pictures (R5.1; every slide on macOS needs one, and the permission
takes effect only once HudKata starts again). So it asks for both together as it starts, when
either is missing: one alert, with a button to each one's place in System Settings, that says to
turn HudKata on in both and open it again, and that macOS will ask the user again from time to time
whether to keep allowing Screen Recording (A2.4); then it quits. If Screen Recording is lost later
(that reminder declined), a HUD shows and hides at once (R5.1) instead of failing.

R8.2. **Windows.** HudKata needs no permission. It can't move a window of an app running as
administrator while HudKata isn't, so binding one is refused, with that reason (A3.2).

R8.3. **Linux.** In a Wayland session, the desktop asks the user, for a picture, to let HudKata see
the window (A4.2). HudKata's GNOME Shell extension or KWin script is
installed with the user's say-so, and HudKata says which one the session needs.

R8.4. **Pictures stay in memory.** A picture of a window is kept only while its HUD needs it, never
written to disk or sent anywhere, and dropped when the HUD is unbound or HudKata quits.
