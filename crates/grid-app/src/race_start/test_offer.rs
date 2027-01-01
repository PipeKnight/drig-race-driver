//! A driver offer that is a test, not a race: the target its intro shows and speaks
//! (`race_intro_driver_offer`, docs/FRONT_END_FLOW.md) [D].
use crate::pause_menu::Labels;
use grid_tools::career::data::{DriverOffer, OfferObjective};
use std::fmt;

/// What the player has to beat, alone on the track.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum TestTarget {
    /// `test_offer_speed_test`, in mph.
    Speed(f32),
    /// `test_offer_time_trial`, in seconds.
    Lap(f32),
}

impl TestTarget {
    /// The target at `star_level`; `None` for an offer that is a race.
    pub(crate) fn of(offer: &DriverOffer, star_level: usize) -> Option<Self> {
        let at = |targets: &[f32]| targets.get(star_level.min(5)).copied();
        match offer.objective {
            OfferObjective::SpeedTest => at(&offer.target_speeds_mph).map(Self::Speed),
            OfferObjective::TimeTrial => at(&offer.target_times).map(Self::Lap),
            _ => None,
        }
    }

    /// The profile's `career_test_offer`, as [`fmt::Display`] writes it.
    pub(crate) fn parse(text: &str) -> Option<Self> {
        let (kind, value) = text.trim().split_once(' ')?;
        let value = value.trim().parse().ok().filter(|v: &f32| v.is_finite() && *v > 0.)?;
        match kind {
            "speed" => Some(Self::Speed(value)),
            "lap" => Some(Self::Lap(value)),
            _ => None,
        }
    }

    /// The line over the intro of an offer without one of its own (0x5A2364).
    pub(super) fn cue(self) -> &'static str {
        match self {
            Self::Speed(_) => "DriverOfferTopSpeed",
            Self::Lap(_) => "DriverOfferFastLap",
        }
    }

    /// The panel's texts (0x58D440): the task, and the target in the
    /// player's units (0x4C8360) or as a lap time (0x4C8200).
    pub(super) fn texts(self, labels: &Labels, mph: bool) -> [String; 2] {
        match self {
            Self::Speed(speed) => {
                let (speed, unit) = if mph { (speed, "mph") } else { (speed * 1.609_34, "kph") };
                [labels.get("race_intro_top_speed_title").to_owned(), format!("{} {}", (speed + 0.5) as i32, labels.get(unit))]
            }
            Self::Lap(seconds) => [
                labels.get("race_intro_time_trial_title").to_owned(),
                grid_tools::race::format_lemans_time(seconds.into()),
            ],
        }
    }
}

impl fmt::Display for TestTarget {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Speed(speed) => write!(f, "speed {speed}"),
            Self::Lap(seconds) => write!(f, "lap {seconds}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_target_survives_the_race_profile() {
        for target in [TestTarget::Speed(145.), TestTarget::Lap(107.5)] {
            assert_eq!(TestTarget::parse(&target.to_string()), Some(target));
        }
        for bad in ["", "speed", "speed x", "lap -3", "lap NaN", "race 3"] {
            assert_eq!(TestTarget::parse(bad), None, "{bad}");
        }
    }
}
