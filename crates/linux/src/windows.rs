//! Other apps' windows through EWMH (A4.1): the window manager's list of them, each one's process,
//! title and frame; moving one, hiding it and showing it again; and the focus. Requests that the
//! window manager carries out go to it as client messages on the root window, saying they come from
//! a pager (source 2), which EWMH lets through focus-stealing prevention.

use hudkata_core::geometry::Rect;
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{AtomEnum, ClientMessageEvent, ConnectionExt, EventMask, Window};

use crate::x::{Error, X};

/// A request's source, for EWMH: a pager, as HudKata acts for the user.
const PAGER: u32 = 2;

impl X {
    fn cardinals(&self, w: Window, prop: u32, kind: AtomEnum) -> Vec<u32> {
        self.conn
            .get_property(false, w, prop, kind, 0, 1024)
            .ok()
            .and_then(|c| c.reply().ok())
            .and_then(|r| r.value32().map(|v| v.collect()))
            .unwrap_or_default()
    }

    /// The window manager's client windows, oldest first.
    pub fn clients(&self) -> Vec<Window> {
        self.cardinals(self.root, self.atoms._NET_CLIENT_LIST, AtomEnum::WINDOW)
    }

    /// The window manager's own check window (`_NET_SUPPORTING_WM_CHECK`): another, the window
    /// manager was replaced; none, none says it runs.
    pub fn wm_check(&self) -> Option<Window> {
        self.cardinals(
            self.root,
            self.atoms._NET_SUPPORTING_WM_CHECK,
            AtomEnum::WINDOW,
        )
        .first()
        .copied()
        .filter(|w| *w != 0)
    }

    /// The client windows, bottom to top, as the window manager stacks them.
    pub fn stacking(&self) -> Vec<Window> {
        self.cardinals(
            self.root,
            self.atoms._NET_CLIENT_LIST_STACKING,
            AtomEnum::WINDOW,
        )
    }

    /// The part of the screen windows go in, panels left out (`_NET_WORKAREA`, the current desktop's).
    pub fn workarea(&self) -> Option<Rect> {
        let desktop = self
            .cardinals(
                self.root,
                self.atoms._NET_CURRENT_DESKTOP,
                AtomEnum::CARDINAL,
            )
            .first()
            .copied()
            .unwrap_or(0) as usize;
        let a = self.cardinals(self.root, self.atoms._NET_WORKAREA, AtomEnum::CARDINAL);
        let r = a.get(desktop * 4..desktop * 4 + 4)?;
        Some(Rect::new(
            r[0] as f64,
            r[1] as f64,
            r[2] as f64,
            r[3] as f64,
        ))
    }

    /// Sizes `w`'s frame to `width` by `height`, its decorations included, through the window
    /// manager (`_NET_MOVERESIZE_WINDOW`), its top left where it is.
    pub fn resize(&self, w: Window, width: u32, height: u32) -> Result<(), Error> {
        let [l, r, t, b] = self.extents(w);
        let (dw, dh) = (l + r, t + b);
        let flags = 1 | (1 << 10) | (1 << 11) | (PAGER << 12);
        self.tell(
            w,
            self.atoms._NET_MOVERESIZE_WINDOW,
            [
                flags,
                0,
                0,
                width.saturating_sub(dw),
                height.saturating_sub(dh),
            ],
        )
    }

    /// The process that owns `w`, as it says.
    pub fn pid(&self, w: Window) -> Option<u32> {
        self.cardinals(w, self.atoms._NET_WM_PID, AtomEnum::CARDINAL)
            .first()
            .copied()
    }

    /// `w`'s title.
    pub fn title(&self, w: Window) -> String {
        self.text(w, self.atoms._NET_WM_NAME, self.atoms.UTF8_STRING)
            .or_else(|| self.text(w, AtomEnum::WM_NAME.into(), AtomEnum::STRING.into()))
            .unwrap_or_default()
    }

    /// `w`'s app icon: the largest it offers up to 256 pixels (`_NET_WM_ICON`), or, as KDE Plasma
    /// 6's own apps offer none, the one its desktop file names (`crate::icons`).
    pub fn icon(&self, w: Window) -> Option<crate::hudwindow::Icon> {
        self.net_wm_icon(w).or_else(|| {
            let text = |prop: u32| self.text(w, prop, self.atoms.UTF8_STRING);
            let class = self.wm_class(w);
            let names = crate::icons::names(
                text(self.atoms._KDE_NET_WM_DESKTOP_FILE).as_deref(),
                text(self.atoms._GTK_APPLICATION_ID).as_deref(),
                class.as_ref().map(|(i, c)| (i.as_str(), c.as_str())),
            );
            self.icon_named(names)
        })
    }

    /// The icon of the app known by `names` ([`crate::icons::names`]), from its desktop file, looked
    /// up once: for a window that carries none, and for a card whose HUD has no window (R10.7).
    pub fn icon_named(&self, names: Vec<String>) -> Option<crate::hudwindow::Icon> {
        if names.is_empty() {
            return None;
        }
        let mut known = self.icons.lock().ok()?;
        known
            .entry(names)
            .or_insert_with_key(|n| crate::icons::find(&crate::icons::Places::of_session(), n))
            .clone()
    }

    /// `w`'s text property `prop`, of type `kind`, if it has one.
    fn text(&self, w: Window, prop: u32, kind: u32) -> Option<String> {
        self.conn
            .get_property(false, w, prop, kind, 0, 4096)
            .ok()
            .and_then(|c| c.reply().ok())
            .map(|r| String::from_utf8_lossy(&r.value).into_owned())
            .filter(|s| !s.is_empty())
    }

    /// `w`'s `WM_CLASS`: its instance, then its class.
    pub fn wm_class(&self, w: Window) -> Option<(String, String)> {
        let r = self
            .conn
            .get_property(false, w, AtomEnum::WM_CLASS, AtomEnum::STRING, 0, 256)
            .ok()?
            .reply()
            .ok()?;
        crate::apps::wm_class(&r.value)
    }

    /// `w`'s own icon, the largest it offers up to 256 pixels (`_NET_WM_ICON`).
    fn net_wm_icon(&self, w: Window) -> Option<crate::hudwindow::Icon> {
        let all = self
            .conn
            .get_property(
                false,
                w,
                self.atoms._NET_WM_ICON,
                AtomEnum::CARDINAL,
                0,
                u32::MAX / 4,
            )
            .ok()?
            .reply()
            .ok()?;
        let v: Vec<u32> = all.value32()?.collect();
        let mut best: Option<crate::hudwindow::Icon> = None;
        let mut i = 0;
        while i + 2 <= v.len() {
            let (w, h) = (v[i], v[i + 1]);
            let n = (w * h) as usize;
            if w == 0 || h == 0 || i + 2 + n > v.len() {
                break;
            }
            if w <= 256 && best.as_ref().is_none_or(|b| w > b.w) {
                best = Some(crate::hudwindow::Icon {
                    w,
                    h,
                    argb: v[i + 2..i + 2 + n].to_vec(),
                });
            }
            i += 2 + n;
        }
        best
    }

    /// How far `w`'s decorations reach past it (`_NET_FRAME_EXTENTS`): left, right, top and bottom, in
    /// pixels; all 0 when the window manager draws none, or doesn't say.
    pub fn extents(&self, w: Window) -> [u32; 4] {
        match self.cardinals(w, self.atoms._NET_FRAME_EXTENTS, AtomEnum::CARDINAL)[..] {
            [l, r, t, b] => [l, r, t, b],
            _ => [0; 4],
        }
    }

    /// `w`'s frame on the screen, its decorations included (`_NET_FRAME_EXTENTS`), in pixels from
    /// the screen's top left.
    pub fn frame(&self, w: Window) -> Option<Rect> {
        let g = self.conn.get_geometry(w).ok()?.reply().ok()?;
        let at = self
            .conn
            .translate_coordinates(w, self.root, 0, 0)
            .ok()?
            .reply()
            .ok()?;
        let [l, r, t, b] = self.extents(w).map(f64::from);
        Some(Rect::new(
            at.dst_x as f64 - l,
            at.dst_y as f64 - t,
            g.width as f64 + l + r,
            g.height as f64 + t + b,
        ))
    }

    /// The window that has the focus, as the window manager says.
    pub fn active(&self) -> Option<Window> {
        self.cardinals(self.root, self.atoms._NET_ACTIVE_WINDOW, AtomEnum::WINDOW)
            .first()
            .copied()
            .filter(|w| *w != 0)
    }

    /// Whether the window manager has `w` hidden (minimized, or on another desktop).
    pub fn hidden(&self, w: Window) -> bool {
        self.cardinals(w, self.atoms._NET_WM_STATE, AtomEnum::ATOM)
            .contains(&self.atoms._NET_WM_STATE_HIDDEN)
    }

    fn tell(&self, w: Window, kind: u32, data: [u32; 5]) -> Result<(), Error> {
        let e = ClientMessageEvent::new(32, w, kind, data);
        self.conn.send_event(
            false,
            self.root,
            EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY,
            e,
        )?;
        self.conn.flush()?;
        Ok(())
    }

    /// Moves `w`'s frame's top left to `(x, y)`, through the window manager
    /// (`_NET_MOVERESIZE_WINDOW`, north-west gravity: the frame's corner).
    pub fn move_to(&self, w: Window, x: i32, y: i32) -> Result<(), Error> {
        let flags = 1 | (1 << 8) | (1 << 9) | (PAGER << 12);
        self.tell(
            w,
            self.atoms._NET_MOVERESIZE_WINDOW,
            [flags, x as u32, y as u32, 0, 0],
        )
    }

    /// Whether the top-level window `top` holds a desktop's panel (`_NET_WM_WINDOW_TYPE_DOCK`): on
    /// the window itself, or on the client in it.
    pub fn is_dock(&self, top: Window) -> bool {
        let dock = |w: Window| {
            self.cardinals(w, self.atoms._NET_WM_WINDOW_TYPE, AtomEnum::ATOM)
                .contains(&self.atoms._NET_WM_WINDOW_TYPE_DOCK)
        };
        dock(top)
            || self
                .clients()
                .into_iter()
                .any(|c| self.top_level(c) == Some(top) && dock(c))
    }

    /// Whether `w` is a splash screen, a dialog or a utility window (`_NET_WM_WINDOW_TYPE`), or
    /// transient for another (`WM_TRANSIENT_FOR`): not an app's main window (R2.4).
    pub fn secondary(&self, w: Window) -> bool {
        let a = &self.atoms;
        let types = self.cardinals(w, a._NET_WM_WINDOW_TYPE, AtomEnum::ATOM);
        let transient = self.cardinals(w, AtomEnum::WM_TRANSIENT_FOR.into(), AtomEnum::WINDOW);
        secondary(
            &types,
            &transient,
            &[
                a._NET_WM_WINDOW_TYPE_SPLASH,
                a._NET_WM_WINDOW_TYPE_DIALOG,
                a._NET_WM_WINDOW_TYPE_UTILITY,
            ],
        )
    }

    /// The window manager's states of `w` (`_NET_WM_STATE`).
    pub fn states(&self, w: Window) -> Vec<u32> {
        self.cardinals(w, self.atoms._NET_WM_STATE, AtomEnum::ATOM)
    }

    /// Out of sight, `w` is left out of the taskbar, the pager and the window switcher (Alt+Tab), so
    /// nothing lists a window that can't be seen; back in view, it's in them again (the owner, Dec 21).
    pub fn set_listed(&self, w: Window, listed: bool) -> Result<(), Error> {
        const REMOVE: u32 = 0;
        const ADD: u32 = 1;
        let action = if listed { REMOVE } else { ADD };
        let a = &self.atoms;
        for (one, two) in [
            (a._NET_WM_STATE_SKIP_TASKBAR, a._NET_WM_STATE_SKIP_PAGER),
            (a._KDE_NET_WM_STATE_SKIP_SWITCHER, 0),
        ] {
            self.tell(w, a._NET_WM_STATE, [action, one, two, PAGER, 0])?;
        }
        Ok(())
    }

    /// Whether `w` is in full screen (`_NET_WM_STATE_FULLSCREEN`, R6.4).
    pub fn full_screen(&self, w: Window) -> bool {
        self.states(w)
            .contains(&self.atoms._NET_WM_STATE_FULLSCREEN)
    }

    /// Asks the window manager to put `w` in full screen, or take it out (`_NET_WM_STATE`), as the
    /// app's own full-screen key does: HudKata never does, its tests do (R6.4).
    pub fn set_full_screen(&self, w: Window, on: bool) -> Result<(), Error> {
        let a = &self.atoms;
        self.tell(
            w,
            a._NET_WM_STATE,
            [u32::from(on), a._NET_WM_STATE_FULLSCREEN, 0, PAGER, 0],
        )
    }

    /// Whether the top-level window holding `w` is mapped and shows: the window manager unmaps
    /// a window on another virtual desktop.
    pub fn viewable(&self, w: Window) -> bool {
        use x11rb::protocol::xproto::MapState;
        self.top_level(w)
            .and_then(|t| self.conn.get_window_attributes(t).ok()?.reply().ok())
            .is_some_and(|a| a.map_state == MapState::VIEWABLE)
    }

    /// Hides `w` as minimizing does (ICCCM's `WM_CHANGE_STATE` to iconic).
    pub fn minimize(&self, w: Window) -> Result<(), Error> {
        const ICONIC: u32 = 3;
        self.tell(w, self.atoms.WM_CHANGE_STATE, [ICONIC, 0, 0, 0, 0])
    }

    /// Gives `w` the focus, showing it if it was hidden (`_NET_ACTIVE_WINDOW`, as a pager).
    pub fn activate(&self, w: Window) -> Result<(), Error> {
        self.tell(w, self.atoms._NET_ACTIVE_WINDOW, [PAGER, 0, 0, 0, 0])
    }

    /// The top-level window that holds `w`: the window manager's frame, a child of the root.
    pub fn top_level(&self, w: Window) -> Option<Window> {
        let mut w = w;
        loop {
            let t = self.conn.query_tree(w).ok()?.reply().ok()?;
            if t.parent == self.root || t.parent == 0 {
                return Some(w);
            }
            w = t.parent;
        }
    }
}

/// Whether a window of `types` (`_NET_WM_WINDOW_TYPE`), transient for `transient`
/// (`WM_TRANSIENT_FOR`), is a secondary one: of one of the `secondary` types, or transient for a
/// window.
fn secondary(types: &[u32], transient: &[u32], kinds: &[u32]) -> bool {
    types.iter().any(|t| kinds.contains(t)) || transient.iter().any(|w| *w != 0)
}

#[cfg(test)]
mod tests {
    /// R2.4: a splash screen, a dialog, a utility window, or one transient for another, is secondary.
    #[test]
    fn a_secondary_window_is_its_type_or_transient() {
        let kinds = [1, 2, 3];
        assert!(super::secondary(&[2], &[], &kinds));
        assert!(super::secondary(&[9, 3], &[], &kinds), "any of its types");
        assert!(super::secondary(&[], &[42], &kinds), "transient");
        assert!(
            !super::secondary(&[9], &[0], &kinds),
            "normal, transient for none"
        );
        assert!(!super::secondary(&[], &[], &kinds));
    }
}
