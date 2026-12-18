# A3. Windows

A3.1. **The prefix** (R3.6). A low-level keyboard hook (`SetWindowsHookEx`, `WH_KEYBOARD_LL`) sees
each modifier's press and release, left and right apart, in every app, and passes every key on; the
HUD window then takes the keys as the foreground window.

A3.2. **Moving other processes' windows.** `SetWindowPos` moves any top-level window of a process
at HudKata's integrity level or lower, fully beyond every display if asked. A window of a process
running as administrator can't be moved by a HudKata that isn't (User Interface Privilege
Isolation), so binding one is refused (R8.2). HudKata moves with `SWP_ASYNCWINDOWPOS` and
`SWP_NOACTIVATE`, so a hung app can't stop HudKata. Under the Desktop Window Manager a move doesn't
make the app redraw, so moving the window once a refresh is expected to be smooth; that is to be
measured.

A3.3. **The live picture.** A DWM thumbnail (`DwmRegisterThumbnail`) draws a live copy of another
window into HudKata's window, composed by DWM, with no permission and no capture border. Whether it
stays live while the window is beyond the display is to be found.

A3.4. **Still pictures.** `PrintWindow` with `PW_RENDERFULLCONTENT`, or Windows.Graphics.Capture,
which draws a yellow border around a captured window unless the user allows it to be left out
([`IsBorderRequired`](https://learn.microsoft.com/en-us/uwp/api/windows.graphics.capture.graphicscapturesession.isborderrequired)).

A3.5. **Out of sight** (R5.2). Moved beyond every display, which keeps the window's taskbar button
and its place in Alt+Tab. `ShowWindow(SW_HIDE)` removes both, and some apps don't expect it from
outside. Cloaking a window (`DWMWA_CLOAK`) is refused for a window of another process
([reported](https://kiwix.lema.org/stackoverflow.com_en_all_2023-11/questions/55273112/dwmsetwindowattribute-does-not-work-with-dwmwa-cloak)).

A3.6. **The overlay.** A layered, topmost window that takes no clicks or focus
(`WS_EX_TRANSPARENT`, `WS_EX_NOACTIVATE`), with a DirectComposition visual holding the picture,
animated by DirectComposition; `DwmFlush` says a frame was drawn (A1.5).

A3.7. **Staying docked** (R2.6). Stopping another process's window from moving would mean injecting
code into that process (a hook on its `WM_WINDOWPOSCHANGING`), which HudKata doesn't do. A WinEvent
hook (`EVENT_SYSTEM_MOVESIZEEND`) tells HudKata when the user lets go of a move or resize, and HudKata
puts the window back on its edge, keeping a new size.

A3.8. **Knowing a window again** (R2.3). While it lives: its `HWND`, with its process's id and
creation time (`GetProcessTimes`), as an `HWND` and a pid can be reused. Once it has gone: the
executable's path, then the window's class (`GetClassName`), and for a packaged app its
`AppUserModelID`, then the title, then the last shown frame.

