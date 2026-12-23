# HudKata: requirements

HudKata turns any app's window into a heads-up display (a **HUD**). A global hotkey slides the
window in from an edge of its display (the top by default; the bottom, left or right if the user
chooses), and the same hotkey slides it back out of sight. It works with any app on macOS, Windows
and Linux, without that app's help. Where the system lets HudKata move the window itself, the window
slides. Where it doesn't, HudKata slides a picture of the window in its own overlay while the real
window is kept out of sight, then puts the real window where the picture ends.

These files say what HudKata is and does. Why a part of it is built the way it is, where that takes
more than a sentence, is in the [architecture](../architecture/README.md); where the build stands is
in [`DEVELOP.md`](../../DEVELOP.md).

**How the requirements are organised.** Each section below has a file of its own. A section's items
are numbered within it: `R4.2` is item 2 of the slide's section, and `R4.2.1` item 1 under R4.2. A
reference names an item by its id.

1. **Lasting ids.** Section ids (R1, R2, …) and their items (`R4.2`, `R4.2.1`) are never renumbered
   or reused: a new section or item takes the next free number, and one that is removed leaves its
   number unused.
2. **Splitting a section.** A section file that grows past 500 lines becomes a folder,
   `RN-name/README.md`, that keeps the section's introduction and a table of its first-level items,
   each in a file of its own named by its id (`R4.02-name.md`). References do not change.
3. **A statement, not a changelog.** The requirements say what HudKata is and does, in the present
   tense, and carry no dates, versions or status of their own; git holds their history, and
   `DEVELOP.md` says where the build stands.
4. **Questions, gaps and other issues** are the repository's GitHub issues, cited by number and
   linked: `[Q#n]` a question waiting on a decision, `[G#n]` a gap (a part not yet specified or
   built), `[#n]` any other issue. An answered question's answer goes into its section, and the
   issue is closed.
5. **Names that sort.** A file or folder is named by its id with each number zero-padded to the
   width of the largest among its siblings, so a listing sorts by id. When a new sibling needs
   another digit, they are all renamed. Only names are padded: ids and references never are.

## Principles

These hold everywhere, and a section that seems to break one is wrong.

1. **It looks like the window moves.** Whatever the platform allows, the user sees one window slide
   in or out, smoothly, at the display's refresh rate: never a jump, a flash, a second copy, or the
   system's own minimize animation.
2. **Any window, no help asked.** HudKata needs nothing from the app it slides: no plugin, setting or
   cooperation. An app whose window can't be made a HUD is refused when it is bound, with the reason.
3. **Instant.** A slide starts within 50 ms of the hotkey, and is over in the time the user set
   (R4.3).
4. **Never lose a window.** Whatever happens (HudKata quits or crashes, a display goes away, the app
   hangs), every window HudKata put out of sight comes back into view, on a display, at a size the
   user can use.
5. **Private and offline.** Pictures of windows stay in HudKata's memory: they are never written to
   disk or sent anywhere. HudKata never goes online.
6. **Only the permissions it uses.** HudKata asks for a permission when a HUD first needs it, says
   why, and works with what it is given, falling back to what the permissions it has allow (R5.1).

## Sections

| Id | Section | What it covers |
|---|---|---|
| **R1** | [Platform and architecture](R01-platform-and-architecture.md) | Platforms, one app and no service, one HudKata at a time, local data, distribution |
| **R2** | [HUDs](R02-huds.md) | What a HUD is and its id, binding a window, knowing it again, a window that has gone, unbinding, staying docked, after a restart |
| **R3** | [Hotkeys](R03-hotkeys.md) | One prefix, as tmux has; the toggle, focus, HudKata's keys, the prefix (a double tap of Cmd, Ctrl or Option) |
| **R4** | [The slide](R04-the-slide.md) | Edges, the path and its clip, duration and easing, docking, turning back, sliding out when the focus leaves, the frame, several at once |
| **R5** | [Moving the window or a picture of it](R05-window-or-picture.md) | The three ways to slide, out of sight, the handover, a picture's freshness, under the HUD window |
| **R6** | [Displays and desktops](R06-displays-and-desktops.md) | Which display, shared edges, Spaces and virtual desktops, full-screen apps, displays that go away |
| **R7** | [Menu, settings and quitting](R07-menu-settings-quitting.md) | The menu bar or tray item, the Settings window, quitting |
| **R8** | [Permissions and privacy](R08-permissions-and-privacy.md) | What each platform asks the user for, and where pictures go |
| **R9** | [Accessibility](R09-accessibility.md) | Reduced motion, the keyboard and screen readers |
| **R10** | [The HUD window and HUD mode](R10-hud-window-and-mode.md) | The HUD window in the corner, Cmd, Cmd, the HUDs on LCARS rings, the keys, closing, the id picker, the rolodex |
