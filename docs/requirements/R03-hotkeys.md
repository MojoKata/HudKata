# R3. Hotkeys

R3.1. **One prefix,** as tmux has: every key of HudKata's follows it. The prefix is a double tap of
a modifier (R3.6), or a click on the HUD window, its equal (R10.1); it opens HUD mode (R10), and the
keys there (R10.4) do the rest: a HUD's id slides it in or out. HudKata takes no other global
hotkey, so the app in front sees every key it is sent.

R3.2. **The toggle.** A HUD's id in HUD mode does what the HUD's state calls for:

| The HUD is | Its id |
|---|---|
| Out of sight | Slides it in, and gives it the keyboard focus |
| Shown, with the focus | Slides it out, and gives the focus back to the window that had it before |
| Shown, without the focus | Gives it the focus, without moving it |
| On its way in or out | Turns it back, from where it is (R4.6) |

R3.3. **Focus.** A HUD that slides in becomes the front window of its app, and its app the active
one. HudKata keeps two windows to give the focus back to, each taking a move of the focus only once
it has settled (a quarter second), whatever held the keyboard (a panel that takes it without its app
becoming the active one included, as iTerm2's hotkey window does): the **window before HUDs**, the
last focused window that isn't a self-hiding HUD's (one that slides out when the focus leaves it,
R4.7, and isn't pinned); and the **last window of no HUD**, the last focused window that isn't any
HUD's. A HUD told to go by command (its id, Esc, a click on its sector, its card, its line in the
menu, its tab) while it has the focus gives it, as it arrives out of sight, to the window before
HUDs if it hides itself, or to the last window of no HUD if it stays (pinned, or set to stay), if
that window still exists. A HUD going as the focus left it (R4.7), or told to go without the focus,
gives none back, and nor does one going once another HUD has been asked for since (R4.10). Neither
window is ever a HUD's out of sight: when the HUD whose window is the window before HUDs goes, the
window before HUDs becomes the last window of no HUD.

R3.4. **HudKata's keys,** all after the prefix (R10.4):

- a HUD's id, 1 to 9, 0, or A to Z: slides it in or out;
- an arrow: makes the window that had the focus a HUD on that edge, and opens the id picker on it
  (R2.2, R10.6), or moves its HUD there;
- **⌫**: gives that window's HUD back (R2.5);
- **Esc**: slides out the HUD that had the focus, if it is shown, and closes HUD mode (R10.4);
- **TAB**: the rolodex, every HUD as a card, to roll through and choose one (R10.7).

R3.6. **The prefix** is two taps of one modifier, each pressed and let go alone within 250 ms, the
second let go within half a second of the first: **Cmd, Cmd** by default on macOS, and **Ctrl,
Ctrl** on Linux, where a lone tap of Super opens KDE's launcher and a lone Alt shows many apps' menus.
Settings (R7.2) picks the modifier (Cmd, Ctrl or Option on macOS; Ctrl, Super or Alt on Linux) and
its side (left, right, or either, the default); or, on every platform, one tap of **Scroll Lock** or
**Pause** (on a Mac **F14** or **F15**, which a PC keyboard's Scroll Lock and Pause send there and
Apple's extended keyboards label so), pressed and let go within 250 ms with no other key or modifier
with it; or **None** (the owner, Dec 22). A single-tap key is HudKata's alone while it is the prefix:
no app gets it (a key grab on X11, a hot key on macOS). A modifier's double tap drops no key: whatever is typed between, or after, reaches the app in front as
always; HUD mode then takes the keys only because its window takes the keyboard (R10.2). While
secure input is on (a password field has the focus), macOS doesn't show HudKata the taps; a click on
the HUD window still opens HUD mode, and Settings says so beside the double tap (A2.1). A double tap
of Ctrl is macOS's own Dictation shortcut by default on a keyboard without a Globe key, so Settings
warns when Ctrl is chosen; a double tap of Cmd is a Dictation shortcut the user may choose; and some
apps and launchers take a double tap of their own.
