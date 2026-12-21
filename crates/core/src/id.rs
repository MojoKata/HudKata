//! A HUD's id and its color (R2.2): 1 to 9, then 0, then A to Z, 36 at most. Letters are typed in
//! either case and shown in capitals. The id in place *n* of that order takes color (*n* − 1) mod 6.

use std::fmt;

/// One of the 36 ids, by its place in the order 1–9, 0, A–Z.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct HudId(u8);

/// A color, as its red, green and blue.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Color {
    /// Red, 0–255.
    pub r: u8,
    /// Green, 0–255.
    pub g: u8,
    /// Blue, 0–255.
    pub b: u8,
}

impl Color {
    const fn hex(rgb: u32) -> Self {
        Self {
            r: (rgb >> 16) as u8,
            g: (rgb >> 8) as u8,
            b: rgb as u8,
        }
    }
}

impl fmt::Display for Color {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "#{:02X}{:02X}{:02X}", self.r, self.g, self.b)
    }
}

/// The six colors from the LCARS palette, in the order the ids take them.
pub const COLORS: [Color; 6] = [
    Color::hex(0x5F94D5), // blue
    Color::hex(0xE2B149), // amber
    Color::hex(0x8EB4C8), // pale blue
    Color::hex(0x65809E), // slate
    Color::hex(0xBC6D68), // rose
    Color::hex(0x718DA8), // grey-blue
];

impl HudId {
    /// How many ids there are.
    pub const COUNT: usize = 36;

    /// The id typed as `c`, a digit or a letter in either case.
    pub fn from_char(c: char) -> Option<Self> {
        match c.to_ascii_uppercase() {
            '1'..='9' => Some(Self(c as u8 - b'1')),
            '0' => Some(Self(9)),
            u @ 'A'..='Z' => Some(Self(u as u8 - b'A' + 10)),
            _ => None,
        }
    }

    /// The id as it is shown: a digit, or a capital letter.
    pub fn to_char(self) -> char {
        match self.0 {
            0..=8 => (b'1' + self.0) as char,
            9 => '0',
            n => (b'A' + n - 10) as char,
        }
    }

    /// Its place in the order, 1 to 36.
    pub fn place(self) -> usize {
        usize::from(self.0) + 1
    }

    /// Its color.
    pub fn color(self) -> Color {
        COLORS[(self.place() - 1) % COLORS.len()]
    }

    /// Every id, in order.
    pub fn all() -> impl Iterator<Item = Self> {
        (0..Self::COUNT as u8).map(Self)
    }

    /// The first id in the order that isn't taken: the one a newly bound HUD gets.
    pub fn next_free(taken: &[Self]) -> Option<Self> {
        Self::all().find(|id| !taken.contains(id))
    }
}

impl fmt::Display for HudId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.to_char())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(c: char) -> HudId {
        HudId::from_char(c).unwrap()
    }

    /// R2.2: ids run 1 to 9, then 0, then A to Z, 36 at most.
    #[test]
    fn the_order_is_digits_then_zero_then_letters() {
        let shown: String = HudId::all().map(HudId::to_char).collect();
        assert_eq!(shown, "1234567890ABCDEFGHIJKLMNOPQRSTUVWXYZ");
        assert_eq!(HudId::all().count(), HudId::COUNT);
    }

    /// R2.2: letters are typed in either case and shown in capitals.
    #[test]
    fn letters_in_either_case_are_one_id_shown_in_capitals() {
        assert_eq!(id('q'), id('Q'));
        assert_eq!(id('q').to_string(), "Q");
    }

    #[test]
    fn other_characters_are_no_id() {
        for c in ['!', ' ', '-', 'é', '٣'] {
            assert_eq!(HudId::from_char(c), None, "{c:?}");
        }
    }

    #[test]
    fn places_run_from_one() {
        assert_eq!(id('1').place(), 1);
        assert_eq!(id('0').place(), 10);
        assert_eq!(id('A').place(), 11);
        assert_eq!(id('Z').place(), 36);
    }

    #[test]
    fn a_hex_color_splits_into_red_green_and_blue() {
        // At run time: the constants call it only as the code is compiled, which no test measures.
        let rgb = std::hint::black_box(0x12_34_56);
        assert_eq!(
            Color::hex(rgb),
            Color {
                r: 0x12,
                g: 0x34,
                b: 0x56
            }
        );
    }

    /// R2.2: the id in place n takes color (n - 1) mod 6, from the LCARS six.
    #[test]
    fn colors_cycle_every_six_places() {
        assert_eq!(id('1').color().to_string(), "#5F94D5");
        assert_eq!(id('2').color().to_string(), "#E2B149");
        assert_eq!(id('6').color().to_string(), "#718DA8");
        assert_eq!(id('7').color(), id('1').color());
        assert_eq!(id('0').color(), COLORS[3]);
        assert_eq!(id('A').color(), COLORS[4]);
    }

    /// R2.2: a HUD bound takes the next free id.
    #[test]
    fn the_next_free_id_fills_the_first_gap() {
        assert_eq!(HudId::next_free(&[]), Some(id('1')));
        assert_eq!(HudId::next_free(&[id('1'), id('3')]), Some(id('2')));
        let first_ten: Vec<_> = HudId::all().take(10).collect();
        assert_eq!(HudId::next_free(&first_ten), Some(id('A')));
    }

    /// R2.2: 36 HUDs at most.
    #[test]
    fn no_id_is_free_once_all_are_taken() {
        let all: Vec<_> = HudId::all().collect();
        assert_eq!(HudId::next_free(&all), None);
    }

    mod props {
        use super::*;
        use crate::props;
        use proptest::prelude::*;

        proptest! {
            #![proptest_config(props::config())]

            /// R2.2: an id shown reads back as itself, in either case.
            #[test]
            fn every_id_reads_back_from_how_it_is_shown(place in 0..HudId::COUNT) {
                let id = HudId::all().nth(place).unwrap();
                prop_assert_eq!(HudId::from_char(id.to_char()), Some(id));
                prop_assert_eq!(HudId::from_char(id.to_char().to_ascii_lowercase()), Some(id));
            }

            /// R2.2: the next free id is the first in the order that isn't taken.
            #[test]
            fn the_next_free_id_is_the_first_not_taken(taken in prop::collection::vec(any::<bool>(), HudId::COUNT)) {
                let taken: Vec<HudId> = HudId::all().zip(&taken).filter(|(_, t)| **t).map(|(id, _)| id).collect();
                match HudId::next_free(&taken) {
                    Some(free) => {
                        prop_assert!(!taken.contains(&free));
                        prop_assert!(HudId::all().take_while(|id| *id != free).all(|id| taken.contains(&id)));
                    }
                    None => prop_assert_eq!(taken.len(), HudId::COUNT),
                }
            }
        }
    }
}
