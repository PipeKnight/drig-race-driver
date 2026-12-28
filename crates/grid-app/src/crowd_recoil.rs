//! Shared visual and audio crowd impacts. Recording must also run without an
//! audio device. Rendering a second view must never advance the contact clock.
use bevy::prelude::*;
use grid_tools::{
    crowd_audio::{Recoil, Recoils},
    source_vehicle::{DELTA, multi::Contacted},
};

#[derive(Resource, Default)]
pub(crate) struct Feed {
    last: Option<(u64, u64)>,
    pending: Recoils,
    current: Vec<Recoil>,
    /// Every broadcast of this race, tick and place, for a saved replay.
    log: Vec<(u64, [f32; 3])>,
    /// Those of the saved race on show, until the stands have them.
    saved: Vec<(u64, [f32; 3])>,
}

impl Feed {
    pub(crate) fn broadcasts(&self) -> &[Recoil] {
        &self.current
    }

    pub(crate) fn log(&self) -> &[(u64, [f32; 3])] {
        &self.log
    }

    pub(crate) fn play(&mut self, saved: Vec<(u64, [f32; 3])>) {
        self.saved = saved;
    }

    pub(crate) fn take_saved(&mut self) -> Vec<(u64, [f32; 3])> {
        std::mem::take(&mut self.saved)
    }

    fn advance(&mut self, segment: u64, tick: u64, suspended: bool) -> bool {
        self.current.clear();
        let now = (segment, tick);
        if self.last == Some(now) {
            return false;
        }
        if self.last.is_some_and(|(s, t)| s != segment || tick < t) {
            self.pending = Recoils::default();
            let same = self.last.is_some_and(|(s, _)| s == segment);
            self.log.truncate(if same { self.log.partition_point(|(t, _)| *t <= tick) } else { 0 });
        }
        self.last = Some(now);
        if suspended || tick == 0 {
            return false;
        }
        self.pending.frame(DELTA, &mut self.current);
        self.log.extend(self.current.iter().map(|r| (tick, r.position)));
        true
    }

    #[cfg(test)]
    pub(crate) fn wall_hit(&mut self, centre: [f32; 3]) {
        self.pending
            .add(usize::MAX, centre, [1., 0., 0.], 20_000., true);
    }
}

pub(crate) fn install(app: &mut App) {
    if !app.world().contains_resource::<Feed>() {
        app.init_resource::<Feed>().add_systems(
            FixedUpdate,
            record
                .after(crate::drive_tick)
                .run_if(bevy::ecs::schedule::common_conditions::resource_exists::<crate::Driving>),
        );
    }
}

pub(crate) fn record(
    mut feed: ResMut<Feed>,
    driving: Res<crate::Driving>,
    replay: Option<Res<crate::replay::Replay>>,
) {
    let suspended =
        driving.paused || driving.failure.is_some() || replay.is_some_and(|r| r.session.is_some());
    if !feed.advance(driving.segment, driving.runtime.ticks, suspended) {
        return;
    }
    let mut add = |k: usize, hits: Vec<(grid_tools::body_impacts::Impact, Contacted)>| {
        for (i, other) in hits {
            feed.pending.add(
                k,
                i.point,
                i.normal,
                i.impact,
                !matches!(other, Contacted::Car(_)),
            );
        }
    };
    match &driving.opponents {
        Some(o) => (0..o.multi.cars.len()).for_each(|k| add(k, o.multi.contact_impacts(k))),
        None => add(0, driving.runtime.contact_impacts()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn previous_tick_broadcast_survives_pause_but_not_restart_or_rewind() {
        let mut feed = Feed::default();
        assert!(feed.advance(7, 10, false));
        feed.pending.add(1, [0.; 3], [0., 1., 0.], 2_500., false);
        assert!(!feed.advance(7, 10, true));
        assert!(feed.broadcasts().is_empty());
        assert!(feed.advance(7, 11, false));
        assert_eq!(feed.broadcasts().len(), 1);
        assert_eq!(feed.log(), [(11, [0.; 3])]);
        assert!(!feed.broadcasts()[0].flag);
        feed.wall_hit([0.; 3]);
        assert!(feed.advance(7, 9, false));
        assert!(feed.broadcasts().is_empty());
        assert!(feed.log().is_empty());
        feed.wall_hit([0.; 3]);
        assert!(feed.advance(8, 1, false));
        assert!(feed.broadcasts().is_empty());
    }
}
