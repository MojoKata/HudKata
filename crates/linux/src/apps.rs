//! The user's apps on Linux, as their desktop entries (the freedesktop.org Desktop Entry
//! specification), for launchers (R2.4): the apps the Settings window lists, an app known by its
//! entry's id, matched to a window by its `WM_CLASS`, its instance or its class (the entry's
//! `StartupWMClass`, else its id, its program or its name), and started by its `Exec`, without its
//! field codes.
//!
//! What is decided from names and text is plain functions here, tested; [`Apps`] reads the files.

use std::path::{Path, PathBuf};

/// An app, as its desktop entry says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// Its id: its file's path under `applications/`, `/` made `-` (`org.kde.kwrite.desktop`).
    pub id: String,
    /// Its name (`Name=`, untranslated).
    pub name: String,
    /// What runs it (`Exec=`), as written.
    pub exec: String,
    /// The folder it runs in (`Path=`), if it says.
    pub path: Option<String>,
    /// The `WM_CLASS` its windows have (`StartupWMClass=`), if it says.
    pub wm_class: Option<String>,
    /// Whether it is listed among the apps: not `NoDisplay`.
    pub listed: bool,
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

/// A desktop entry's string value unescaped: `\s`, `\n`, `\t`, `\r` and `\\`.
fn unescape(v: &str) -> String {
    let mut out = String::with_capacity(v.len());
    let mut chars = v.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('s') => out.push(' '),
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some('\\') => out.push('\\'),
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    out
}

/// The entry `id` holds in `text`: none unless it is an app's (`Type=Application`) with an `Exec`,
/// not `Hidden` (an entry the user deleted), nor run in a terminal (`Terminal=true`: HudKata has no
/// terminal to give it, and its window would be the terminal's).
pub fn parse(id: &str, text: &str) -> Option<Entry> {
    let mut inside = false;
    let mut get = std::collections::HashMap::new();
    for line in text.lines().map(str::trim) {
        if let Some(g) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            inside = g == "Desktop Entry";
        } else if inside
            && !line.starts_with('#')
            && let Some((k, v)) = line.split_once('=')
        {
            get.entry(k.trim().to_owned())
                .or_insert_with(|| v.trim().to_owned());
        }
    }
    let yes = |k: &str| get.get(k).is_some_and(|v| v == "true");
    if get.get("Type").map(String::as_str) != Some("Application")
        || yes("Hidden")
        || yes("Terminal")
    {
        return None;
    }
    let exec = unescape(get.get("Exec").filter(|e| !e.is_empty())?);
    let name = get
        .get("Name")
        .map(|n| unescape(n))
        .unwrap_or_else(|| id.trim_end_matches(".desktop").to_owned());
    Some(Entry {
        id: id.to_owned(),
        name,
        exec,
        path: get
            .get("Path")
            .filter(|p| !p.is_empty())
            .map(|p| unescape(p)),
        wm_class: get
            .get("StartupWMClass")
            .filter(|c| !c.is_empty())
            .map(|c| unescape(c)),
        listed: !yes("NoDisplay"),
    })
}

/// What `exec` runs, word by word, without its field codes (`%f`, `%U`, `%i` and the rest; `%%`
/// is a `%`), as the Desktop Entry Specification's `Exec` key says and GLib's parser reads it:
/// double quotes keep a word whole, and in them a backslash escapes `"`, `` ` ``, `$` and `\`
/// (before any other character it is kept); outside them a backslash escapes any character.
pub fn command(exec: &str) -> Vec<String> {
    let mut words: Vec<(String, bool)> = Vec::new();
    let mut word = String::new();
    let mut quoted = false;
    let mut had_quotes = false;
    let mut chars = exec.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                quoted = !quoted;
                had_quotes = true;
            }
            '\\' if quoted => match chars.peek() {
                Some(&n @ ('"' | '`' | '$' | '\\')) => {
                    chars.next();
                    word.push(n);
                }
                _ => word.push('\\'),
            },
            '\\' => match chars.next() {
                // A backslash before the line's end continues it.
                Some('\n') => {}
                Some(n) => word.push(n),
                None => word.push('\\'),
            },
            ' ' | '\t' if !quoted => {
                if !word.is_empty() || had_quotes {
                    words.push((std::mem::take(&mut word), had_quotes));
                }
                had_quotes = false;
            }
            // `%%` is a `%`; any other is a field code, which is nothing.
            '%' => {
                if chars.next() == Some('%') {
                    word.push('%');
                }
            }
            _ => word.push(c),
        }
    }
    if !word.is_empty() || had_quotes {
        words.push((word, had_quotes));
    }
    // A word that was only a field code is gone; a quoted empty word stays.
    words
        .into_iter()
        .filter(|(w, q)| !w.is_empty() || *q)
        .map(|(w, _)| w)
        .collect()
}

/// Whether a window whose `WM_CLASS` gives `names` (its instance and its class) is `entry`'s app:
/// its `StartupWMClass`, matched against either, if it says one; else its id (`org.kde.kwrite` or
/// its last part, `kwrite`), its program, or its name, any case.
pub fn matches(entry: &Entry, names: &[&str]) -> bool {
    let names: Vec<String> = names.iter().map(|n| n.to_lowercase()).collect();
    if let Some(c) = &entry.wm_class {
        return names.contains(&c.to_lowercase());
    }
    let stem = entry.id.trim_end_matches(".desktop").to_lowercase();
    let last = stem.rsplit('.').next().unwrap_or(&stem).to_owned();
    let program = command(&entry.exec)
        .first()
        .and_then(|p| Path::new(p).file_name())
        .map(|p| p.to_string_lossy().to_lowercase());
    [
        Some(stem),
        Some(last),
        program,
        Some(entry.name.to_lowercase()),
    ]
    .into_iter()
    .flatten()
    .any(|n| names.contains(&n))
}

/// A window's `WM_CLASS` property, as X holds it: its instance, then its class, each ended by a zero.
/// None, it gives neither; one alone, it is both.
pub fn wm_class(value: &[u8]) -> Option<(String, String)> {
    let mut parts = value
        .split(|b| *b == 0)
        .filter(|p| !p.is_empty())
        .map(|p| String::from_utf8_lossy(p).into_owned());
    let instance = parts.next()?;
    let class = parts.next().unwrap_or_else(|| instance.clone());
    Some((instance, class))
}

/// An entry's id from its file's path under an `applications` folder.
pub fn id_of(relative: &Path) -> String {
    relative
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("-")
}

/// The entries in the `applications` folders of the XDG data folders.
pub struct Apps {
    /// The `applications` folders, most preferred first.
    pub folders: Vec<PathBuf>,
}

impl Apps {
    /// This session's, from its environment.
    pub fn of_session() -> Self {
        let env = |k: &str| std::env::var(k).ok();
        let dirs = data_dirs(
            env("HOME").as_deref(),
            env("XDG_DATA_HOME").as_deref(),
            env("XDG_DATA_DIRS").as_deref(),
        );
        Self {
            folders: dirs.into_iter().map(|d| d.join("applications")).collect(),
        }
    }

    /// The entry with `id` (`.desktop` added if it hasn't it), in the most preferred folder that
    /// has it.
    pub fn by_id(&self, id: &str) -> Option<Entry> {
        let id = if id.ends_with(".desktop") {
            id.to_owned()
        } else {
            format!("{id}.desktop")
        };
        for f in &self.folders {
            if let Ok(text) = std::fs::read_to_string(f.join(&id)) {
                return parse(&id, &text);
            }
        }
        self.all().into_iter().find(|e| e.id == id)
    }

    /// Every app's entry, each id once (the most preferred folder's), by name.
    pub fn all(&self) -> Vec<Entry> {
        let mut seen = std::collections::HashSet::new();
        let mut out = Vec::new();
        for f in &self.folders {
            let mut files = Vec::new();
            walk(f, &mut files);
            files.sort();
            for p in files {
                let Ok(rel) = p.strip_prefix(f) else { continue };
                let id = id_of(rel);
                if !seen.insert(id.clone()) {
                    continue;
                }
                if let Some(e) = std::fs::read_to_string(&p)
                    .ok()
                    .and_then(|t| parse(&id, &t))
                {
                    out.push(e);
                }
            }
        }
        out.sort_by_key(|e| e.name.to_lowercase());
        out
    }

    /// The listed apps, for the Settings window to choose from: their ids and names, by name.
    pub fn listed(&self) -> Vec<(String, String)> {
        self.all()
            .into_iter()
            .filter(|e| e.listed)
            .map(|e| (e.id, e.name))
            .collect()
    }

    /// The app `key` names: the entry with that id (`….desktop`), or else the one whose windows have
    /// that `WM_CLASS`, a listed one first.
    pub fn find(&self, key: &str) -> Option<Entry> {
        if key.ends_with(".desktop")
            && let Some(e) = self.by_id(key)
        {
            return Some(e);
        }
        let all = self.all();
        all.iter()
            .find(|e| e.listed && matches(e, &[key]))
            .or_else(|| all.iter().find(|e| matches(e, &[key])))
            .cloned()
    }
}

/// The `.desktop` files under `dir`, at any depth.
fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(read) = std::fs::read_dir(dir) else {
        return;
    };
    for e in read.flatten() {
        let p = e.path();
        if p.is_dir() {
            walk(&p, out);
        } else if p.extension().is_some_and(|x| x == "desktop") {
            out.push(p);
        }
    }
}

/// The variables the AppImage runtime sets as HudKata starts from its AppImage: they tell of
/// HudKata's AppImage, and an app started with them would take it for its own.
const APPIMAGE_VARIABLES: [&str; 4] = ["APPIMAGE", "APPDIR", "ARGV0", "OWD"];

/// What runs `entry`'s app: its `Exec`, in its `Path`, in its own process group (so a Ctrl+C meant
/// for HudKata doesn't reach it), without the AppImage runtime's variables.
fn process(entry: &Entry) -> std::io::Result<std::process::Command> {
    use std::os::unix::process::CommandExt;
    let words = command(&entry.exec);
    let Some((program, args)) = words.split_first() else {
        return Err(std::io::Error::other("its Exec runs nothing"));
    };
    let mut c = std::process::Command::new(program);
    c.args(args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .process_group(0);
    for v in APPIMAGE_VARIABLES {
        c.env_remove(v);
    }
    if let Some(p) = entry.path.as_deref().filter(|p| Path::new(p).is_dir()) {
        c.current_dir(p);
    }
    Ok(c)
}

/// Starts `entry`'s app ([`process`]), its process reaped once it ends: its process id.
pub fn start(entry: &Entry) -> std::io::Result<u32> {
    let mut child = process(entry)?.spawn()?;
    let pid = child.id();
    std::thread::spawn(move || child.wait());
    Ok(pid)
}

#[cfg(test)]
mod tests {
    use super::*;

    const KWRITE: &str = "[Desktop Entry]\n\
        Type=Application\n\
        Exec=kwrite %U\n\
        Icon=kwrite\n\
        Name=KWrite\n\
        Name[de]=KWrite DE\n\
        GenericName=Text Editor\n\
        [Desktop Action new]\n\
        Exec=kwrite --new\n";

    fn kwrite() -> Entry {
        parse("org.kde.kwrite.desktop", KWRITE).expect("an app")
    }

    #[test]
    fn an_entry_is_read_from_its_own_group_untranslated() {
        let e = kwrite();
        assert_eq!(e.name, "KWrite");
        assert_eq!(e.exec, "kwrite %U", "not its action's");
        assert_eq!((e.path, e.wm_class), (None, None));
        assert!(e.listed);
        let t = "[Desktop Entry]\nType=Application\nExec=x\nStartupWMClass=Gnome-terminal\n\
                 Path=/tmp\nNoDisplay=true\n# Name=Not this\n";
        let e = parse("x.desktop", t).unwrap();
        assert_eq!(e.wm_class.as_deref(), Some("Gnome-terminal"));
        assert_eq!(e.path.as_deref(), Some("/tmp"));
        assert_eq!(e.name, "x", "no name: its id");
        assert!(!e.listed);
    }

    #[test]
    fn only_an_apps_entry_with_something_to_run_is_one() {
        assert_eq!(
            parse("a.desktop", "[Desktop Entry]\nType=Link\nExec=x\n"),
            None
        );
        assert_eq!(
            parse("a.desktop", "[Desktop Entry]\nType=Application\n"),
            None
        );
        assert_eq!(
            parse("a.desktop", "[Desktop Entry]\nType=Application\nExec=\n"),
            None
        );
        let hidden = "[Desktop Entry]\nType=Application\nExec=x\nHidden=true\n";
        assert_eq!(parse("a.desktop", hidden), None, "deleted by the user");
        let terminal = "[Desktop Entry]\nType=Application\nExec=htop\nTerminal=true\n";
        assert_eq!(parse("htop.desktop", terminal), None, "run in a terminal");
        assert_eq!(parse("a.desktop", "Type=Application\nExec=x\n"), None);
    }

    /// R2.4: started without its field codes.
    #[test]
    fn its_command_has_no_field_codes() {
        assert_eq!(command("kwrite %U"), vec!["kwrite"]);
        assert_eq!(
            command("/usr/bin/app --a=%f -x %i 100%% %c"),
            vec!["/usr/bin/app", "--a=", "-x", "100%"]
        );
        assert_eq!(
            command(r#""/opt/My App/run" "a \"b\"" '' %k"#),
            vec!["/opt/My App/run", "a \"b\"", "''"]
        );
        assert_eq!(
            command(r#"x """#),
            vec!["x", ""],
            "a quoted empty word stays"
        );
        assert_eq!(command("  "), Vec::<String>::new());
        assert_eq!(command("x %"), vec!["x"]);
    }

    /// R2.4: a desktop entry's strings unescaped, then its `Exec` read as the Desktop Entry
    /// Specification says, as GLib does: a backslash outside quotes escapes any character; in
    /// them, only `"`, `` ` ``, `$` and `\`.
    #[test]
    fn its_command_is_unescaped_as_the_spec_says() {
        assert_eq!(unescape(r"a\sb\tc\nd\re\\f\q\"), "a b\tc\nd\re\\f\\q\\");
        assert_eq!(
            command(r#"a\ b c\\d \"e x\"#),
            vec!["a b", r"c\d", "\"e", r"x\"]
        );
        assert_eq!(
            command(r#""x\y" "\$HOME" "a\\b" "\`""#),
            vec![r"x\y", "$HOME", r"a\b", "`"]
        );
        assert_eq!(command("a\\\nb"), vec!["ab"], "a line continued");
        // Four backslashes in the file are one in a quoted word, as the spec's example says.
        let e = parse(
            "a.desktop",
            "[Desktop Entry]\nType=Application\nExec=\"/opt/a\\\\\\\\b/run\" \\$x\n",
        )
        .unwrap();
        assert_eq!(e.exec, r#""/opt/a\\b/run" \$x"#);
        assert_eq!(command(&e.exec), vec![r"/opt/a\b/run", "$x"]);
    }

    /// R2.3, R2.4: a window's `WM_CLASS` is its app's when the entry names it, else by its id, its
    /// program or its name; its instance or its class.
    #[test]
    fn a_window_is_known_by_its_wm_class() {
        let e = kwrite();
        for class in ["kwrite", "KWrite", "org.kde.kwrite"] {
            assert!(matches(&e, &[class]), "{class}");
        }
        assert!(matches(&e, &["kwrite", "Kwrite-app"]), "by its instance");
        assert!(!matches(&e, &["kate", "Kate"]));
        let named = Entry {
            wm_class: Some("Gnome-terminal".into()),
            ..parse("org.gnome.Terminal.desktop", KWRITE).unwrap()
        };
        assert!(matches(&named, &["gnome-terminal"]));
        assert!(!matches(&named, &["kwrite"]), "only the class it names");
        // StartupWMClass names either half: Chrome's web apps give theirs as the instance.
        let app = Entry {
            wm_class: Some("crx_abc".into()),
            ..kwrite()
        };
        assert!(matches(&app, &["crx_abc", "Google-chrome"]), "the instance");
        assert!(
            matches(&named, &["gnome-terminal-server", "Gnome-terminal"]),
            "the class"
        );
        assert!(!matches(&app, &["google-chrome", "Google-chrome"]));
    }

    #[test]
    fn wm_class_is_its_instance_and_its_class() {
        assert_eq!(
            wm_class(b"crx_abc\0Google-chrome\0"),
            Some(("crx_abc".into(), "Google-chrome".into()))
        );
        assert_eq!(wm_class(b"xterm\0"), Some(("xterm".into(), "xterm".into())));
        assert_eq!(wm_class(b""), None);
    }

    #[test]
    fn the_data_folders_and_ids() {
        assert_eq!(
            data_dirs(Some("/home/u"), None, None),
            vec![
                PathBuf::from("/home/u/.local/share"),
                PathBuf::from("/usr/local/share"),
                PathBuf::from("/usr/share")
            ]
        );
        assert_eq!(
            data_dirs(None, Some("/d"), Some("/a::/b")),
            vec![
                PathBuf::from("/d"),
                PathBuf::from("/a"),
                PathBuf::from("/b")
            ]
        );
        assert_eq!(data_dirs(None, Some(""), Some("")).len(), 2);
        assert_eq!(id_of(Path::new("kde4/kate.desktop")), "kde4-kate.desktop");
    }

    /// The entries in folders: each id once, the most preferred's; found by id or by `WM_CLASS`.
    #[test]
    fn entries_are_found_in_their_folders() {
        let root = std::env::temp_dir().join(format!("hudkata-apps-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (mine, system) = (root.join("mine"), root.join("system"));
        std::fs::create_dir_all(mine.join("kde4")).unwrap();
        std::fs::create_dir_all(&system).unwrap();
        let mut mine_kwrite = KWRITE.replace("Name=KWrite", "Name=My KWrite");
        mine_kwrite.push('\n');
        std::fs::write(mine.join("org.kde.kwrite.desktop"), mine_kwrite).unwrap();
        std::fs::write(system.join("org.kde.kwrite.desktop"), KWRITE).unwrap();
        std::fs::write(
            mine.join("kde4/kate.desktop"),
            "[Desktop Entry]\nType=Application\nExec=kate\nName=Kate\nNoDisplay=true\n",
        )
        .unwrap();
        std::fs::write(system.join("notes.txt"), "not an entry").unwrap();
        std::fs::write(
            system.join("htop.desktop"),
            "[Desktop Entry]\nType=Application\nExec=htop\nName=htop\nTerminal=true\n",
        )
        .unwrap();
        let apps = Apps {
            folders: vec![mine.clone(), system.clone(), root.join("none")],
        };
        let all = apps.all();
        assert_eq!(all.len(), 2);
        assert_eq!(all[1].name, "My KWrite", "the preferred folder's");
        assert_eq!(
            apps.listed(),
            vec![("org.kde.kwrite.desktop".into(), "My KWrite".into())]
        );
        assert_eq!(apps.by_id("org.kde.kwrite").unwrap().name, "My KWrite");
        assert_eq!(apps.by_id("kde4-kate.desktop").unwrap().name, "Kate");
        assert_eq!(apps.by_id("nothing.desktop"), None);
        assert_eq!(
            apps.find("org.kde.kwrite.desktop").unwrap().name,
            "My KWrite"
        );
        assert_eq!(
            apps.find("kwrite").unwrap().name,
            "My KWrite",
            "by WM_CLASS"
        );
        assert_eq!(
            apps.find("kate").unwrap().name,
            "Kate",
            "an unlisted one too"
        );
        assert_eq!(apps.find("gimp"), None);
        assert_eq!(apps.find("htop"), None, "run in a terminal: not one");
        assert_eq!(apps.by_id("htop.desktop"), None);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// R2.4: started, and reaped once it ends.
    #[test]
    fn an_app_is_started_by_its_exec() {
        let e = parse(
            "t.desktop",
            "[Desktop Entry]\nType=Application\nExec=true %U\nPath=/\n",
        )
        .unwrap();
        assert!(start(&e).unwrap() > 0);
        let none = Entry {
            exec: "%U".into(),
            ..e.clone()
        };
        assert!(start(&none).is_err());
        let missing = Entry {
            exec: "/no/such/program".into(),
            ..e
        };
        assert!(start(&missing).is_err());
    }

    /// R2.4: an app started from HudKata's AppImage isn't told of it: the runtime's variables are
    /// left out.
    #[test]
    fn an_app_started_has_none_of_the_appimages_variables() {
        let e = parse(
            "t.desktop",
            "[Desktop Entry]\nType=Application\nExec=true\n",
        )
        .unwrap();
        let c = process(&e).unwrap();
        let removed: Vec<_> = c
            .get_envs()
            .filter(|(_, v)| v.is_none())
            .map(|(k, _)| k.to_string_lossy().into_owned())
            .collect();
        for v in ["APPIMAGE", "APPDIR", "ARGV0", "OWD"] {
            assert!(removed.iter().any(|r| r == v), "{v}");
        }
    }
}
