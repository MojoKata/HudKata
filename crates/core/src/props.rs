//! The property tests' settings (docs/process/testing.md, "Property tests"). On every run, a fixed
//! seed and 64 cases a property, so a run is fast and never flaky. With `HUDKATA_DEEP` set (the
//! weekly `deep` workflow, and before a release), 10,000 cases from a random seed. Either way, the
//! failures kept in `proptest-regressions/` beside each module run first.

use proptest::test_runner::{Config, RngSeed};

/// The seed of every run but a deep one.
const SEED: u64 = 0x4855_444B_4154_4121;

/// The settings for every `proptest!` block: `#![proptest_config(props::config())]`.
pub fn config() -> Config {
    config_for(std::env::var_os("HUDKATA_DEEP").is_some())
}

fn config_for(deep: bool) -> Config {
    if deep {
        Config {
            cases: 10_000,
            rng_seed: RngSeed::Random,
            ..Config::default()
        }
    } else {
        Config {
            cases: 64,
            rng_seed: RngSeed::Fixed(SEED),
            ..Config::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_run_is_64_cases_from_one_seed_and_a_deep_one_10_000_from_any() {
        let every = config_for(false);
        assert_eq!((every.cases, every.rng_seed), (64, RngSeed::Fixed(SEED)));
        let deep = config_for(true);
        assert_eq!((deep.cases, deep.rng_seed), (10_000, RngSeed::Random));
    }
}
