//! The tray icon (R7.1, A4.1): the Linux counterpart of the Mac's menu bar item, as a
//! StatusNotifierItem over D-Bus, the tray KDE Plasma has, with its menu as a `com.canonical.dbusmenu`
//! object. HudKata owns `org.kde.StatusNotifierItem-<pid>-1` on the session bus, serves the item at
//! `/StatusNotifierItem` and its menu at `/MenuBar`, and registers with the tray's watcher
//! (`org.kde.StatusNotifierWatcher`) now and whenever one starts (Plasma restarted, say). A click on
//! the icon shows the menu (`ItemIsMenu`); a row chosen there comes back as its [`Choice`].
//! `zbus` is the one egui's AccessKit already brings, so the build has a single D-Bus library.

use std::collections::HashMap;
use std::sync::mpsc::{Receiver, Sender, channel};

use hudkata_core::driver::{Choice, MenuEntry};
use zbus::blocking::{Connection, connection};
use zbus::interface;
use zbus::object_server::SignalEmitter;
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

/// The tray's watcher, which a tray (KDE Plasma's) owns.
pub const WATCHER: &str = "org.kde.StatusNotifierWatcher";
/// Where the item is served.
pub const ITEM_PATH: &str = "/StatusNotifierItem";
/// Where its menu is served.
pub const MENU_PATH: &str = "/MenuBar";

/// An icon as StatusNotifierItem takes it: width, height, and ARGB32 pixels in network byte order.
pub type Pixmap = (i32, i32, Vec<u8>);

struct Item {
    icon: Vec<Pixmap>,
}

#[interface(name = "org.kde.StatusNotifierItem")]
impl Item {
    #[zbus(property)]
    fn category(&self) -> &str {
        "ApplicationStatus"
    }
    #[zbus(property)]
    fn id(&self) -> &str {
        "hudkata"
    }
    #[zbus(property)]
    fn title(&self) -> &str {
        "HudKata"
    }
    #[zbus(property)]
    fn status(&self) -> &str {
        "Active"
    }
    #[zbus(property)]
    fn icon_name(&self) -> &str {
        ""
    }
    #[zbus(property)]
    fn icon_pixmap(&self) -> Vec<Pixmap> {
        self.icon.clone()
    }
    #[zbus(property)]
    fn tool_tip(&self) -> (String, Vec<Pixmap>, String, String) {
        (String::new(), Vec::new(), "HudKata".into(), String::new())
    }
    #[zbus(property)]
    fn menu(&self) -> OwnedObjectPath {
        OwnedObjectPath::try_from(MENU_PATH).expect("a path")
    }
    #[zbus(property)]
    fn item_is_menu(&self) -> bool {
        true
    }
    fn activate(&self, _x: i32, _y: i32) {}
    fn secondary_activate(&self, _x: i32, _y: i32) {}
    fn context_menu(&self, _x: i32, _y: i32) {}
    fn scroll(&self, _delta: i32, _orientation: &str) {}
}

/// The menu, as a `com.canonical.dbusmenu` object: a module of its own, as zbus's interface macro
/// makes the signal's emitting method without its docs.
mod dbusmenu {
    #![allow(
        missing_docs,
        reason = "zbus's interface macro leaves a method it makes undocumented"
    )]

    use super::*;

    /// The menu: the entries the core gave, each row's id its place plus one (0 is the root).
    pub(super) struct Menu {
        pub(super) entries: Vec<MenuEntry>,
        pub(super) revision: u32,
        pub(super) chose: Sender<Choice>,
    }

    /// A dbusmenu row: its id, its properties, its children.
    type Layout = (i32, HashMap<String, OwnedValue>, Vec<OwnedValue>);

    pub(super) fn owned<'a>(v: impl Into<Value<'a>>) -> OwnedValue {
        OwnedValue::try_from(v.into()).expect("no file descriptors")
    }

    /// A row's properties, as dbusmenu names them.
    fn properties(e: &MenuEntry) -> HashMap<String, OwnedValue> {
        let mut p = HashMap::new();
        match e {
            MenuEntry::Item { title, checked, .. } => {
                p.insert("label".into(), owned(title.replace('_', "__")));
                if *checked {
                    p.insert("toggle-type".into(), owned("checkmark"));
                    p.insert("toggle-state".into(), owned(1i32));
                }
            }
            MenuEntry::Separator => {
                p.insert("type".into(), owned("separator"));
            }
        }
        p
    }

    impl Menu {
        fn row(&self, id: i32) -> Option<&MenuEntry> {
            usize::try_from(id - 1)
                .ok()
                .and_then(|i| self.entries.get(i))
        }

        fn props(&self, id: i32) -> Option<HashMap<String, OwnedValue>> {
            if id == 0 {
                let mut p = HashMap::new();
                p.insert("children-display".into(), owned("submenu"));
                return Some(p);
            }
            self.row(id).map(properties)
        }

        /// Row `id` clicked: its choice, back to HudKata.
        fn clicked(&self, id: i32) -> bool {
            match self.row(id) {
                Some(MenuEntry::Item { choice, .. }) => {
                    let _ = self.chose.send(choice.clone());
                    true
                }
                Some(MenuEntry::Separator) => true,
                None => false,
            }
        }
    }

    #[interface(name = "com.canonical.dbusmenu")]
    impl Menu {
        #[zbus(property)]
        fn version(&self) -> u32 {
            3
        }
        #[zbus(property)]
        fn text_direction(&self) -> &str {
            "ltr"
        }
        #[zbus(property)]
        fn status(&self) -> &str {
            "normal"
        }
        #[zbus(property)]
        fn icon_theme_path(&self) -> Vec<String> {
            Vec::new()
        }

        fn get_layout(
            &self,
            parent_id: i32,
            _recursion_depth: i32,
            _property_names: Vec<String>,
        ) -> zbus::fdo::Result<(u32, Layout)> {
            let props = self
                .props(parent_id)
                .ok_or_else(|| zbus::fdo::Error::InvalidArgs(format!("no row {parent_id}")))?;
            let children = if parent_id == 0 {
                (1..=self.entries.len() as i32)
                    .map(|id| {
                        let row: Layout = (id, self.props(id).unwrap_or_default(), Vec::new());
                        owned(row)
                    })
                    .collect()
            } else {
                Vec::new()
            };
            Ok((self.revision, (parent_id, props, children)))
        }

        fn get_group_properties(
            &self,
            ids: Vec<i32>,
            _property_names: Vec<String>,
        ) -> Vec<(i32, HashMap<String, OwnedValue>)> {
            ids.into_iter()
                .filter_map(|id| Some((id, self.props(id)?)))
                .collect()
        }

        fn get_property(&self, id: i32, name: &str) -> zbus::fdo::Result<OwnedValue> {
            self.props(id)
                .and_then(|mut p| p.remove(name))
                .ok_or_else(|| zbus::fdo::Error::InvalidArgs(format!("no {name} on row {id}")))
        }

        fn event(&self, id: i32, event_id: &str, _data: Value<'_>, _timestamp: u32) {
            if event_id == "clicked" {
                self.clicked(id);
            }
        }

        fn event_group(&self, events: Vec<(i32, String, OwnedValue, u32)>) -> Vec<i32> {
            events
                .into_iter()
                .filter(|(id, kind, _, _)| kind != "clicked" || !self.clicked(*id))
                .filter(|(id, _, _, _)| self.row(*id).is_none())
                .map(|(id, _, _, _)| id)
                .collect()
        }

        fn about_to_show(&self, _id: i32) -> bool {
            false
        }

        fn about_to_show_group(&self, _ids: Vec<i32>) -> (Vec<i32>, Vec<i32>) {
            (Vec::new(), Vec::new())
        }

        /// The menu changed, now at `revision`, from row `parent` down: the tray asks for it again.
        #[zbus(signal)]
        async fn layout_updated(
            emitter: &SignalEmitter<'_>,
            revision: u32,
            parent: i32,
        ) -> zbus::Result<()>;
    }

    /// Tells the tray the menu changed, now at `revision`.
    pub(super) fn updated(emitter: &SignalEmitter<'_>, revision: u32) -> zbus::Result<()> {
        zbus::block_on(Menu::layout_updated(emitter, revision, 0))
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use hudkata_core::id::HudId;
        use std::sync::mpsc::{Receiver, channel};

        fn menu() -> (Menu, Receiver<Choice>) {
            let (tx, rx) = channel();
            let one = HudId::from_char('1').expect("an id");
            let m = Menu {
                entries: vec![
                    MenuEntry::Item {
                        title: "1  KWrite — note".into(),
                        checked: true,
                        choice: Choice::Toggle(one),
                    },
                    MenuEntry::Separator,
                    MenuEntry::Item {
                        title: "Quit HudKata".into(),
                        checked: false,
                        choice: Choice::Quit,
                    },
                ],
                revision: 4,
                chose: tx,
            };
            (m, rx)
        }

        /// R7.1: the root holds each row, its label, a check where checked, and a separator's type.
        #[test]
        fn the_layout_holds_the_rows() {
            let (m, _) = menu();
            let (revision, (id, props, children)) = m.get_layout(0, -1, vec![]).expect("a layout");
            assert_eq!((revision, id, children.len()), (4, 0, 3));
            assert_eq!(props["children-display"], owned("submenu"));
            let one = m.props(1).expect("row 1");
            assert_eq!(one["label"], owned("1  KWrite — note"));
            assert_eq!(one["toggle-state"], owned(1i32));
            assert_eq!(m.props(2).expect("row 2")["type"], owned("separator"));
            assert!(m.props(4).is_none());
            assert!(m.get_layout(9, -1, vec![]).is_err());
            assert_eq!(
                m.get_property(3, "label").expect("a label"),
                owned("Quit HudKata")
            );
            assert!(m.get_property(3, "icon-name").is_err());
            assert_eq!(m.get_group_properties(vec![1, 9], vec![]).len(), 1);
            assert!(!m.about_to_show(0));
            assert_eq!(m.about_to_show_group(vec![1]), (vec![], vec![]));
        }

        /// R7.1: a row clicked is its choice; a separator or a row that isn't there, none.
        #[test]
        fn a_click_is_the_rows_choice() {
            let (m, rx) = menu();
            m.event(3, "clicked", Value::from(0i32), 0);
            m.event(1, "hovered", Value::from(0i32), 0);
            assert_eq!(rx.try_iter().collect::<Vec<_>>(), vec![Choice::Quit]);
            let missing = m.event_group(vec![
                (1, "clicked".into(), owned(0i32), 0),
                (2, "clicked".into(), owned(0i32), 0),
                (8, "clicked".into(), owned(0i32), 0),
            ]);
            assert_eq!(missing, vec![8]);
            let one = HudId::from_char('1').expect("an id");
            assert_eq!(rx.try_iter().collect::<Vec<_>>(), vec![Choice::Toggle(one)]);
        }
    }
}
use dbusmenu::Menu;

/// The tray icon, while HudKata runs.
pub struct Tray {
    conn: Connection,
    chosen: Receiver<Choice>,
}

impl Tray {
    /// Puts HudKata's icon, `icon` in its sizes, in the tray: served on the session bus, registered
    /// with the tray now and whenever one starts. An error if there is no session bus.
    pub fn start(icon: Vec<Pixmap>) -> zbus::Result<Self> {
        let (tx, chosen) = channel();
        let name = format!("org.kde.StatusNotifierItem-{}-1", std::process::id());
        let conn = connection::Builder::session()?
            .name(name.as_str())?
            .serve_at(ITEM_PATH, Item { icon })?
            .serve_at(
                MENU_PATH,
                Menu {
                    entries: Vec::new(),
                    revision: 1,
                    chose: tx,
                },
            )?
            .build()?;
        let watching = conn.clone();
        std::thread::Builder::new()
            .name("tray".into())
            .spawn(move || watch(&watching, &name))
            .map_err(|e| zbus::Error::Failure(e.to_string()))?;
        Ok(Self { conn, chosen })
    }

    /// The menu now `entries`, the tray told.
    pub fn set_menu(&self, entries: Vec<MenuEntry>) {
        let Ok(menu) = self.conn.object_server().interface::<_, Menu>(MENU_PATH) else {
            return;
        };
        let revision = {
            let mut m = menu.get_mut();
            if m.entries == entries {
                return;
            }
            m.entries = entries;
            m.revision += 1;
            m.revision
        };
        let _ = dbusmenu::updated(menu.signal_emitter(), revision);
    }

    /// The rows chosen in the tray's menu since last asked.
    pub fn chosen(&self) -> Vec<Choice> {
        self.chosen.try_iter().collect()
    }
}

fn register(conn: &Connection, name: &str) -> zbus::Result<()> {
    conn.call_method(
        Some(WATCHER),
        "/StatusNotifierWatcher",
        Some(WATCHER),
        "RegisterStatusNotifierItem",
        &(name,),
    )
    .map(|_| ())
}

/// Registers `name` with the tray's watcher now, and again each time a watcher starts.
fn watch(conn: &Connection, name: &str) {
    let Ok(bus) = zbus::blocking::fdo::DBusProxy::new(conn) else {
        return;
    };
    let Ok(changes) = bus.receive_name_owner_changed_with_args(&[(0, WATCHER)]) else {
        return;
    };
    let _ = register(conn, name);
    for change in changes {
        if change.args().is_ok_and(|a| a.new_owner().is_some()) {
            let _ = register(conn, name);
        }
    }
}
