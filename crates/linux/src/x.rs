//! The connection to the X server, the root window, the display's size, and the atoms HudKata uses.

use x11rb::connection::Connection;
use x11rb::protocol::xproto::Window;
use x11rb::rust_connection::RustConnection;

/// The atoms HudKata uses (EWMH and ICCCM), each named as the X server has it.
#[allow(missing_docs, reason = "the macro's own items: each atom is its name")]
mod atoms {
    x11rb::atom_manager! {
        pub Atoms: AtomsCookie {
            _NET_CLIENT_LIST,
            _NET_ACTIVE_WINDOW,
            _NET_WM_PID,
            _NET_WM_NAME,
            _NET_FRAME_EXTENTS,
            _NET_MOVERESIZE_WINDOW,
            _NET_WM_STATE,
            _NET_WM_STATE_HIDDEN,
            _NET_WM_STATE_SKIP_TASKBAR,
            _NET_WM_STATE_SKIP_PAGER,
            _KDE_NET_WM_STATE_SKIP_SWITCHER,
            _NET_SUPPORTING_WM_CHECK,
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
}

/// Why an X call failed.
pub type Error = Box<dyn std::error::Error>;

impl X {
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
        })
    }
}
