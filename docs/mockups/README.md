# HudKata: mockups

Pictures of what HudKata shows, drawn from code so they can be drawn again. Each folder holds its
`render.py` (Pillow) and what it draws; a change to the requirements that touches what a user sees
changes its mockup in the same change.

| Folder | Shows | Requirements |
|---|---|---|
| [`hud-mode/`](hud-mode/) | The HUD window idle; HUD mode after Cmd, Cmd, with four HUDs and with nine; a HUD in view in its frame; a teardrop before and after its number moved into its taper; the frame's round tab on each edge | R4.9, R10 |
| [`dmg-window/`](dmg-window/) | The .dmg's window: HudKata's icon, "Drag" and Applications; the help file and the license (drawn by `poc/packaging/dmg_art.py`, which also draws what is built) | R1.5 |

```sh
python3 docs/mockups/hud-mode/render.py docs/mockups/hud-mode
python3 poc/packaging/dmg_art.py mockup docs/mockups/dmg-window/dmg-window.png
```
