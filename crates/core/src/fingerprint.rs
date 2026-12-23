//! Knowing a window again once it has gone (R2.3): of its app's windows, the one its fingerprint
//! scores best: the file it shows, then its title, the very title it last had above one its title
//! pattern stands for (learned from the titles the window showed, or set by hand;
//! [`crate::pattern`]), then the frame it had shown; of those that tie, the front-most. A pattern
//! with no character of its own (`*`, `*?*`) stands for any title, so it tells no window apart. A minimized window isn't a candidate. As HudKata starts, only a
//! strong match counts: the document or the frame (R2.8).

use crate::geometry::Rect;

/// What a HUD knows of its window.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Fingerprint {
    /// The file it showed.
    pub document: Option<String>,
    /// The title it last had.
    pub title: String,
    /// Its title pattern: the titles it may have (R2.3), as [`crate::pattern::matches`] reads it.
    pub pattern: String,
    /// Its frame as it last showed.
    pub frame: Option<Rect>,
}

/// A window that might be it.
#[derive(Clone, Debug, PartialEq)]
pub struct Candidate {
    /// The file it shows.
    pub document: Option<String>,
    /// Its title.
    pub title: String,
    /// Its frame.
    pub frame: Rect,
    /// Whether it is minimized.
    pub minimized: bool,
    /// Its place front to back among its app's windows; none, not on screen.
    pub rank: Option<usize>,
}

/// How a window was known again.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Score {
    /// By its document.
    pub document: bool,
    /// By its title: the one it last had, or one its pattern stands for.
    pub title: bool,
    /// By the very title it last had.
    pub exact: bool,
    /// By its frame.
    pub frame: bool,
}

impl Score {
    fn value(self) -> u32 {
        u32::from(self.document) * 8
            + u32::from(self.exact) * 4
            + u32::from(self.title) * 2
            + u32::from(self.frame)
    }

    /// A strong match: by the document or the frame (R2.8).
    pub fn strong(self) -> bool {
        self.document || self.frame
    }
}

/// Two frames within 4 points of each other, all round, are the same.
pub fn same_frame(a: Rect, b: Rect) -> bool {
    a.distance(b) < 4.0
}

/// The score of `c` against `f`.
pub fn score(f: &Fingerprint, c: &Candidate) -> Score {
    let exact = !f.title.is_empty() && f.title == c.title;
    Score {
        document: f.document.is_some() && f.document == c.document,
        title: exact
            || (crate::pattern::tells(&f.pattern) && crate::pattern::matches(&f.pattern, &c.title)),
        exact,
        frame: f.frame.is_some_and(|r| same_frame(r, c.frame)),
    }
}

/// The best of `candidates` by its place in them, and how; `strong_only`, only a strong match.
pub fn best(
    f: &Fingerprint,
    candidates: &[Candidate],
    strong_only: bool,
) -> Option<(usize, Score)> {
    candidates
        .iter()
        .enumerate()
        .filter(|(_, c)| !c.minimized)
        .map(|(i, c)| (i, score(f, c), c.rank.unwrap_or(usize::MAX)))
        .filter(|(_, s, _)| !strong_only || s.strong())
        .min_by(|a, b| {
            b.1.value()
                .cmp(&a.1.value())
                .then(a.2.cmp(&b.2))
                .then(a.0.cmp(&b.0))
        })
        .map(|(i, s, _)| (i, s))
}

#[cfg(test)]
mod tests {
    use super::*;

    const AT: Rect = Rect::new(420.0, 25.0, 600.0, 400.0);

    fn c(document: Option<&str>, title: &str, frame: Rect, rank: usize) -> Candidate {
        Candidate {
            document: document.map(Into::into),
            title: title.into(),
            frame,
            minimized: false,
            rank: Some(rank),
        }
    }

    fn print() -> Fingerprint {
        Fingerprint {
            document: Some("note.txt".into()),
            title: "note".into(),
            pattern: "note".into(),
            frame: Some(AT),
        }
    }

    /// R2.3: the document first, then the title, then the frame.
    #[test]
    fn the_strongest_hint_wins() {
        let elsewhere = Rect::new(0.0, 0.0, 300.0, 300.0);
        let cs = vec![
            c(None, "note", AT, 0),
            c(Some("note.txt"), "other", elsewhere, 1),
        ];
        assert_eq!(
            best(&print(), &cs, false),
            Some((
                1,
                Score {
                    document: true,
                    title: false,
                    exact: false,
                    frame: false
                }
            ))
        );
        let cs = vec![c(None, "other", AT, 0), c(None, "note", elsewhere, 1)];
        assert_eq!(
            best(&print(), &cs, false).unwrap().0,
            1,
            "the title over the frame"
        );
    }

    /// R2.3: of windows that tie, the front-most.
    #[test]
    fn a_tie_goes_to_the_front_most() {
        let cs = vec![
            c(None, "x", AT, 3),
            c(None, "y", AT, 1),
            c(None, "z", AT, 2),
        ];
        assert_eq!(best(&print(), &cs, false).unwrap().0, 1);
        let off = Candidate {
            rank: None,
            ..c(None, "x", AT, 0)
        };
        let cs = vec![off, c(None, "y", AT, 5)];
        assert_eq!(
            best(&print(), &cs, false).unwrap().0,
            1,
            "on screen before off it"
        );
    }

    /// R2.3: a minimized window isn't a candidate.
    #[test]
    fn a_minimized_window_isnt_a_candidate() {
        let cs = vec![Candidate {
            minimized: true,
            ..c(Some("note.txt"), "note", AT, 0)
        }];
        assert_eq!(best(&print(), &cs, false), None);
    }

    /// R2.8: as HudKata starts, only the document or the frame.
    #[test]
    fn at_start_only_a_strong_match() {
        let cs = vec![c(None, "note", Rect::new(0.0, 0.0, 300.0, 300.0), 0)];
        assert_eq!(best(&print(), &cs, true), None);
        assert_eq!(best(&print(), &cs, false).unwrap().0, 0);
        let cs = vec![c(None, "", Rect::new(421.0, 26.0, 600.0, 400.0), 0)];
        assert!(best(&print(), &cs, true).unwrap().1.strong());
    }

    /// R2.3: the title by its pattern, ignoring case.
    #[test]
    fn the_title_is_scored_by_its_pattern() {
        let f = Fingerprint {
            pattern: "Inbox (*) — Mail".into(),
            ..print()
        };
        let elsewhere = Rect::new(0.0, 0.0, 300.0, 300.0);
        let cs = vec![
            c(None, "Inbox (3) — Notes", AT, 0),
            c(None, "INBOX (12) — Mail", elsewhere, 1),
        ];
        let (k, s) = best(&f, &cs, false).unwrap();
        assert_eq!((k, s.title), (1, true));
    }

    /// R2.3: the very title it last had over one its pattern stands for, even behind it.
    #[test]
    fn its_very_title_over_its_pattern() {
        let f = Fingerprint {
            title: "Inbox (3) — Mail".into(),
            pattern: "* — Mail".into(),
            ..print()
        };
        let elsewhere = Rect::new(0.0, 0.0, 300.0, 300.0);
        let cs = vec![
            c(None, "Drafts — Mail", elsewhere, 0),
            c(None, "Inbox (3) — Mail", elsewhere, 1),
        ];
        let (k, s) = best(&f, &cs, false).unwrap();
        assert_eq!((k, s.title, s.exact), (1, true, true));
        let (_, s) = best(&f, &cs[..1], false).unwrap();
        assert_eq!((s.title, s.exact), (true, false), "by its pattern");
        // Its very title and its frame still below its document.
        let cs = vec![
            c(None, "Inbox (3) — Mail", AT, 0),
            c(Some("note.txt"), "other", elsewhere, 1),
        ];
        assert_eq!(best(&f, &cs, false).unwrap().0, 1);
    }

    /// R2.3: a pattern with no character of its own stands for any title: no hint.
    #[test]
    fn a_pattern_of_wildcards_alone_tells_nothing() {
        let elsewhere = Rect::new(0.0, 0.0, 300.0, 300.0);
        for p in ["*", "*?*", "???", ""] {
            let f = Fingerprint {
                title: "Inbox (3) — Mail".into(),
                pattern: p.into(),
                ..print()
            };
            let cs = vec![c(None, "Drafts", elsewhere, 0)];
            assert!(!best(&f, &cs, false).unwrap().1.title, "{p:?}");
        }
        let f = Fingerprint {
            pattern: "*a*".into(),
            ..print()
        };
        assert!(
            score(&f, &c(None, "Drafts", AT, 0)).title,
            "one letter is a hint"
        );
    }

    #[test]
    fn an_empty_title_or_no_document_scores_nothing() {
        let f = Fingerprint::default();
        let cs = vec![c(None, "", AT, 0)];
        assert_eq!(best(&f, &cs, false), Some((0, Score::default())));
        assert!(!Score::default().strong());
    }
}
