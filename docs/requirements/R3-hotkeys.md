# R3. Hotkeys

R3.1. A HUD's hotkey is global: it works whichever app is in front, and the app in front never sees
the key. It is one of two kinds, and the user picks either for each HUD:

- **a held hotkey:** a key pressed with modifiers held, such as Ctrl+Option+Cmd+1;
- **a double-tap chord** (R3.6): tap a modifier, then hold it and press a key, such as Cmd, Cmd+1.

R3.2. **The toggle.** The hotkey does what the HUD's state calls for:

| The HUD is | The hotkey |
|---|---|
| Out of sight | Slides it in, and gives it the keyboard focus |
| Shown, with the focus | Slides it out, and gives the focus back to the window that had it before |
| Shown, without the focus | Gives it the focus, without moving it |
| Sliding | Reverses the slide from where it is (R4.6) |

R3.3. **Focus.** A HUD that slides in becomes the front window of its app, and its app the active
one. A HUD that slides out leaves the focus where it was before the HUD slid in, if that window
still exists, and else with the window under it.

R3.4. **HudKata's own hotkeys,** both set in Settings (R7.2), neither set until the user sets it:

- the **bind hotkey** (R2.2);
- **hide all HUDs**, which slides out every shown HUD at once.

R3.5. **A hotkey the system refuses.** Setting a hotkey that another app holds, or that the system
doesn't allow, is refused at once, with the reason, and the previous hotkey stays. On macOS a held
hotkey needs Command or Control among its modifiers: macOS 15 refuses one whose only modifiers are
Option, or Option and Shift (A2.1). Settings warns about a held hotkey the system already uses, such
as Cmd+` (the next window of the app in front) or Cmd+Shift+3 to 5 (screenshots).

R3.6. **Double-tap chords.** A chord is a tap of a modifier (pressed and let go within 250 ms, with
no key between), then, within 300 ms, the same modifier held while a key is pressed. HudKata takes
the key, so the app in front never sees it; the same combination without the tap first (a plain
Cmd+1) reaches the app as always. While the system's secure input is on (a password field has the
focus, say), chords don't work and held hotkeys do; Settings says so beside a chord (A2.1).
