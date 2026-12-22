//! HudKata Next's HUDs carried over, once, as it became HudKata (Dec 21): on HudKata's first start,
//! HudKata Next's `huds.json` takes the place of the proof of concept's in `HudKata/`, which is kept
//! beside it as `huds.poc.json`; HudKata Next's is then renamed `huds.carried.json`, so it happens
//! once.

use std::io;
use std::path::Path;

/// HudKata Next's folder, under Application Support.
pub const NEXT: &str = "HudKata Next";
/// HudKata's.
pub const OURS: &str = "HudKata";

/// Carries HudKata Next's HUDs over into HudKata's folder under `support` (Application Support), if
/// they haven't been yet: what was done, in words, or None.
pub fn carry_over(support: &Path) -> io::Result<Option<String>> {
    let next = support.join(NEXT).join("huds.json");
    if !next.is_file() {
        return Ok(None);
    }
    let dir = support.join(OURS);
    std::fs::create_dir_all(&dir)?;
    let ours = dir.join("huds.json");
    let poc = dir.join("huds.poc.json");
    let mut said = String::from("HudKata Next's HUDs carried over");
    if ours.is_file() && !poc.exists() {
        std::fs::rename(&ours, &poc)?;
        said.push_str("; the proof of concept's kept as huds.poc.json");
    }
    std::fs::copy(&next, &ours)?;
    std::fs::rename(&next, support.join(NEXT).join("huds.carried.json"))?;
    Ok(Some(said))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;

    fn folder(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("hudkata-carry-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn read(p: PathBuf) -> String {
        fs::read_to_string(p).unwrap()
    }

    #[test]
    fn next_huds_replace_the_proof_of_concepts_once() {
        let d = folder("both");
        fs::create_dir_all(d.join(NEXT)).unwrap();
        fs::create_dir_all(d.join(OURS)).unwrap();
        fs::write(d.join(NEXT).join("huds.json"), "next").unwrap();
        fs::write(d.join(OURS).join("huds.json"), "poc").unwrap();
        let said = carry_over(&d).unwrap().unwrap();
        assert!(said.contains("huds.poc.json"), "{said}");
        assert_eq!(read(d.join(OURS).join("huds.json")), "next");
        assert_eq!(read(d.join(OURS).join("huds.poc.json")), "poc");
        assert_eq!(read(d.join(NEXT).join("huds.carried.json")), "next");
        // Once: HudKata's own HUDs since then stay.
        fs::write(d.join(OURS).join("huds.json"), "since").unwrap();
        assert_eq!(carry_over(&d).unwrap(), None);
        assert_eq!(read(d.join(OURS).join("huds.json")), "since");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn with_no_proof_of_concepts_they_are_simply_copied() {
        let d = folder("next");
        fs::create_dir_all(d.join(NEXT)).unwrap();
        fs::write(d.join(NEXT).join("huds.json"), "next").unwrap();
        assert_eq!(
            carry_over(&d).unwrap().as_deref(),
            Some("HudKata Next's HUDs carried over")
        );
        assert_eq!(read(d.join(OURS).join("huds.json")), "next");
        assert!(!d.join(OURS).join("huds.poc.json").exists());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn with_no_hudkata_next_nothing_happens() {
        let d = folder("none");
        assert_eq!(carry_over(&d).unwrap(), None);
        assert!(!d.join(OURS).exists());
        let _ = fs::remove_dir_all(&d);
    }
}
