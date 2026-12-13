# R8. Permissions and privacy

R8.1. **macOS.** HudKata needs **Accessibility** to move, hide and focus other apps' windows, and
asks for it when the first HUD is bound. It asks for **Screen Recording** when a HUD first needs a
picture (R5.1), and says that macOS will ask the user again from time to time (A2.4). Without Screen
Recording, a HUD that needs a picture shows and hides at once (R5.1).

R8.2. **Windows.** HudKata needs no permission. It can't move a window of an app running as
administrator while HudKata isn't, so binding one is refused, with that reason (A3.2).

R8.3. **Linux.** In a Wayland session, the desktop asks the user to allow HudKata's hotkeys, and, for
a picture, to let HudKata see the window (A4.2). HudKata's GNOME Shell extension or KWin script is
installed with the user's say-so, and HudKata says which one the session needs.

R8.4. **Pictures stay in memory.** A picture of a window is kept only while its HUD needs it, never
written to disk or sent anywhere, and dropped when the HUD is unbound or HudKata quits.
