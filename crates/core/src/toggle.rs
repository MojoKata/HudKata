//! A HUD's states and what each impulse does in each (R3.2, R4.6, R4.7, R4.10): the table the
//! manager follows, apart from it so every state and impulse can be checked.

/// Where a HUD is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// Out of sight (R5.2).
    Hidden,
    /// Its picture on its way in.
    AnimatingIn,
    /// Shown, docked to its edge (R4.4).
    Shown,
    /// Its picture on its way out, its window out of sight already.
    AnimatingOut,
}

impl State {
    /// Every state.
    pub const ALL: [State; 4] = [
        State::Hidden,
        State::AnimatingIn,
        State::Shown,
        State::AnimatingOut,
    ];
}

/// What is asked of a HUD.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Impulse {
    /// In view, with the focus: a window found again (R2.4).
    Show,
    /// Out of sight: Esc (R10.4).
    Hide,
    /// Whichever of the two applies: its id, its sector, its card, its line in the menu (R3.2).
    Toggle,
    /// A suggestion to go, as the focus left it (R4.7) or another HUD was shown (R4.10): taken as
    /// [`Impulse::Hide`] unless the HUD stays, pinned or set to stay when the focus leaves.
    AutoHide,
}

impl Impulse {
    /// Every impulse.
    pub const ALL: [Impulse; 4] = [
        Impulse::Show,
        Impulse::Hide,
        Impulse::Toggle,
        Impulse::AutoHide,
    ];
}

/// What a HUD does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    /// Its picture starts in from out of sight.
    SlideIn,
    /// Its picture starts out, its window out of sight under it.
    SlideOut,
    /// Its picture, on its way out, turns back in from where it is (R4.6).
    FlipIn,
    /// Its picture, on its way in, turns back out from where it is (R4.6).
    FlipOut,
    /// Shown, its window raised and given the focus.
    Focus,
    /// Nothing: it is where it was asked to go, or on its way there.
    Nothing,
}

/// Which way `impulse` sends a HUD in `state`: in ([`Impulse::Show`]), out ([`Impulse::Hide`]), or
/// nowhere. `focused`, its window has the focus; `stays`, it is pinned or set to stay when the focus
/// leaves (R4.7), so an [`Impulse::AutoHide`] leaves it.
pub fn way(impulse: Impulse, state: State, focused: bool, stays: bool) -> Option<Impulse> {
    match impulse {
        Impulse::Show | Impulse::Hide => Some(impulse),
        Impulse::AutoHide if stays => None,
        Impulse::AutoHide => Some(Impulse::Hide),
        Impulse::Toggle => Some(match state {
            State::Hidden | State::AnimatingOut => Impulse::Show,
            State::AnimatingIn => Impulse::Hide,
            State::Shown if focused => Impulse::Hide,
            State::Shown => Impulse::Show,
        }),
    }
}

/// What a HUD in `state` does, sent `way` (in or out, [`way`]'s answer).
pub fn act(state: State, way: Impulse) -> Act {
    match (way, state) {
        (Impulse::Show, State::Hidden) => Act::SlideIn,
        (Impulse::Show, State::AnimatingOut) => Act::FlipIn,
        (Impulse::Show, State::Shown) => Act::Focus,
        (Impulse::Hide, State::Shown) => Act::SlideOut,
        (Impulse::Hide, State::AnimatingIn) => Act::FlipOut,
        _ => Act::Nothing,
    }
}

/// What `impulse` makes a HUD in `state` do (R3.2's table, R4.6, R4.7).
pub fn respond(impulse: Impulse, state: State, focused: bool, stays: bool) -> Act {
    way(impulse, state, focused, stays).map_or(Act::Nothing, |w| act(state, w))
}

/// The state a HUD is in once `act` has started, before it arrives.
pub fn after(state: State, act: Act) -> State {
    match act {
        Act::SlideIn | Act::FlipIn => State::AnimatingIn,
        Act::SlideOut | Act::FlipOut => State::AnimatingOut,
        Act::Focus | Act::Nothing => state,
    }
}

/// The state a moving HUD comes to rest in as it arrives; one at rest stays as it is.
pub fn arrived(state: State) -> State {
    match state {
        State::AnimatingIn => State::Shown,
        State::AnimatingOut => State::Hidden,
        rest => rest,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// R3.2: a HUD's id slides it in, slides it out, focuses it or flips it, by its state.
    #[test]
    fn each_state_does_what_r3_2s_table_says() {
        for focused in [false, true] {
            for stays in [false, true] {
                let t = |s| respond(Impulse::Toggle, s, focused, stays);
                assert_eq!(t(State::Hidden), Act::SlideIn);
                assert_eq!(t(State::AnimatingIn), Act::FlipOut);
                assert_eq!(t(State::AnimatingOut), Act::FlipIn);
            }
        }
        assert_eq!(
            respond(Impulse::Toggle, State::Shown, true, false),
            Act::SlideOut
        );
        assert_eq!(
            respond(Impulse::Toggle, State::Shown, false, false),
            Act::Focus
        );
    }

    /// R4.10, R4.6, R4.7: every state and every impulse, as the table has it: show comes in (or
    /// gives the focus where it is shown), hide goes out, a moving HUD flips from where it is, a HUD
    /// at rest where it was sent does nothing, and a suggestion to go leaves a HUD that stays.
    #[test]
    fn every_state_and_impulse_does_what_the_table_says() {
        use Act::*;
        use State::*;
        let table = [
            // (impulse, state, focused, stays) -> act
            (Impulse::Show, Hidden, SlideIn),
            (Impulse::Show, AnimatingIn, Nothing),
            (Impulse::Show, Shown, Focus),
            (Impulse::Show, AnimatingOut, FlipIn),
            (Impulse::Hide, Hidden, Nothing),
            (Impulse::Hide, AnimatingIn, FlipOut),
            (Impulse::Hide, Shown, SlideOut),
            (Impulse::Hide, AnimatingOut, Nothing),
            (Impulse::AutoHide, Hidden, Nothing),
            (Impulse::AutoHide, AnimatingIn, FlipOut),
            (Impulse::AutoHide, Shown, SlideOut),
            (Impulse::AutoHide, AnimatingOut, Nothing),
        ];
        for (impulse, state, want) in table {
            for focused in [false, true] {
                assert_eq!(
                    respond(impulse, state, focused, false),
                    want,
                    "{impulse:?} on {state:?}"
                );
            }
        }
        for state in State::ALL {
            for focused in [false, true] {
                assert_eq!(
                    respond(Impulse::AutoHide, state, focused, true),
                    Nothing,
                    "a HUD that stays ignores the suggestion, {state:?}"
                );
            }
        }
    }

    /// R4.10: whatever is asked, a HUD ends in one of its states: a move under way, or at rest; a
    /// move arrives where it was going, and toggling twice from rest comes back to where it began.
    #[test]
    fn every_impulse_leaves_a_hud_in_a_state_and_moves_arrive() {
        use Act::*;
        for state in State::ALL {
            for impulse in Impulse::ALL {
                for focused in [false, true] {
                    for stays in [false, true] {
                        let a = respond(impulse, state, focused, stays);
                        let next = after(state, a);
                        assert!(State::ALL.contains(&next));
                        match a {
                            SlideIn | FlipIn => assert_eq!(arrived(next), State::Shown),
                            SlideOut | FlipOut => assert_eq!(arrived(next), State::Hidden),
                            Focus => assert_eq!(next, State::Shown),
                            Nothing => assert_eq!(next, state),
                        }
                    }
                }
            }
        }
        // In, then flipped out, arrives hidden; out, flipped in, arrives shown.
        let flipped = after(after(State::Hidden, Act::SlideIn), Act::FlipOut);
        assert_eq!(arrived(flipped), State::Hidden);
        let flipped = after(after(State::Shown, Act::SlideOut), Act::FlipIn);
        assert_eq!(arrived(flipped), State::Shown);
        assert_eq!(arrived(State::Shown), State::Shown);
        assert_eq!(arrived(State::Hidden), State::Hidden);
    }
}
