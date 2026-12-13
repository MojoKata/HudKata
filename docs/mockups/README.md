# HudKata: mockups

Pictures of what HudKata shows, drawn from code so they can be drawn again. Each folder holds its
`render.py` (Pillow) and what it draws; a change to the requirements that touches what a user sees
changes its mockup in the same change.

| Folder | Shows | Requirements |
|---|---|---|
| [`hud-mode/`](hud-mode/) | The HUD window idle; HUD mode after Cmd, Cmd, with four HUDs and with eleven; a HUD in view in its frame | R4.9, R10 |

```sh
python3 docs/mockups/hud-mode/render.py docs/mockups/hud-mode
```
