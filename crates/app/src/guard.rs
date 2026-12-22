//! One at a time (DEVELOP.md, "HudKata-POC"): HudKata and HudKata-POC, the proof of concept kept but
//! not built, take the same keys, so only one of them runs. Started while HudKata-POC runs, HudKata
//! says to quit it and exits, doing nothing to it. When HudKata-POC starts while HudKata runs, HudKata
//! steps aside: it brings its windows back, keeps its HUDs, says why, and quits.

/// The app's name, as the menu bar and its alerts give it.
pub const NAME: &str = "HudKata";

/// The proof of concept's bundle id.
pub const PROOF_OF_CONCEPT: &str = "com.mojokata.hudkata.poc";

/// What HudKata says when HudKata-POC is in its way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Notice {
    /// Not starting, as HudKata-POC runs.
    Refuse,
    /// Quitting, as HudKata-POC started.
    StepAside,
}

impl Notice {
    /// The alert's title.
    pub fn title(self) -> &'static str {
        match self {
            Notice::Refuse => "HudKata-POC is running",
            Notice::StepAside => "HudKata-POC started, so HudKata quits",
        }
    }

    /// The alert's text.
    pub fn text(self) -> &'static str {
        match self {
            Notice::Refuse => {
                "HudKata and HudKata-POC take the same keys, so only one runs at a time. Quit \
                 HudKata-POC from its menu bar item (Quit HudKata-POC), then open HudKata again."
            }
            Notice::StepAside => {
                "HudKata and HudKata-POC take the same keys, so only one runs at a time. HudKata \
                 has brought its windows back and kept its HUDs; open it again once HudKata-POC \
                 has quit."
            }
        }
    }
}

/// Whether any of the running apps' bundle ids is the proof of concept's.
pub fn in_the_way<'a>(running: impl IntoIterator<Item = &'a str>) -> bool {
    running.into_iter().any(|id| id == PROOF_OF_CONCEPT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_proof_of_concept_is_in_the_way() {
        assert!(in_the_way(["com.apple.Safari", PROOF_OF_CONCEPT]));
        assert!(!in_the_way(["com.apple.Safari", "com.mojokata.hudkata"]));
        assert!(!in_the_way([]));
    }

    #[test]
    fn refusing_says_how_to_quit_the_proof_of_concept() {
        assert!(Notice::Refuse.text().contains("Quit HudKata-POC"));
        assert!(Notice::Refuse.title().contains("running"));
    }

    #[test]
    fn stepping_aside_says_the_huds_are_kept() {
        assert!(Notice::StepAside.text().contains("kept its HUDs"));
        assert!(Notice::StepAside.title().contains("quits"));
    }
}
