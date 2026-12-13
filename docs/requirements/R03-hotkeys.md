# R3. Hotkeys

R3.1. A HUD's hotkey is global: it works whichever app is in front, and the app in front never sees
the key. There are two ways to a HUD:

- **HUD mode** (R10): Cmd, Cmd, then the HUD's number;
- **a held hotkey:** a key pressed with modifiers held, by default Ctrl+Option+Cmd and the HUD's number,
  which works while secure input is on, when HUD mode can't open (R10.2).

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

R3.4. **HudKata's own keys:**

- **Cmd, Cmd** opens HUD mode (R10.2), on unless turned off in Settings (R7.2);
- **binding** the window in front, or giving it back: H in HUD mode, or held, Ctrl+Option+Cmd+H by
  default (R2.2, R2.5);
- **hide all HUDs**, which slides out every shown HUD at once, set in Settings, none until the user
  sets it.

R3.5. **A hotkey the system refuses.** Setting a hotkey that another app holds, or that the system
doesn't allow, is refused at once, with the reason, and the previous hotkey stays. On macOS a held
hotkey needs Command or Control among its modifiers: macOS 15 refuses one whose only modifiers are
Option, or Option and Shift (A2.1). Settings warns about a held hotkey the system already uses, such
as Cmd+` (the next window of the app in front) or Cmd+Shift+3 to 5 (screenshots).

R3.6. **Cmd, Cmd** is two taps of Cmd, each pressed and let go alone within 250 ms, the second begun
within half a second of the first. It drops no key: whatever is typed between, or after, reaches the
app in front as always; HUD mode then takes the keys only because its window takes the keyboard
(R10.2). While secure input is on, macOS doesn't show HudKata the taps, and the held hotkeys go on
working; Settings says so beside Cmd, Cmd (A2.1).
