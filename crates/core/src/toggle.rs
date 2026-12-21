//! What a HUD's id does in HUD mode, by the HUD's state (R3.2).

/// Where a HUD is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// Out of sight (R5.2).
    OutOfSight,
    /// Sliding in.
    SlidingIn,
    /// Shown, docked to its edge (R4.4).
    Shown,
    /// Sliding out.
    SlidingOut,
}

/// What the id does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Toggle {
    /// Slide it in, and give it the keyboard focus.
    SlideIn,
    /// Slide it out, and give the focus back to the window that had it before.
    SlideOut,
    /// Give it the focus, without moving it.
    Focus,
    /// Reverse the slide from where it is (R4.6).
    Reverse,
}

/// What a HUD's id does to a HUD in `state`; `focused` says whether its window has the focus.
pub fn toggle(state: State, focused: bool) -> Toggle {
    match state {
        State::OutOfSight => Toggle::SlideIn,
        State::Shown if focused => Toggle::SlideOut,
        State::Shown => Toggle::Focus,
        State::SlidingIn | State::SlidingOut => Toggle::Reverse,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// R3.2: a HUD's id slides it in, slides it out, focuses it or reverses it, by its state.
    #[test]
    fn each_state_does_what_r3_2s_table_says() {
        for focused in [false, true] {
            assert_eq!(toggle(State::OutOfSight, focused), Toggle::SlideIn);
            assert_eq!(toggle(State::SlidingIn, focused), Toggle::Reverse);
            assert_eq!(toggle(State::SlidingOut, focused), Toggle::Reverse);
        }
        assert_eq!(toggle(State::Shown, true), Toggle::SlideOut);
        assert_eq!(toggle(State::Shown, false), Toggle::Focus);
    }
}
