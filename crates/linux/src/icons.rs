//! An app's icon when its window carries none (`_NET_WM_ICON`), for HUD mode's sectors (R10.3).
//! KDE Plasma 6's own apps on X11 (KWrite, on KDE Frameworks 6) set no `_NET_WM_ICON`: they name
//! their desktop file (`_KDE_NET_WM_DESKTOP_FILE`, `_GTK_APPLICATION_ID`), and the taskbar finds the
//! icon from it. HudKata does the same: the desktop file the window names, or its `WM_CLASS`; its
//! `Icon=`; that icon's PNG in the icon themes (the user's in KDE's settings, then Breeze, then
//! hicolor) or among the `pixmaps`, the largest up to [`LARGEST`] pixels.
//!
//! What is decided from names and text is plain functions here, tested; [`find`] reads the files.

use std::path::{Path, PathBuf};

use crate::hudwindow::Icon;

/// The largest icon taken, in pixels, as from `_NET_WM_ICON`: one larger is taken only if there is
/// no other.
pub const LARGEST: u32 = 256;

/// The names to look a window's desktop file up by, most telling first, each once: the desktop
/// file it names (KDE's property, then GTK's application id), then its `WM_CLASS`'s class and
/// instance, as they are and in lower case.
pub fn names(
    desktop_file: Option<&str>,
    gtk_id: Option<&str>,
    class: Option<(&str, &str)>,
) -> Vec<String> {
    let mut all: Vec<String> = Vec::new();
    let mut add = |n: &str| {
        let n = n.trim().trim_end_matches(".desktop");
        if !n.is_empty() && !all.iter().any(|a| a == n) {
            all.push(n.to_owned());
        }
    };
    desktop_file.into_iter().for_each(&mut add);
    gtk_id.into_iter().for_each(&mut add);
    if let Some((instance, class)) = class {
        for n in [class, instance] {
            add(n);
            add(&n.to_lowercase());
        }
    }
    all
}

/// The folders XDG data is in, most preferred first: `$XDG_DATA_HOME` (by default
/// `~/.local/share`), then `$XDG_DATA_DIRS` (by default `/usr/local/share:/usr/share`).
pub fn data_dirs(home: Option<&str>, data_home: Option<&str>, dirs: Option<&str>) -> Vec<PathBuf> {
    let mut all = Vec::new();
    match (data_home.filter(|d| !d.is_empty()), home) {
        (Some(d), _) => all.push(PathBuf::from(d)),
        (None, Some(h)) => all.push(Path::new(h).join(".local/share")),
        (None, None) => {}
    }
    let dirs = dirs
        .filter(|d| !d.is_empty())
        .unwrap_or("/usr/local/share:/usr/share");
    all.extend(dirs.split(':').filter(|d| !d.is_empty()).map(PathBuf::from));
    all
}

/// The value of `key` in the group `[group]` of a desktop entry or KDE settings file: the plain
/// key, never a translation (`Icon[de]=`).
pub fn value(text: &str, group: &str, key: &str) -> Option<String> {
    let mut inside = false;
    for line in text.lines().map(str::trim) {
        if let Some(g) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            inside = g == group;
        } else if inside
            && let Some((k, v)) = line.split_once('=')
            && k.trim() == key
        {
            return Some(v.trim().to_owned()).filter(|v| !v.is_empty());
        }
    }
    None
}

/// A desktop entry's icon (`Icon=` of `[Desktop Entry]`): a name, or a file's full path.
pub fn icon_name(entry: &str) -> Option<String> {
    value(entry, "Desktop Entry", "Icon")
}

/// The icon themes looked in, in order, each once: the user's (KDE's `kdeglobals`, `[Icons]`,
/// `Theme=`), then Breeze, KDE Plasma's own, then hicolor, every theme's last resort.
pub fn themes(kdeglobals: Option<&str>) -> Vec<String> {
    let mut all: Vec<String> = Vec::new();
    let user = kdeglobals.and_then(|k| value(k, "Icons", "Theme"));
    for t in user.as_deref().into_iter().chain(["breeze", "hicolor"]) {
        if !all.iter().any(|a| a == t) {
            all.push(t.to_owned());
        }
    }
    all
}

/// The size, in pixels, that an icon's folder in a theme gives it: `48x48/apps` (hicolor's) or
/// `apps/48` (Breeze's), a `@2` scale doubling it; `None` for `scalable` or a folder that says none.
pub fn size_of(folder: &Path) -> Option<u32> {
    folder.components().rev().find_map(|c| {
        let part = c.as_os_str().to_str()?;
        let (size, scale) = match part.split_once('@') {
            Some((s, k)) => (s, k.trim_end_matches('x').parse::<u32>().ok()?),
            None => (part, 1),
        };
        let n = match size.split_once('x') {
            Some((w, h)) if w == h => w.parse::<u32>().ok()?,
            Some(_) => return None,
            None => size.parse::<u32>().ok()?,
        };
        Some(n * scale)
    })
}

/// The best of the PNGs found, each with its folder's size: the largest up to [`LARGEST`], else the
/// smallest above it, else one whose size isn't known.
pub fn best(found: &[(Option<u32>, PathBuf)]) -> Option<&Path> {
    let fits = found
        .iter()
        .filter_map(|(s, p)| s.filter(|s| *s <= LARGEST).map(|s| (s, p)))
        .max_by_key(|(s, _)| *s);
    let above = || {
        found
            .iter()
            .filter_map(|(s, p)| s.filter(|s| *s > LARGEST).map(|s| (s, p)))
            .min_by_key(|(s, _)| *s)
    };
    fits.or_else(above)
        .map(|(_, p)| p.as_path())
        .or_else(|| found.first().map(|(_, p)| p.as_path()))
}

/// Where to look: the XDG data folders and the user's home, read from the environment and KDE's
/// settings.
pub struct Places {
    /// The XDG data folders, most preferred first ([`data_dirs`]).
    pub data: Vec<PathBuf>,
    /// The icon themes, in order ([`themes`]).
    pub themes: Vec<String>,
}

impl Places {
    /// This session's: its environment, and `kdeglobals` in its config folder.
    pub fn of_session() -> Self {
        let env = |k: &str| std::env::var(k).ok();
        let home = env("HOME");
        let config = env("XDG_CONFIG_HOME")
            .filter(|c| !c.is_empty())
            .map(PathBuf::from)
            .or_else(|| home.as_ref().map(|h| Path::new(h).join(".config")));
        let kdeglobals = config.and_then(|c| std::fs::read_to_string(c.join("kdeglobals")).ok());
        Self {
            data: data_dirs(
                home.as_deref(),
                env("XDG_DATA_HOME").as_deref(),
                env("XDG_DATA_DIRS").as_deref(),
            ),
            themes: themes(kdeglobals.as_deref()),
        }
    }
}

/// The icon of the app known by `names` ([`names`]): the `Icon=` of the first that has a desktop
/// file, then each name taken as an icon's own, the first whose PNG is found, loaded.
pub fn find(places: &Places, names: &[String]) -> Option<Icon> {
    let entry = names.iter().find_map(|n| {
        places
            .data
            .iter()
            .find_map(|d| {
                std::fs::read_to_string(d.join("applications").join(format!("{n}.desktop"))).ok()
            })
            .and_then(|e| icon_name(&e))
    });
    entry
        .iter()
        .chain(names)
        .find_map(|i| png_of(places, i))
        .and_then(|p| load(&p))
}

/// The PNG of the icon `icon` (a name, or a file's full path): in the first theme that has it, its
/// best size; else in a `pixmaps` folder.
fn png_of(places: &Places, icon: &str) -> Option<PathBuf> {
    let path = Path::new(icon);
    if path.is_absolute() {
        return (path.extension().is_some_and(|e| e == "png") && path.is_file())
            .then(|| path.to_owned());
    }
    let file = format!("{icon}.png");
    for theme in &places.themes {
        let mut found = Vec::new();
        for d in &places.data {
            let root = d.join("icons").join(theme);
            // A theme's icons are two folders down: `48x48/apps/` or `apps/48/`.
            for a in subfolders(&root) {
                for b in subfolders(&a) {
                    let p = b.join(&file);
                    if p.is_file() {
                        found.push((size_of(b.strip_prefix(&root).unwrap_or(&b)), p));
                    }
                }
            }
        }
        if let Some(p) = best(&found) {
            return Some(p.to_owned());
        }
    }
    places
        .data
        .iter()
        .map(|d| d.join("pixmaps").join(&file))
        .find(|p| p.is_file())
}

fn subfolders(dir: &Path) -> Vec<PathBuf> {
    let Ok(read) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut all: Vec<PathBuf> = read
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    all.sort();
    all
}

/// A PNG's pixels as an [`Icon`], each `0xAARRGGBB` as `_NET_WM_ICON` has them.
pub fn load(path: &Path) -> Option<Icon> {
    let p = tiny_skia::Pixmap::load_png(path).ok()?;
    let argb = p
        .pixels()
        .iter()
        .map(|px| {
            let c = px.demultiply();
            (c.alpha() as u32) << 24
                | (c.red() as u32) << 16
                | (c.green() as u32) << 8
                | c.blue() as u32
        })
        .collect();
    Some(Icon {
        w: p.width(),
        h: p.height(),
        argb,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder of its own under the system's temporary folder, emptied first.
    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("hudkata-icons-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// Writes a `size`-square PNG of one color at `path`.
    fn png(path: &Path, size: u32, rgba: [u8; 4]) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let mut p = tiny_skia::Pixmap::new(size, size).unwrap();
        p.fill(tiny_skia::Color::from_rgba8(
            rgba[0], rgba[1], rgba[2], rgba[3],
        ));
        p.save_png(path).unwrap();
    }

    #[test]
    fn a_window_is_looked_up_by_the_desktop_file_it_names_then_its_class() {
        assert_eq!(
            names(
                Some("org.kde.kwrite"),
                Some("org.kde.kwrite"),
                Some(("kwrite", "kwrite"))
            ),
            ["org.kde.kwrite", "kwrite"]
        );
        assert_eq!(
            names(None, None, Some(("xterm", "XTerm"))),
            ["XTerm", "xterm"]
        );
        assert_eq!(names(Some("app.desktop"), None, None), ["app"]);
        assert!(names(Some(" "), None, None).is_empty());
    }

    #[test]
    fn the_data_folders_follow_xdg_and_its_defaults() {
        assert_eq!(
            data_dirs(Some("/home/a"), None, None),
            [
                PathBuf::from("/home/a/.local/share"),
                "/usr/local/share".into(),
                "/usr/share".into()
            ]
        );
        assert_eq!(
            data_dirs(Some("/home/a"), Some("/d"), Some("/x::/y")),
            [PathBuf::from("/d"), "/x".into(), "/y".into()]
        );
    }

    #[test]
    fn a_desktop_entrys_icon_is_its_own_never_a_translation_or_another_groups() {
        let entry = "[Desktop Entry]\n# Icon=no\nName=KWrite\nIcon[de]=nein\nIcon = kwrite\n\n[Desktop Action new]\nIcon=other\n";
        assert_eq!(icon_name(entry).as_deref(), Some("kwrite"));
        assert_eq!(icon_name("[Desktop Action a]\nIcon=x\n"), None);
        assert_eq!(icon_name("[Desktop Entry]\nIcon=\n"), None);
    }

    #[test]
    fn the_users_theme_comes_first_then_breeze_then_hicolor() {
        assert_eq!(
            themes(Some("[General]\nTheme=no\n[Icons]\nTheme=Papirus\n")),
            ["Papirus", "breeze", "hicolor"]
        );
        assert_eq!(
            themes(Some("[Icons]\nTheme=breeze\n")),
            ["breeze", "hicolor"]
        );
        assert_eq!(themes(None), ["breeze", "hicolor"]);
    }

    #[test]
    fn a_folder_says_its_icons_size_either_way_round() {
        assert_eq!(size_of(Path::new("48x48/apps")), Some(48));
        assert_eq!(size_of(Path::new("apps/48")), Some(48));
        assert_eq!(size_of(Path::new("32x32@2/apps")), Some(64));
        assert_eq!(size_of(Path::new("scalable/apps")), None);
        assert_eq!(size_of(Path::new("48x32/apps")), None);
    }

    #[test]
    fn the_largest_up_to_256_is_taken_else_the_smallest_above() {
        let f = |s: Option<u32>, p: &str| (s, PathBuf::from(p));
        let found = [
            f(Some(48), "a"),
            f(Some(256), "b"),
            f(Some(512), "c"),
            f(None, "d"),
        ];
        assert_eq!(best(&found), Some(Path::new("b")));
        let above = [f(Some(1024), "a"), f(Some(512), "b")];
        assert_eq!(best(&above), Some(Path::new("b")));
        assert_eq!(best(&[f(None, "d")]), Some(Path::new("d")));
        assert_eq!(best(&[]), None);
    }

    #[test]
    fn an_apps_icon_is_found_through_its_desktop_file_in_the_first_theme_that_has_it() {
        let d = scratch("themes");
        std::fs::create_dir_all(d.join("applications")).unwrap();
        std::fs::write(
            d.join("applications/org.example.app.desktop"),
            "[Desktop Entry]\nIcon=example\n",
        )
        .unwrap();
        png(
            &d.join("icons/hicolor/48x48/apps/example.png"),
            48,
            [0, 0, 255, 255],
        );
        png(
            &d.join("icons/hicolor/128x128/apps/example.png"),
            128,
            [0, 0, 255, 255],
        );
        png(
            &d.join("icons/breeze/apps/32/example.png"),
            32,
            [255, 0, 0, 255],
        );
        let places = Places {
            data: vec![d.join("none"), d.clone()],
            themes: themes(None),
        };
        let names = names(Some("org.example.app"), None, Some(("app", "App")));
        let icon = find(&places, &names).expect("found");
        // Breeze comes before hicolor, though hicolor's are larger.
        assert_eq!((icon.w, icon.h), (32, 32));
        assert_eq!(icon.argb[0], 0xffff0000);
        // Without Breeze's, hicolor's largest.
        std::fs::remove_dir_all(d.join("icons/breeze")).unwrap();
        let icon = find(&places, &names).expect("found");
        assert_eq!((icon.w, icon.argb[0]), (128, 0xff0000ff));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn with_no_desktop_file_the_class_is_the_icons_name_and_pixmaps_the_last_place() {
        let d = scratch("pixmaps");
        png(&d.join("pixmaps/xterm.png"), 16, [0, 255, 0, 128]);
        let places = Places {
            data: vec![d.clone()],
            themes: themes(None),
        };
        let icon = find(&places, &names(None, None, Some(("xterm", "XTerm")))).expect("found");
        assert_eq!((icon.w, icon.h), (16, 16));
        // Not premultiplied: the color whole, its alpha apart.
        let c = icon.argb[0];
        assert_eq!(c >> 24, 128);
        assert!((c >> 8 & 0xff) >= 254, "{c:08x}");
        assert_eq!(
            find(&places, &names(None, None, Some(("none", "None")))).map(|i| i.w),
            None
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn an_icon_given_as_a_full_path_is_that_file() {
        let d = scratch("path");
        let file = d.join("own.png");
        png(&file, 24, [1, 2, 3, 255]);
        std::fs::create_dir_all(d.join("applications")).unwrap();
        std::fs::write(
            d.join("applications/own.desktop"),
            format!("[Desktop Entry]\nIcon={}\n", file.display()),
        )
        .unwrap();
        let places = Places {
            data: vec![d.clone()],
            themes: themes(None),
        };
        let icon = find(&places, &names(Some("own"), None, None)).expect("found");
        assert_eq!((icon.w, icon.argb[0]), (24, 0xff010203));
        let _ = std::fs::remove_dir_all(&d);
    }
}
