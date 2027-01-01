# A4. Linux

A4.1. **X11.** HudKata can do it all itself: the XInput 2 extension's raw key events for the prefix
(R3.6), seen from every window and passed on; `_NET_MOVERESIZE_WINDOW` (EWMH),
or `XMoveWindow`, to move any window, beyond the display if the window manager allows (most do);
unmapping or `_NET_WM_STATE_HIDDEN` for out of sight; and the Composite extension's pixmap of a
window for pictures. Staying docked (R2.6) is as on Windows: HudKata hears the move
(`ConfigureNotify`) and puts the window back on its edge.
[tdrop](https://github.com/noctuid/tdrop) shows any window as a drop-down this way, without the
slide.

- **The slide** is a picture of the window, from the Composite extension, sliding in HudKata's
  overlay (A1.4), as on the Mac: the features to come need the pictures (the owner, Dec 21). X11 has
  no compositor animation, so HudKata moves the picture each frame, timed to the display's refresh;
  the proof of concept finds the cheapest way (a child window of the overlay holding the picture,
  moved each frame, so the X server does the copying), and measures frames on time and the handover.
- **HudKata's own windows** (the overlay, the HUD window and its rings, the labels, the id picker,
  the frames and tabs, the notices) are X11 windows with a 32-bit visual, so they can be clear where
  nothing is drawn, the compositor blending them. HudKata draws them in Rust: `tiny-skia` for shapes,
  `cosmic-text` for text, with the system's fonts, put on the window through `x11rb`. No C library to
  carry in the AppImage (A1.1). Each window has a colormap of its own, for its visual (the overlay's
  picture too, for its window's), and a panel a graphics context; the X server keeps them, and the
  pixmaps and XRender pictures HudKata makes, for as long as HudKata is connected unless they're
  freed. So each is freed once, as its window is destroyed (`Panel::destroy`, `Overlay::destroy`, a
  picture as it's taken away) or as soon as it's no longer needed, and also when making it fails part
  way; HudKata quitting closes its connection, and the X server frees the rest with it.
- **What KWin does** (Plasma 5.24 on X11, `crates/linux/tests/x11_calls.rs`, Dec 21): it moves a
  window wherever it's asked, past every edge of the display, so X11 has no walls (A2.2's macOS
  has); minimizing hides a window and activating it as a pager shows it again, where it was, with the
  focus; the focus goes to another window and back as a pager asks; XInput 2's raw key events show
  Ctrl, Ctrl; and a window's picture through Composite takes about 6 ms in the container.
- **The slide** (`crates/linux/src/slide.rs`, Dec 21): the picture is a child window of the overlay
  whose background is the window's pixmap, so each frame is one move request and the X server copies
  the pixels. A 250 ms slide out of the top and back in ran its 16 frames 16.7 ms apart, the longest
  16.8 ms, in the container. HudKata's own slide moves each HUD's picture, in an overlay of its own,
  a frame at a time as the event loop runs (`step_slides`, the loop woken for the next frame), so
  several move at once (R4.10) and nothing waits on one, and a press turns one back (R4.6) from where
  its picture is. Out of sight, the window is parked past every display rather than
  minimized, its corner at the bottom-right corner of the right-most display, as on the Mac
  (`parking_spot`, Dec 30): KWin lets it go there, wholly past; xfwm4 keeps 29 pixels of a window
  on the display at every edge, so there what it keeps is that corner's, under the HUD window
  (R5.6); Openbox keeps about 67 to 115, and Muffin and Marco all of it, more than the HUD window
  covers, so there it's withdrawn instead (below). Parked, it stays mapped, so its picture is
  current when it slides back in, and no minimize animation can show; while it's there it's left
  out of the taskbar, the pager and the window switcher (`_NET_WM_STATE_SKIP_TASKBAR`, `_SKIP_PAGER`, KWin's
  `_KDE_NET_WM_STATE_SKIP_SWITCHER`), so nothing lists a window that can't be seen, and it comes back
  only through HudKata, as on the Mac (the owner, Dec 21). Staying docked: a window moved is heard
  (`ConfigureNotify` on its frame) and put back.
- **Withdrawn** (R5.2, `crates/linux/src/withdraw.rs`, the core's `places::shows_past_hud_window`,
  Dec 31): where the window manager keeps a parked window in view, more of it than the HUD window
  covers, HudKata withdraws it, as its own app would. Which window managers do is found by what
  they do, with a window of HudKata's own (`withdraw::parked_in_view`), as the driver starts and
  again whenever the window manager is replaced (the root's `_NET_SUPPORTING_WM_CHECK` names
  another window), so no app's window ever shows at the corner: a normal window (it's managed, as
  an app's is), three quarters of the usable area of the display the parking corner is on, each
  way (1440 by 810 on a 1920 by 1080 work area), undecorated
  (`_MOTIF_WM_HINTS`), out of the taskbar and the pager before it's mapped, taking neither clicks
  (an empty input shape) nor the focus (`WM_HINTS` input false, `_NET_WM_USER_TIME` 0), and clear
  where a compositor runs (a 32-bit visual cleared to nothing, `_NET_WM_WINDOW_OPACITY` 0); under
  Openbox, with none, what it keeps shows a moment at the display's corner, once, as HudKata
  starts. Its size is large, as a window manager may keep a share of a window on the display rather
  than a fixed strip: Openbox keeps a tenth of each side (KWrite's 1154 by 673 frame kept 115 by
  67), so a 400 by 300 window kept about 40 by 30, under the HUD window, and answered "move"; of
  1440 by 810 it keeps 144 by 81, wider than the HUD window. But it doesn't fill the display: KWin
  kept an undecorated window the display's size at (0, 0), as a window in full screen, and
  answered "withdraw" (both KWin jobs, run 53058270963); and it's under the four fifths at which
  Mutter's family maximizes a window as it's mapped (CI, Dec 31). It's mapped straight at the parking spot, past the
  corner, its size hints saying the user put it there (`USPosition`, in its gravity's terms, as a
  withdrawn window is placed), never in view first; waited for until it's managed (5 s at most);
  moved there again as a HUD's window is parked; waited for until its frame settles (2 s at most);
  its frame measured against the HUD window's rectangle at the corner, and destroyed; the driver
  logs its size and where its frame settled. Any part of it on a display outside that rectangle, and every HUD's
  window is withdrawn from its first park, never moved first; none, moved. The core asks the
  driver as each window parks (`Driver::parked_in_view`). A "move" isn't trusted whole, since an
  app's window may be of a size HudKata's wasn't, nor is the driver not knowing (its window was
  never managed in time, or no window manager says it runs yet): every window moved to park is
  settled in the corner and measured so, and one shown past the HUD window is withdrawn, and every
  window after it at once, for as long as the driver answers as it did then (a window manager
  replaced and found to answer otherwise ends it). So it is never worse than finding it on an
  app's window. KWin lets a window go wholly past, and xfwm4's 29 pixels are under the HUD
  window, so they never withdraw; Openbox's 115 by 67 is wider than the HUD window's 64, and Muffin
  and Marco keep all of it. #115's two proofs of concept measured what follows under all six window
  managers in CI (KWin 5.24 and 6.6, Muffin, xfwm4, Marco, Openbox), with KWrite, GNOME Text Editor,
  Xed, Firefox and Chromium, each of which lived on, stayed unmapped, never mapped itself again, and
  kept drawing:
  - **Withdrawing** is ICCCM 4.1.4's: the window unmapped, and a synthetic `UnmapNotify` sent to
    the root; every window manager lets it go (it leaves `_NET_CLIENT_LIST`) within about 50 ms,
    waited for 2 s at most, the events read meanwhile so other HUDs' pictures move on (R4.10).
    Letting it go, the window manager reparents it to the root, which puts it on top of every window
    there, HudKata's own too; Marco then stacks a window it raises just above the topmost window it
    knows, which put an app in full screen over the HUD window (CI, Dec 31). So the window,
    unmapped, is put back at the bottom, below HudKata's windows as it was inside its frame, and
    HudKata's own windows are raised again, as they are after a window is mapped back.
  - **What the window manager forgets** is written back on the window once it's let go: its
    `_NET_WM_STATE` and `_NET_WM_DESKTOP`, which all six take off a window they let go, and which
    written back brought back being maximized, kept on top, and on another workspace, under all six.
  - **Its place**: none of the six kept a place set on a withdrawn window as it was mapped again,
    each placing it its own way, but all kept one its size hints said the user set
    (`WM_NORMAL_HINTS`' `USPosition`, which ICCCM has a window manager keep). The place is in the
    terms of the window's own gravity (ICCCM 4.1.2.3, `win_gravity`, north-west unless its hints say
    another): KWrite's (Qt's static gravity) put its client at the point, Xed's, Firefox's and
    Chromium's (north-west) their frame's corner, and GNOME Text Editor, which draws its own title
    bar, has no frame. So the client is placed where its gravity puts the frame at the frame it
    showed, by the frame's decorations as it showed (`client_at`, whose tests hold, for every
    gravity, that the frame lands where it was asked), the app's other hints kept.
  - **Its mark**, `_HUDKATA_WITHDRAWN`: the frame's decorations as it showed, and the app's own size
    hints, which are put back once the window is managed again, the mark then taken off.
  - **HudKata's save-set**: the window is put in it (`ChangeSaveSet`) as it's withdrawn, and taken
    out once it's back. Should HudKata's connection close without bringing it back, by SIGKILL
    too, the X server maps it again by itself, within about 50 ms under all six, where HudKata set
    it, the mark still on it; the next start finds it in the list, unmapped and marked or mapped
    back already, and puts back what withdrawing changed (R2.7).
  - **The slide**: an unmapped window draws nothing, so its live pictures are copied into stills of
    HudKata's before it's unmapped, and its slide in is that still, taken as it slid out (R5.1); at
    the end the window is mapped at its shown frame under the picture, HudKata's own windows raised
    over it again (its window manager stacks a window it maps on top), and waited for until it's
    managed and its frame is there; then the picture goes and the window gets the focus, as from
    parked. Before it's mapped, its user time (`_NET_WM_USER_TIME`, on its user-time window if it
    names one, as Qt's do) is stamped with the X server's time then, read fresh from a connection of
    HudKata's own (a zero-length change of a property of its own window, whose `PropertyNotify`
    carries the server's time): Muffin, as Mutter's family does in its focus-stealing prevention,
    denies the focus to a window mapped with a user time older than the last input it saw, and
    moves one so denied off the focused window, over its `USPosition` (to (148, 395), or centered,
    CI Dec 31). The latest event HudKata saw could be older than that input, so it isn't used but
    should the clock not answer. Muffin still placed one its own way with the fresh time, centered
    (frame y 197 for y 0 asked, run 53068089413), so mapping back keeps its own promise, whatever
    the window manager does: once managed, the window is held at its frame (`withdraw::Holding`),
    looked at every 20 ms and, where it has stopped elsewhere, asked there again by its frame's
    corner, as a pager asks, at most four times, until it has stayed there six looks alike, 3 s at
    most, each ask logged; only within mapping back, before its HUD counts as shown, so it never
    fights a user. Put back to the same place after two asks running, it's given up at once: that
    is the window manager's own constraint, not a placement to undo (Muffin kept a window in a
    work area a panel had shrunk, and one maximized at the display's size, run 53071559700). The
    driver reads X's events between looks, so nothing else waits on it but the core. As a further safety net the core puts the
    window at its frame should it be elsewhere, once mapped and again once it has the focus and is
    in view, before the picture goes, as Muffin moved one a moment after (the driver logs where a
    window mapped back landed when that isn't where it was asked to). Muffin also moved one after
    both looks, while the core was still busy, when a watched window's moves were dropped as
    HudKata's own (CI, Dec 31). So the driver keeps each window's frame as HudKata last left it
    (after its own move or resize, and as it's mapped back), marks a watched window that moves
    while the core is busy, or is mapped back, and once the core is done reports moved each marked
    one that isn't as HudKata left it: the core puts it back on its edge (R2.6), as for any move
    the system makes. No move is lost, and HudKata's own aren't taken for another's. Its frame, which its window manager destroys as it lets it go, is no longer watched
    (nor redirected, under Openbox), and the client is watched for its closing; the core is told it
    is where a parked window would be, past every display; no window manager lists it, so it isn't
    asked to leave the taskbar. A window moved back from past the display (KWin, xfwm4) keeps its
    live slide.
  - **Mapped again by its app** (R5.2): no app measured did, but one may. The driver hears the
    client's own `MapNotify` while it's withdrawn and tells the core it moved (`Event::Moved`), as
    for a parked window the system moves; once it's still, the core withdraws it again, its app's
    size hints kept from its mark. HudKata's own map back (a slide in, quitting, giving it back, a
    start) is never taken for one: the driver knows the window it's mapping back, and a map heard
    after the window is unmapped again is an old one.
- **The ways to slide** (R5.1, R5.5, `crates/linux/src/driver.rs`'s `WAYS`, Dec 23): a live picture,
  the best and the default, the window's own pixmap named through Composite, which follows what it
  draws while it is parked, mapped, past every display, so each slide starts from the window as it
  is then; or a still, chosen for a HUD in Settings, that pixmap copied into one of HudKata's as the
  HUD slides out (`overlay::hold_still`), the window as it was then (R5.4), for an app that draws
  nothing while it can't be seen. A window withdrawn (above) has no live picture: it slides in by a
  still at best, the one taken as it slid out, and the HUD's way is a still while the session
  withdraws. The picture isn't drawn again from the window's pixmap during a slide: what the app
  draws in that time shows once the window takes over.
- **Reduced motion** (R9.1, `crates/linux/src/overlay.rs`, `motion.rs`): the picture fades in
  HudKata's overlay where the window is, with the slide's handover, rather than through
  `_NET_WM_WINDOW_OPACITY` on the window itself, which only some compositors honor and which would
  show the window as it goes out of sight rather than its picture. A picture that may fade (over the
  window as it goes out, or clear where it comes in) is a child window of the overlay's own 32-bit
  visual whose background is a pixmap of HudKata's: XRender composites the window's pixmap into it
  through a mask of one alpha (`Src`), and the child is cleared to draw it again, once a frame, the
  alpha following the core's easing over 100 ms, so the alpha is in the pixels, blended by any
  compositor, and the X server redraws it wherever the child shows, moving with a slide out too.
  The fade steps a frame at a time as the event loop runs, as a slide does, and turns back as one
  does (R4.6): a fade started over one goes on from the alpha last painted.
  The system's setting is KDE Plasma's animation speed: `AnimationDurationFactor` in `kdeglobals`'
  `[KDE]` group, 0 for **Instant**, the user's file (`$XDG_CONFIG_HOME`) over the system's
  (`$XDG_CONFIG_DIRS`); on GNOME (`$XDG_CURRENT_DESKTOP`), `org.gnome.desktop.interface
  enable-animations`, from `gsettings`. inotify on the user's config folder (and on GNOME its
  `dconf` folder) sees each change as it is written, KDE's System Settings renaming a new
  `kdeglobals` over the old; a folder not there yet is watched once it is. The rolodex under
  reduced motion draws its cards in their new places once, with no frames between.
- **The driver** (`crates/linux/src/driver.rs`): the core's `Driver` on these calls. HUD mode, the id
  picker and the rolodex take the keyboard with a grab, so HudKata asks for XInput 2.2, whose raw
  events reach it during its own grab too (2.0's didn't), the X server's times on them, and leaves a modifier's own key presses to the prefix, as
  the Mac never sends them as keys. The prefix's taps are timed by the time the X server stamped
  each key with (its 32-bit milliseconds read as one clock, across their wrap), never by when the
  core gets to it: HudKata draws on the thread that reads the keys, so a sector's label or the rings
  drawn between a tap's press and its release can hold the release back past a tap's 250 ms, and a
  quick Ctrl, Ctrl was missed (linux_huds's "the prefix again closes it", now and then on a busy
  runner, Dec 22). The end-to-end tests' taps are timed by the X server too, XTEST holding each
  event back as asked. A window is known to the core by its client window's X id, which
  lasts as long as the window does. Popup menus (the HUD window's, a sector's, a tab's) are HudKata's
  own panels, navy with a lit row, holding the mouse and keyboard while open: at the mouse, kept in
  the usable part (`_NET_WORKAREA`, a panel's strut left out) of the display under it; if another
  client holds the mouse or keyboard, tried again for 200 ms, then not opened, as a menu that can't
  be closed would stay stuck; and the release of the press that opened it chooses nothing unless the
  mouse moved, as a menu kept on the screen may open under it. The menu bar item's equivalent is a
  tray icon (`crates/linux/src/tray.rs`): a StatusNotifierItem over D-Bus, KDE's own, its menu a
  `com.canonical.dbusmenu` object, registered with the tray's watcher as HudKata starts and again
  whenever one starts (Plasma restarted); its D-Bus library is the `zbus` 5 egui's AccessKit already
  brings, so the build has one. The HUD window, an override-redirect window KWin doesn't keep on
  top, is raised again whenever a desktop's panel (`_NET_WM_WINDOW_TYPE_DOCK`) is mapped or stacked
  over it; another app's window or a notification over the corner stays over it (the owner, Dec 22).
  An app's window filling a display (in full screen, R6.4) stacked over it raises it again too:
  Marco stacks a window it raises just above the topmost window it manages, so under HudKata's
  own, but with no other window to manage (the HUD's own withdrawn) it leaves it where X made it,
  over every window, HudKata's included (linux-wm, Dec 31).
  Scroll Lock or Pause, as the prefix, is grabbed on the root (any modifiers), so no app gets it;
  its press and release come as the grab's own events, as its raw release doesn't while grabbed, and
  XKB's detectable auto-repeat keeps a held key from looking like taps. KWin moves and resizes a
  window a moment after it's asked, and the core reads the frame back at once, as the Mac's calls
  let it: the driver waits for the change, no more than 150 ms (an app may refuse a size). A HUD's
  frame keeps its one panel, moved and drawn again, so a tab being dragged keeps the pointer, and of
  a run of the pointer's moves only the last is taken, as a drag asks for the whole drag so far.
- **The rolodex** (R10.7, `crates/linux/src/rolodex.rs`): `tiny-skia` has only affine transforms, so
  each card is drawn in thin upright strips, about 6 pixels wide, each with an affine map of its own
  from the core's stage (`crates/core/src/rolodex.rs`): a card turned about its upright middle keeps
  its upright lines upright, so a strip's map is exact across and within a fraction of a pixel down,
  and together they make the perspective; each reaches a little over the next, so no seam shows, and
  a card that fades is drawn whole in a scratch pixmap and laid on at its fade once, so the overlaps
  don't show as stripes. Each card's look is made as the rolodex opens, sized as it shows in front:
  its window's picture, made that size on the X server through XRender from the pixmap HudKata
  holds, smoothed by a tent filter as wide as making it smaller needs (`convolution`, `picture.rs`'s
  `tent`), so only the small picture is read and a large window isn't aliased; or its app's icon on
  navy, the one last seen on its window, else, for a launcher not started yet or after a restart, the
  one its desktop file names (`icons.rs`, by the app's desktop entry id or `WM_CLASS`); and a roll is drawn a frame at a time at the overlay's rate (`slide.rs`'s `FRAME`), in one
  canvas and one buffer of the X server's pixels kept while it shows, one chain of frames however
  many rolls. Two override-redirect panels show it: the backdrop, the display's size, black at 55%,
  which the X server fills from its background, so it costs nothing to draw; and the cards' panel
  over it, only as large as the stack can reach, which takes the keyboard with a grab, as the id
  picker does. Both are raised with HudKata's other windows over a desktop's panel mapped while it
  shows, highest of them.
- **The display's scale** (R6.6, `crates/linux/src/scale.rs`, Dec 30): X11 has one scale for the
  whole desktop, which KDE, GNOME and Cinnamon set as `Xft.dpi` among the root window's X resources
  (`RESOURCE_MANAGER`, the text `xrdb` writes): the scale is it over 96, 1 when none is set (or one
  under 96, past 4x, or not a number). The driver reads it as it starts and again when the resources
  change, then tells the core the displays changed. The driver works in points, as the macOS one
  does, so the core's sizes (the HUD window's 64 x 108, the rings, the menus) are the same to the
  eye at any scale: what X gives in pixels (the displays and work area, window frames, the pointer,
  a click's place) is divided by the scale as the driver reads it, and what the core gives (a
  window's place and size, the HUD window's spot, a picture's place in the overlay, a frame, a menu,
  the picker, a notice, the rolodex) is multiplied by it as it goes to X, all through `Scale`, whose
  tests hold that pixels are points times the scale and come back the same. HudKata's own windows
  are drawn at it, not made larger: a `Canvas` (`draw.rs`) is sized in points, its pixmap the scale's
  pixels a point, its shapes drawn through that transform and its text shaped at its size in pixels,
  so at 2x each is as crisp as at 1x; the rolodex's cards' looks are made their size in pixels. At
  1 every conversion is the value itself. The Settings window, egui's on winit, reads `Xft.dpi`
  itself. (KDE's "Force fonts DPI" also sets `Xft.dpi`, and HudKata takes it as the scale too.)
- **The displays** (R6.1, R6.5, `displays` in `crates/linux/src/driver.rs`): RandR's active
  monitors, the main one first, each keyed by its name (its output's, `VNC-0` say), its usable part
  its share of the work area (`_NET_WORKAREA`); none listed, the whole screen. A display plugged in
  or unplugged changes them and, as the desktop grows or shrinks it, the screen's size: RandR's
  screen change (`RRScreenChangeNotify`), which the driver selects and every window manager CI runs
  lets through (#128), has the driver read the root's size again (`X::follow`, Jan 1) and tell the
  core the displays changed, so what's measured against the whole screen (the displays when RandR
  lists none, the area a label, a menu or a slide keeps to when no display is under it) follows it;
  `_NET_WORKAREA` changing tells the core too. The core then docks each shown HUD again, on its
  display or, that one gone, the same edge of the main one, moving the window itself: xfwm4 and
  Openbox leave a window from a display gone barely in view (#128); and parks each parked HUD again
  at the corner the displays have now, so none shows where the old corner was (Jan 1). On CI, two
  displays are TigerVNC's Xvnc's screens, laid out as a VNC viewer lays them out (#128): Xvfb's
  one output can't be two, and RandR 1.5's monitors set on it (`xrandr --setmonitor`) reach
  neither KWin nor Muffin, nor the driver as a screen change.
- **Full screen** (R6.4, `cover` in `crates/linux/src/driver.rs`, Dec 23): a display has an app
  in full screen when KWin has one of its windows so (`_NET_WM_STATE_FULLSCREEN`) on the desktop the
  user is on (its frame mapped), not minimized, its frame filling the display; the front-most of
  them, by `_NET_CLIENT_LIST_STACKING`. A HUD slides in over it, on X11 nothing more than any slide:
  KWin 5.24 and 6.6 (`kwin-x11`) alike keep an active window in full screen in a layer of its own,
  over the panels and every window kept above (`_NET_WM_STATE_ABOVE` included), but only while it,
  or a window transient for it, or one on another display, was the last activated
  (`isActiveFullScreen`); and they stack every window they manage under the override-redirect
  windows, which their compositor paints over all it manages. So HudKata's own windows (the
  overlay's picture, the HUD window and HUD mode's rings, the frames, the rolodex, the notices) show
  over it as over any window; the HUD's window, put under the picture and given the focus as every
  slide in gives it (`_NET_ACTIVE_WINDOW`, as a pager), takes the app out of that layer, so KWin
  stacks the HUD's window over it, and the panels come back over the app while it isn't active;
  sliding out gives the focus back to it (R3.3), which puts it back on top, still in full screen,
  its state never touched. Nothing is asked of KWin that a pager doesn't ask, and no state is set on
  the HUD's window: keeping it above (`_NET_WM_STATE_ABOVE`) is a layer under the active full
  screen's, so it wouldn't do, and putting it in full screen too would change the window. The X11
  calls check it on both (KWrite in full screen; HudKata's window over it, on the screen as the
  compositor drew it; another window given the focus over it, and the focus back), and
  `linux_huds` slides a HUD over KWrite in full screen and out. A KWrite put in full screen writes
  its size down, and the next one opened the display's size, which KWin 5.24 then kept from being
  parked past the display, so the tests' KWrites in full screen keep their settings apart
  (`XDG_CONFIG_HOME`).
- **The first target** is Ubuntu 22.04 with its stock KDE Plasma 5.24, in its X11 session (KWin on
  X11; #54). Its end-to-end tests run in a container, Ubuntu 22.04 with KWin on a virtual display,
  here and on CI's Ubuntu 22.04 runner, as the Mac's run on CI's Mac; what only a real desktop shows
  (the feel, the slide on real hardware) is checked on the owner's machine.
- **The second set-up** is Linux Mint's current release, Mint 27 "Adrien" (on Ubuntu 26.04.1 LTS),
  with the latest KDE Plasma it can run on X11, Plasma 6.6's KWin (`kwin-x11` 6.6.4; #59). Mint has
  no KDE edition: KWin is installed on top, from the Ubuntu archive Mint is built on, with Breeze's
  window decoration (`kwin-style-breeze`), as a KDE desktop has it, so KWin draws its title bars
  there (`_NET_FRAME_EXTENTS`), but not the Plasma desktop (`plasma-desktop`), which nothing tested
  needs. It is the same driver, tested by the
  same tests in a container of Mint's own image (`tests/linux/mint27.Dockerfile`), on CI's
  `linux-mint` job and with `HUDKATA_DISTRO=mint27 scripts/linux.sh`. The AppImage that CI's
  `linux` job builds on Ubuntu 22.04 is started in that same container too (`appimage-mint`).
- **What KWin 6.6 does differently** (Mint 27, the X11 calls, Dec 22): what A4.1 relies on is
  as on 5.24: a window goes wherever it's asked, past every edge; minimizing and activating, the
  focus away and back, XInput 2's raw keys, the picture through Composite (about 11 ms in the
  container), the slide (16 frames 16.7 ms apart, the longest 16.8 ms), parking past the display
  and leaving the taskbar, and staying docked. What differs is the apps: KDE Frameworks 6's
  (KWrite) set no `_NET_WM_ICON`, naming their desktop file instead (`_KDE_NET_WM_DESKTOP_FILE`,
  `_GTK_APPLICATION_ID`), from which Plasma 6's taskbar finds the icon. So HUD mode, which shows a
  HUD's app's icon (R10.3), finds it the same way when the window carries none
  (`crates/linux/src/icons.rs`): the desktop file the window names, or its `WM_CLASS`; its `Icon=`;
  that icon's PNG in the user's icon theme (KDE's `kdeglobals`), Breeze or hicolor, or among the
  `pixmaps`, the largest up to 256 pixels. An icon a theme has only as SVG isn't found: drawing SVG
  needs a library HudKata doesn't carry. KWrite also opens larger (1152 by 648, 60% of the display,
  against 648 by 515 on 5.24), which changes nothing HudKata does.

A4.2. **Wayland.** A Wayland client can't move another client's window or see it, and has no global
hotkeys of its own. So:

- **The prefix** can't come from the GlobalShortcuts portal, which GNOME 48 and KDE Plasma 6 provide
  ([GNOME 48](https://release.gnome.org/48/developers/)) for held shortcuts, not double taps; the
  helper below sees the modifiers' presses inside the compositor and tells the app.
- **The slide** is done by the compositor, through a helper HudKata ships: a GNOME Shell extension,
  which moves the window (`Meta.Window`) and animates its actor with Clutter, and a KWin script for
  KDE. Here the real window slides, drawn by the compositor itself (the first way of R5.1, at its
  best), and the helper also hides it and clips it to its display. The compositor can also refuse
  a move, and a resize on the docked side, so there R2.6 holds fully.
- **The app talks to the helper** over D-Bus: bind the front window, slide this HUD, bring back.
- **Other compositors** get what their own interfaces allow (Sway's and Hyprland's IPC can move
  floating windows), and pictures through the ScreenCast portal with the user's consent; where
  none of it is there, HudKata says so when a HUD is bound.

A4.3. **Knowing a window again** (R2.3). While it lives: on X11 its XID, with `_NET_WM_PID` and the
process's start, as clock ticks since the boot (`/proc/PID/stat`) with the boot's id
(`/proc/sys/kernel/random/boot_id`), never as a time of day: the boot's time of day (`btime`) is
worked out from the clock as it is now, so NTP stepping the clock would move it, and a live process
would look gone. A window left out of sight (R2.7) whose process still owns its XID, with its title,
is that process's though the start should not match. Under KWin the script's `window.internalId`, a UUID, and under GNOME
`Meta.Window.get_id()`, both kept by the compositor, which outlives HudKata. Once it has gone: the app
id or `WM_CLASS`, then `WM_WINDOW_ROLE`, which ICCCM's session management defines for knowing a
window again, then the title, then the last shown frame.

