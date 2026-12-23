//! A HUD's title pattern (R2.3, R7.2): the titles its window may have, with `*` for any text and `?`
//! for one character, ignoring case, matching the whole title. HudKata learns it from the titles the
//! window shows while bound: what stays the same is kept, what changes becomes `*`; a title seen once
//! teaches nothing, so the pattern starts as that title. The user can set one by hand in Settings,
//! which is then no longer learned over.

/// A learned stretch of text this short, with changes on both sides, is a coincidence, not part of
/// the title's shape (`Untitled` and `notes.txt` share a `t`, which says nothing): it becomes `*`.
const SHORTEST: usize = 3;

/// Above this many title characters times pattern characters, learning compares only the first
/// [`LONGEST`] of each, and what follows becomes `*`.
const MOST: usize = 1 << 20;

/// How much of a long title and pattern learning compares.
const LONGEST: usize = 1000;
const _: () = assert!((LONGEST + 1) * (LONGEST + 1) <= MOST);

fn lower(s: &str) -> Vec<char> {
    s.chars().flat_map(char::to_lowercase).collect()
}

fn same(a: char, b: char) -> bool {
    a == b || a.to_lowercase().eq(b.to_lowercase())
}

/// Whether `title` is one `pattern` stands for: the whole of it, ignoring case, `*` any text (none
/// too) and `?` one character.
pub fn matches(pattern: &str, title: &str) -> bool {
    let (p, t) = (lower(pattern), lower(title));
    let (mut i, mut j) = (0, 0);
    // The last `*` seen, and where in the title it was taking up from.
    let mut star: Option<(usize, usize)> = None;
    while j < t.len() {
        match p.get(i) {
            Some('*') => {
                star = Some((i, j));
                i += 1;
            }
            Some(&c) if c == '?' || c == t[j] => {
                i += 1;
                j += 1;
            }
            _ => match star {
                // The `*` takes one more character, and the rest is tried again after it.
                Some((si, sj)) => {
                    star = Some((si, sj + 1));
                    i = si + 1;
                    j = sj + 1;
                }
                None => return false,
            },
        }
    }
    p[i..].iter().all(|&c| c == '*')
}

/// Whether `pattern` tells titles apart: it has a character of its own, not only `*` and `?`, which
/// stand for any title, or any of a length (R2.3).
pub fn tells(pattern: &str) -> bool {
    pattern.chars().any(|c| c != '*' && c != '?')
}

/// A piece of a pattern: one character, or a wildcard.
#[derive(Clone, Copy, PartialEq)]
enum Piece {
    Char(char),
    Any,
}

fn pieces(pattern: &str) -> Vec<Piece> {
    pattern
        .chars()
        .map(|c| match c {
            '*' | '?' => Piece::Any,
            c => Piece::Char(c),
        })
        .collect()
}

/// `pattern` taught `title`, a title its window showed: unchanged if it already stands for it; else
/// the characters both keep in order, the most there are, each stretch the two don't share a `*`.
/// The result stands for `title` and for every title `pattern` did. Two too long to compare whole
/// are compared over their first [`LONGEST`] characters, and the rest of either is a `*`.
pub fn learn(pattern: &str, title: &str) -> String {
    if matches(pattern, title) {
        return pattern.to_string();
    }
    let mut p = pieces(pattern);
    let mut t: Vec<char> = title.chars().collect();
    let cut = (p.len() + 1) * (t.len() + 1) > MOST;
    if cut {
        p.truncate(LONGEST);
        t.truncate(LONGEST);
    }
    let (n, m) = (p.len(), t.len());
    // kept[i][j]: the most characters of p[i..] and t[j..] that can be kept, in order.
    let w = m + 1;
    let mut kept = vec![0u32; (n + 1) * w];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            let both = match p[i] {
                Piece::Char(c) if same(c, t[j]) => 1 + kept[(i + 1) * w + j + 1],
                _ => 0,
            };
            kept[i * w + j] = both.max(kept[(i + 1) * w + j]).max(kept[i * w + j + 1]);
        }
    }
    // The pattern's characters kept, the rest gaps (none).
    let mut out: Vec<Option<char>> = Vec::new();
    let gap = |out: &mut Vec<Option<char>>| {
        if out.last() != Some(&None) {
            out.push(None);
        }
    };
    let (mut i, mut j) = (0, 0);
    while i < n && j < m {
        match p[i] {
            Piece::Char(c) if same(c, t[j]) && kept[i * w + j] == 1 + kept[(i + 1) * w + j + 1] => {
                out.push(Some(c));
                i += 1;
                j += 1;
            }
            _ if kept[(i + 1) * w + j] >= kept[i * w + j + 1] => {
                gap(&mut out);
                i += 1;
            }
            _ => {
                gap(&mut out);
                j += 1;
            }
        }
    }
    if i < n || j < m || cut {
        gap(&mut out);
    }
    tidy(&out)
}

/// The pattern `out` spells, its gaps `*`, each short stretch between two gaps made part of them.
fn tidy(out: &[Option<char>]) -> String {
    let mut s = String::new();
    let mut k = 0;
    while k < out.len() {
        if out[k].is_none() {
            if !s.ends_with('*') {
                s.push('*');
            }
            k += 1;
            continue;
        }
        let end = out[k..]
            .iter()
            .position(Option::is_none)
            .map_or(out.len(), |e| k + e);
        let between = k > 0 && end < out.len();
        if !(between && end - k < SHORTEST) {
            s.extend(out[k..end].iter().flatten());
        }
        k = end;
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    /// R2.3: `*` is any text, `?` one character, the whole title, any case.
    #[test]
    fn a_pattern_matches_the_whole_title_ignoring_case() {
        assert!(matches("Inbox (*) — Mail", "Inbox (12) — Mail"));
        assert!(matches("Inbox (*) — Mail", "inbox () — MAIL"));
        assert!(!matches("Inbox (*) — Mail", "Inbox (12) — Mail 2"));
        assert!(matches("note?.txt", "note1.txt"));
        assert!(!matches("note?.txt", "note.txt"));
        assert!(!matches("note?.txt", "note12.txt"));
        assert!(matches("*", ""));
        assert!(matches("**a*", "xyza"));
        assert!(!matches("a", ""));
        assert!(!matches("", "a"));
        assert!(matches("", ""));
        assert!(matches("*.txt — *", "notes.txt — KWrite"));
        assert!(!matches("*.txt — *", "notes.md — KWrite"));
        assert!(matches("ÉTÉ", "été"));
    }

    /// R2.3: what changes between two titles becomes `*`; what stays is kept.
    #[test]
    fn what_changes_becomes_a_wildcard() {
        assert_eq!(
            learn("Inbox (3) — Mail", "Inbox (7) — Mail"),
            "Inbox (*) — Mail"
        );
        assert_eq!(
            learn("Inbox (*) — Mail", "Inbox (12) — Mail"),
            "Inbox (*) — Mail",
            "already stood for it"
        );
        assert_eq!(
            learn("Inbox (*) — Mail", "Drafts — Mail"),
            "* — Mail",
            "learned further"
        );
        assert_eq!(learn("Doc 1", "Doc 2"), "Doc *");
        assert_eq!(learn("1 Doc", "2 Doc"), "* Doc");
        assert_eq!(learn("abc", "xyz"), "*");
        assert_eq!(learn("", "a title"), "*");
        assert_eq!(learn("a title", ""), "*");
    }

    /// R2.3: a title seen once teaches nothing: the pattern stays the title.
    #[test]
    fn a_title_seen_again_teaches_nothing() {
        assert_eq!(
            learn("note.txt — KWrite", "note.txt — KWrite"),
            "note.txt — KWrite"
        );
        assert_eq!(
            learn("note.txt — KWrite", "NOTE.TXT — KWrite"),
            "note.txt — KWrite"
        );
    }

    /// R2.3: a short stretch two titles share by chance, between changes, isn't kept.
    #[test]
    fn a_chance_letter_in_common_isnt_kept() {
        assert_eq!(
            learn("Untitled — KWrite", "notes.txt — KWrite"),
            "* — KWrite"
        );
        assert_eq!(learn("ab", "xb"), "*b", "at the end it is kept");
    }

    /// R2.3: a pattern of wildcards alone stands for any title, so it tells none apart.
    #[test]
    fn wildcards_alone_tell_nothing() {
        for p in ["", "*", "*?*", "???"] {
            assert!(!tells(p), "{p:?}");
        }
        assert!(tells("*a*") && tells("Inbox (*) — Mail"));
    }

    /// R2.3: titles too long to compare whole keep what their first stretch shares, the rest `*`.
    #[test]
    fn a_long_title_keeps_what_its_start_shares() {
        let long = "x".repeat(2000);
        assert_eq!(learn(&long, &"y".repeat(2000)), "*");
        assert_eq!(learn(&long, &long), long);
        let (a, b) = (
            format!("{}1", "x".repeat(1500)),
            format!("{}2", "x".repeat(1500)),
        );
        let p = learn(&a, &b);
        assert_eq!(p, format!("{}*", "x".repeat(LONGEST)));
        assert!(matches(&p, &a) && matches(&p, &b));
        let short = "a".repeat(400);
        let p = learn(&"a".repeat(3000), &format!("{short}b"));
        assert_eq!(p, format!("{short}*"), "the pattern alone too long");
        assert!(matches(&p, &"a".repeat(3000)));
    }

    mod props {
        use super::*;
        use crate::props;
        use proptest::prelude::*;

        proptest! {
            #![proptest_config(props::config())]

            /// R2.3: a pattern learned stands for both titles it was taught.
            #[test]
            fn a_learned_pattern_stands_for_both_titles(a in "[a-c *?()]{0,12}", b in "[a-c *?()]{0,12}") {
                let p = learn(&a, &b);
                prop_assert!(matches(&p, &a), "{p:?} for {a:?}");
                prop_assert!(matches(&p, &b), "{p:?} for {b:?}");
            }

            /// R2.3: learning only widens: every title the pattern stood for, it still does.
            #[test]
            fn learning_only_widens(a in "[a-c ]{0,10}", b in "[a-c ]{0,10}", c in "[a-c ]{0,10}") {
                let p = learn(&a, &b);
                let q = learn(&p, &c);
                prop_assert!(matches(&q, &a) && matches(&q, &b) && matches(&q, &c), "{q:?}");
            }
        }
    }
}
