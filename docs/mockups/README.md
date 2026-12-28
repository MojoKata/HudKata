# HudKata: mockups

Pictures of what HudKata shows, drawn from code so they can be drawn again. Each folder holds its
`render.py` (Pillow) and what it draws; a change to the requirements that touches what a user sees
changes its mockup in the same change.

| Folder | Shows | Requirements |
|---|---|---|
| [`hud-mode/`](hud-mode/) | The HUD window idle; HUD mode after Cmd, Cmd, its LCARS rings with four HUDs and with twelve; a HUD in view in its frame; the frame's round tab on each edge; the id picker on a HUD just bound | R2.2, R4.9, R10 |
| [`rolodex/`](rolodex/) | The rolodex after the prefix and TAB: six HUDs as cards over the darkened desktop, HUD 1 selected with its id on its HUD tab, larger, pinned so its colors flipped (and a closeup of its card); rolled on to HUD 2, whose window has gone, its app's icon on a navy card, its tab unpinned. Its geometry is the core's (`crates/core/src/rolodex.rs`) | R10.7 |
| [`settings/`](settings/) | The Settings window on Linux, as `crates/app/tests/linux_huds.rs` draws it with KWrite as HUD 1 (`settings.png` and `settings-huds.png` in its results): its Settings tab, the prefix and its side as dropdowns, Start at login and Reduce motion; its HUDs tab, the id picker with HUD 1 chosen, and HUD 1's window, edge, pin, duration, the way it slides, sliding out when the focus leaves, title pattern and starting its app (what the way and the pattern mean, as tooltips); Discard, off, and Close, with nothing changed | R7.2, R3.6, R2.3, R2.4, R4.3, R4.7, R5.5, R9.1 |
| [`dmg-window/`](dmg-window/) | The .dmg's window: HudKata's icon, "Drag" and Applications; the help file and the license (drawn by `packaging/dmg_art.py`, which also draws what is built) | R1.5 |

```sh
python3 docs/mockups/hud-mode/render.py docs/mockups/hud-mode
python3 docs/mockups/rolodex/render.py docs/mockups/rolodex
python3 packaging/dmg_art.py mockup docs/mockups/dmg-window/dmg-window.png
```
