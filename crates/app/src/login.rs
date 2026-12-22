//! Starting at login (R7.2), as the system keeps it, so what the Settings window shows can't drift
//! from what happens: on Linux an XDG autostart entry for this program
//! (`$XDG_CONFIG_HOME/autostart/hudkata.desktop`); on macOS HudKata as a login item
//! (`SMAppService.mainApp`), which the user may also have to approve in System Settings.

/// Whether HudKata starts at login.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Login {
    /// It does.
    On,
    /// It doesn't.
    Off,
    /// Asked for, and waiting on the user's approval in System Settings (macOS).
    NeedsApproval,
}

#[cfg(target_os = "linux")]
mod imp {
    use super::Login;
    use std::path::PathBuf;

    fn entry() -> PathBuf {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                std::env::var_os("HOME")
                    .map(PathBuf::from)
                    .unwrap_or_default()
                    .join(".config")
            })
            .join("autostart/hudkata.desktop")
    }

    /// What starts: the AppImage itself when run from one (its program is in a folder mounted only
    /// while it runs), else this program.
    fn program() -> Option<PathBuf> {
        std::env::var_os("APPIMAGE")
            .map(PathBuf::from)
            .or_else(|| std::env::current_exe().ok())
    }

    pub fn state() -> Login {
        match std::fs::read_to_string(entry()) {
            Ok(t) if t.contains("Name=HudKata") && !t.contains("Hidden=true") => Login::On,
            _ => Login::Off,
        }
    }

    pub fn set(on: bool) -> Result<Login, String> {
        let entry = entry();
        if on {
            let me = program().ok_or("this program's path is unknown")?;
            if let Some(dir) = entry.parent() {
                std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
            }
            let text = format!(
                "[Desktop Entry]\nType=Application\nName=HudKata\nComment=Any window, slid in from a display's edge\nExec=\"{}\"\nX-GNOME-Autostart-enabled=true\n",
                me.display()
            );
            std::fs::write(&entry, text).map_err(|e| e.to_string())?;
        } else if state() == Login::On {
            std::fs::remove_file(&entry).map_err(|e| e.to_string())?;
        }
        Ok(state())
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use super::Login;
    use objc2_service_management::{SMAppService, SMAppServiceStatus};

    pub fn state() -> Login {
        // SAFETY: a class method and a property read, on any thread.
        let status = unsafe { SMAppService::mainAppService().status() };
        match status {
            SMAppServiceStatus::Enabled => Login::On,
            SMAppServiceStatus::RequiresApproval => Login::NeedsApproval,
            _ => Login::Off,
        }
    }

    pub fn set(on: bool) -> Result<Login, String> {
        // SAFETY: as above; registering and unregistering report their errors.
        let done = unsafe {
            let app = SMAppService::mainAppService();
            if on {
                app.registerAndReturnError()
            } else {
                app.unregisterAndReturnError()
            }
        };
        done.map_err(|e| e.localizedDescription().to_string())?;
        Ok(state())
    }

    /// Opens System Settings at Login Items, for the user's approval.
    pub fn open_login_items() {
        // SAFETY: a class method.
        unsafe { SMAppService::openSystemSettingsLoginItems() };
    }
}

pub use imp::*;

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    /// R7.2: the autostart entry is what says it's on; turned on and off, it's there and gone; one
    /// turned off elsewhere (`Hidden=true`) is off.
    #[test]
    fn the_autostart_entry_is_the_state() {
        let dir = std::env::temp_dir().join(format!("hudkata-login-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        // SAFETY: this crate's only test that sets it, and nothing else reads it here.
        unsafe { std::env::set_var("XDG_CONFIG_HOME", &dir) };
        assert_eq!(state(), Login::Off);
        assert_eq!(set(true), Ok(Login::On));
        let entry = dir.join("autostart/hudkata.desktop");
        let text = std::fs::read_to_string(&entry).unwrap();
        assert!(text.contains("Name=HudKata") && text.contains("Exec=\""));
        std::fs::write(&entry, format!("{text}Hidden=true\n")).unwrap();
        assert_eq!(state(), Login::Off);
        assert_eq!(set(true), Ok(Login::On));
        assert_eq!(set(false), Ok(Login::Off));
        assert!(!entry.exists());
        assert_eq!(set(false), Ok(Login::Off));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
