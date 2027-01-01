//! The connection to the X server, the root window, the display's size, and the atoms HudKata uses.

use x11rb::connection::Connection;
use x11rb::protocol::xproto::Window;
use x11rb::rust_connection::RustConnection;

use crate::hudwindow::Icon;

/// The atoms HudKata uses (EWMH and ICCCM), each named as the X server has it.
#[allow(missing_docs, reason = "the macro's own items: each atom is its name")]
mod atoms {
    x11rb::atom_manager! {
        pub Atoms: AtomsCookie {
            _NET_CLIENT_LIST,
            _NET_CLIENT_LIST_STACKING,
            _NET_WORKAREA,
            _NET_CURRENT_DESKTOP,
            _NET_ACTIVE_WINDOW,
            _NET_WM_PID,
            _NET_WM_NAME,
            _NET_WM_ICON,
            _NET_FRAME_EXTENTS,
            _NET_MOVERESIZE_WINDOW,
            _NET_WM_STATE,
            _NET_WM_WINDOW_TYPE,
            _NET_WM_WINDOW_TYPE_DOCK,
            _NET_WM_WINDOW_TYPE_SPLASH,
            _NET_WM_WINDOW_TYPE_DIALOG,
            _NET_WM_WINDOW_TYPE_UTILITY,
            _NET_WM_STATE_HIDDEN,
            _NET_WM_STATE_FULLSCREEN,
            _NET_WM_STATE_SKIP_TASKBAR,
            _NET_WM_STATE_SKIP_PAGER,
            _KDE_NET_WM_STATE_SKIP_SWITCHER,
            _NET_SUPPORTING_WM_CHECK,
            _KDE_NET_WM_DESKTOP_FILE,
            _GTK_APPLICATION_ID,
            _NET_WM_DESKTOP,
            _HUDKATA_WITHDRAWN,
            _MOTIF_WM_HINTS,
            _NET_WM_WINDOW_TYPE_NORMAL,
            _NET_WM_WINDOW_OPACITY,
            _NET_WM_USER_TIME,
            _NET_WM_USER_TIME_WINDOW,
            WM_CHANGE_STATE,
            WM_STATE,
            UTF8_STRING,
        }
    }
}
pub use atoms::Atoms;

/// An X11 session: its connection, root window, size and atoms.
pub struct X {
    /// The connection.
    pub conn: RustConnection,
    /// The root window of the default screen.
    pub root: Window,
    /// The screen's width and height, in pixels.
    pub size: (u16, u16),
    /// The atoms.
    pub atoms: Atoms,
    /// The apps' icons found through their desktop files (`crate::icons`), by the names looked up,
    /// so each is read once.
    pub(crate) icons: std::sync::Mutex<std::collections::HashMap<Vec<String>, Option<Icon>>>,
    /// The screen's number, for the selections named by it (`_NET_WM_CM_S0`).
    pub screen: usize,
    /// The windows HudKata has redirected itself, with no compositing manager to (`crate::picture`),
    /// so each is asked once.
    pub(crate) redirected: std::sync::Mutex<std::collections::HashSet<Window>>,
}

/// Why an X call failed.
pub type Error = Box<dyn std::error::Error>;

/// Whether `e` can carry a new size of the screen whose root is `root`: RandR's screen change
/// (`RRScreenChangeNotify`, which RandR sends on every change of the screen's size, and which every
/// window manager CI runs lets through, #128), or the root's own `ConfigureNotify`, for a client
/// that hears the root's structure. The size itself is read from the root, not the event: RandR's
/// event gives it unrotated.
pub fn resizes_screen(root: Window, e: &x11rb::protocol::Event) -> bool {
    use x11rb::protocol::Event as E;
    match e {
        E::RandrScreenChangeNotify(s) => s.root == root,
        E::ConfigureNotify(c) => c.window == root,
        _ => false,
    }
}

impl X {
    /// The screen's 32-bit TrueColor visual, for windows that are clear where nothing is drawn.
    pub fn argb_visual(&self) -> Option<x11rb::protocol::xproto::Visualid> {
        let screen = self
            .conn
            .setup()
            .roots
            .iter()
            .find(|s| s.root == self.root)?;
        screen
            .allowed_depths
            .iter()
            .filter(|d| d.depth == 32)
            .flat_map(|d| d.visuals.iter())
            .find(|v| v.class == x11rb::protocol::xproto::VisualClass::TRUE_COLOR)
            .map(|v| v.visual_id)
    }

    /// The screen's size read again from the X server (the root's geometry), where `e` can carry a
    /// new one ([`resizes_screen`]): a display plugged in or unplugged makes the screen larger or
    /// smaller (R6.5), and what's measured against the whole screen (the displays when RandR lists
    /// none, the area a label or a menu keeps to, where a parked window goes) follows it. Whether
    /// it changed.
    pub fn follow(&mut self, e: &x11rb::protocol::Event) -> bool {
        use x11rb::protocol::xproto::ConnectionExt as _;
        if !resizes_screen(self.root, e) {
            return false;
        }
        let Some(g) = self
            .conn
            .get_geometry(self.root)
            .ok()
            .and_then(|c| c.reply().ok())
        else {
            return false;
        };
        std::mem::replace(&mut self.size, (g.width, g.height)) != (g.width, g.height)
    }

    /// Connects to `$DISPLAY`.
    pub fn connect() -> Result<Self, Error> {
        let (conn, screen) = x11rb::connect(None)?;
        let s = &conn.setup().roots[screen];
        let (root, size) = (s.root, (s.width_in_pixels, s.height_in_pixels));
        let atoms = Atoms::new(&conn)?.reply()?;
        Ok(Self {
            conn,
            root,
            size,
            atoms,
            icons: Default::default(),
            screen,
            redirected: Default::default(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::resizes_screen;
    use x11rb::protocol::Event;
    use x11rb::protocol::randr::ScreenChangeNotifyEvent;
    use x11rb::protocol::xproto::ConfigureNotifyEvent;

    const ROOT: u32 = 0x1e3;

    fn screen_change(root: u32) -> Event {
        Event::RandrScreenChangeNotify(ScreenChangeNotifyEvent {
            root,
            width: 960,
            height: 1080,
            ..Default::default()
        })
    }

    fn configure(event: u32, window: u32) -> Event {
        Event::ConfigureNotify(ConfigureNotifyEvent {
            event,
            window,
            width: 960,
            height: 1080,
            ..Default::default()
        })
    }

    /// R6.5: the screen's size is read again on RandR's screen change of this screen, or the root's
    /// own ConfigureNotify; a window's ConfigureNotify, which the root hears of its children, and
    /// another screen's change are no change of this screen's size.
    #[test]
    fn the_screens_size_follows_randrs_screen_change_and_the_roots_configure() {
        assert!(resizes_screen(ROOT, &screen_change(ROOT)));
        assert!(resizes_screen(ROOT, &configure(ROOT, ROOT)));
        assert!(!resizes_screen(ROOT, &screen_change(ROOT + 1)));
        assert!(!resizes_screen(ROOT, &configure(ROOT, 0x2a00007)));
        assert!(!resizes_screen(
            ROOT,
            &Event::PropertyNotify(Default::default())
        ));
    }
}
