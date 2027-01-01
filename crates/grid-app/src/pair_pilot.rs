//! Tests: `GRID_AUTOPILOT_BESIDE=FROM,TO,ALONG,ASIDE[/...]`. For these ticks
//! the autopilot heads for the place ALONG metres in front of the other car's
//! centre (car 1) and ASIDE metres to its left, so that two games can stage a
//! touch: line up beside or behind it, then ask for a place inside it.
use grid_tools::{
    remote_car::State,
    source_vehicle::{Controls, Runtime},
};

/// First and last tick; metres ahead and to the left of the other car.
type Stage = (u64, u64, [f32; 2]);

pub(crate) fn staged(controls: Controls, own: &Runtime, other: &Runtime) -> Controls {
    static STAGES: std::sync::OnceLock<Vec<Stage>> = std::sync::OnceLock::new();
    let stages = STAGES.get_or_init(|| {
        let text = crate::dev::var("GRID_AUTOPILOT_BESIDE").unwrap_or_default();
        parse(&text).unwrap_or_else(|| {
            println!("drive_autopilot beside={text:?} error=not FROM,TO,ALONG,ASIDE");
            Vec::new()
        })
    });
    let tick = own.ticks + 1;
    match stages.iter().find(|(from, to, _)| (*from..=*to).contains(&tick)) {
        Some((_, _, place)) => towards(&State::of(own, controls), &State::of(other, controls), *place),
        None => controls,
    }
}

fn parse(text: &str) -> Option<Vec<Stage>> {
    let one = |part: &str| {
        let v: Vec<&str> = part.split(',').map(str::trim).collect();
        let [from, to, along, aside] = v[..] else {
            return None;
        };
        let metres = |v: &str| v.parse().ok().filter(|v: &f32| v.abs() <= 50.);
        Some((from.parse().ok()?, to.parse().ok()?, [metres(along)?, metres(aside)?]))
    };
    text.split('/').filter(|part| !part.trim().is_empty()).map(one).collect()
}

/// Steer and drive to that place beside `other` and stay there.
fn towards(own: &State, other: &State, [along, aside]: [f32; 2]) -> Controls {
    let dot = |a: &[f32], b: &[f32]| (0..3).map(|k| a[k] * b[k]).sum::<f32>();
    let [left, _, forward, place] = &other.pose;
    let away: [f32; 3] =
        std::array::from_fn(|k| place[k] + forward[k] * along + left[k] * aside - own.pose[3][k]);
    let speed = dot(&own.linear, &own.pose[2]);
    let wanted = dot(&other.linear, forward) + (0.8 * dot(&away, forward)).clamp(-6., 6.);
    let across = (1.2 * dot(&away, left)).clamp(-4., 4.) / wanted.max(5.);
    // The sine of the angle still to turn to the left.
    let turn: f32 = dot(&std::array::from_fn::<f32, 3, _>(|k| forward[k] + across * left[k]), &own.pose[0]);
    let slower = speed - wanted;
    Controls {
        steering: (3. * turn + 0.3 * (other.angular[1] - own.angular[1])).clamp(-0.6, 0.6),
        throttle: (0.5 - 0.5 * slower).clamp(0., 1.),
        brake: (0.2 * slower - 0.2).clamp(0., 1.),
        handbrake: false,
    }
}

#[cfg(test)]
mod hold_tests {
    use super::*;

    /// Facing along z, its left along x.
    fn at(x: f32, z: f32, speed: f32) -> State {
        let mut pose = [[0.; 4]; 4];
        (0..3).for_each(|k| pose[k][k] = 1.);
        pose[3] = [x, 0., z, 1.];
        State {
            pose,
            linear: [0., 0., speed],
            angular: [0.; 3],
            controls: Controls::default(),
            direct: false,
            reverse: false,
            gear: 3,
        }
    }

    #[test]
    fn it_steers_and_drives_towards_the_place() {
        let there = towards(&at(2., 0., 30.), &at(0., 0., 30.), [0., 2.]);
        assert_eq!((there.steering, there.throttle, there.brake), (0., 0.5, 0.));
        let left = towards(&at(-3., -5., 30.), &at(0., 0., 30.), [0., 2.]);
        assert!(left.steering > 0.1 && left.throttle > 0.9 && left.brake == 0., "{left:?}");
        let right = towards(&at(3., 9., 32.), &at(0., 0., 30.), [0., 2.]);
        assert!(right.steering < -0.05 && right.throttle == 0. && right.brake > 0.5, "{right:?}");
    }

    #[test]
    fn stages_are_read_as_written_or_not_at_all() {
        assert_eq!(parse(""), Some(vec![]));
        assert_eq!(parse("600,660,-6,0.5/661,700,-3,0"), Some(vec![(600, 660, [-6., 0.5]), (661, 700, [-3., 0.])]));
        for wrong in ["600,660,1", "600,660,1,2,3", "600,660,nan,0", "600,660,99,0"] {
            assert_eq!(parse(wrong), None, "{wrong}");
        }
    }
}
