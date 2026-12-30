//! Developer switch `GRID_SLOW_TICKS=FROM:TO:FRAMES;...`: between two simulation ticks each tick lasts that
//! many frames, however long they take. For a fault that some pictures cause and that comes at a certain
//! place of a race with the same inputs (row 903): the renderer sees that place in small steps, hundreds of
//! pictures instead of a few. A build without the developer switches installs nothing.
use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Stretch {
    from: u64,
    to: u64,
    frames: u32,
}

#[derive(Resource)]
struct Stretches(Vec<Stretch>);

fn parse(text: &str) -> Option<Vec<Stretch>> {
    let one = |part: &str| {
        let mut n = part.split(':');
        let (from, to, frames) = (n.next()?.parse().ok()?, n.next()?.parse().ok()?, n.next()?.parse().ok()?);
        (n.next().is_none() && from < to && frames > 0).then_some(Stretch { from, to, frames })
    };
    text.split(';').map(one).collect()
}

fn slow(
    stretches: Res<Stretches>,
    driving: Option<Res<crate::driving_state::Driving>>,
    mut clock: ResMut<TimeUpdateStrategy>,
    mut now: Local<Option<usize>>,
) {
    let Some(driving) = driving else { return };
    let tick = driving.runtime.ticks;
    let new = stretches.0.iter().position(|s| (s.from..s.to).contains(&tick));
    if new != *now {
        *now = new;
        println!("slow_stretch tick={tick} on={:?}", new.map(|n| stretches.0[n]));
        *clock = new.map_or(TimeUpdateStrategy::Automatic, |n| {
            let tick = Duration::from_secs_f64(f64::from(grid_tools::source_vehicle::DELTA));
            TimeUpdateStrategy::ManualDuration(tick / stretches.0[n].frames)
        });
    }
}

pub(crate) fn install(app: &mut App) {
    let Ok(text) = crate::dev::var("GRID_SLOW_TICKS") else { return };
    match parse(&text) {
        Some(stretches) => {
            app.insert_resource(Stretches(stretches)).add_systems(Update, slow);
        }
        None => println!("slow_stretch ignored: {text} is not FROM:TO:FRAMES;..."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stretches_are_read_and_wrong_ones_refused() {
        let first = Stretch { from: 1600, to: 1660, frames: 15 };
        assert_eq!(parse("1600:1660:15"), Some(vec![first]));
        assert_eq!(parse("1600:1660:15;3000:3100:8").unwrap().len(), 2);
        for wrong in ["", "1600:1660", "1660:1600:15", "1600:1660:0", "1600:1660:15:2", "a:b:c"] {
            assert_eq!(parse(wrong), None, "{wrong}");
        }
    }
}
