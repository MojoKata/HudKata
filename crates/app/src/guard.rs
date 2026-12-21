//! One at a time (DEVELOP.md, "HudKata Next"): HudKata Next and the proof of concept take the same
//! keys, so only one of them runs. Started while the proof of concept runs, HudKata Next says to quit
//! it and exits, doing nothing to it. When the proof of concept starts while HudKata Next runs,
//! HudKata Next steps aside: it brings its windows back (it has none out of sight yet), keeps its
//! HUDs, says why, and quits.

/// The app's name, as the menu bar and its alerts give it.
pub const NAME: &str = "HudKata Next";

/// The proof of concept's bundle id.
pub const PROOF_OF_CONCEPT: &str = "com.mojokata.hudkata";

/// What HudKata Next says when the proof of concept is in its way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Notice {
    /// Not starting, as the proof of concept runs.
    Refuse,
    /// Quitting, as the proof of concept started.
    StepAside,
}

impl Notice {
    /// The alert's title.
    pub fn title(self) -> &'static str {
        match self {
            Notice::Refuse => "HudKata is running",
            Notice::StepAside => "HudKata started, so HudKata Next quits",
        }
    }

    /// The alert's text.
    pub fn text(self) -> &'static str {
        match self {
            Notice::Refuse => {
                "HudKata Next and HudKata take the same keys, so only one runs at a time. Quit \
                 HudKata from its menu bar item (Quit HudKata), then open HudKata Next again."
            }
            Notice::StepAside => {
                "HudKata Next and HudKata take the same keys, so only one runs at a time. HudKata \
                 Next has brought its windows back and kept its HUDs; open it again once HudKata \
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
        assert!(!in_the_way([
            "com.apple.Safari",
            "com.mojokata.hudkata.next"
        ]));
        assert!(!in_the_way([]));
    }

    #[test]
    fn refusing_says_how_to_quit_the_proof_of_concept() {
        assert!(Notice::Refuse.text().contains("Quit HudKata"));
        assert!(Notice::Refuse.title().contains("running"));
    }

    #[test]
    fn stepping_aside_says_the_huds_are_kept() {
        assert!(Notice::StepAside.text().contains("kept its HUDs"));
        assert!(Notice::StepAside.title().contains("quits"));
    }
}
