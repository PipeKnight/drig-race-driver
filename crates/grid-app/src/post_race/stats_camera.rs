//! The player car's cameras behind the stats screen (docs/RACE_HUD.md,
//! "Stats screen", row 162).
//!
//! - Flow `*_post_stats_funky_camera` holds the state `stats_funky_camera`
//!   (`StatePostRaceSetReplayCamera`, `camera_name="replay_roof2"`) around the
//!   stats decision makers and every stats screen [D flow.bin, states.bin].
//!   Its enter 0x584810 saves the current view (+0x50, 0x823360 of the
//!   current camera's name), turns Look and Change View off (0x7EE8F0(0, -1))
//!   and the view blend off (0x7F6E20(0)), and cuts the local human car
//!   (0x9EE380(0)) to the named view of its own `cameras.xml` (0x823360 →
//!   0x823570 → 0x82CFB0). Its exit 0x5849F0 cuts back to the saved view
//!   and turns Look, Change View and the blend on again [D].
//! - The stats screen (0x5426F0, LAB_00542836) cuts to its
//!   `second_replay_cam` (`replay_roof1` on every ScreenPostRaceStats) on the
//!   cue after the big first page (+0x1CA, set only when the screen has more
//!   than one stat) [D].
//!
//! - `stats_funky_camera` also has `timeDelay="4"` and `fade_on_time`. The
//!   base loader 0x479EC0 reads `timeDelay` (+0x38) and the query 0x479FF0
//!   answers `NEXT` once the elapsed time (+0x34, added by 0x479FA0)
//!   reaches it; but the funky camera's flow nodes have no links and hold
//!   the stats screens as children, so the answer moves nothing and the view
//!   stays until the stats end [D states/flow, I flow resolution]. Its
//!   loader 0x58B990 reads only `camera_name`: `fade_on_time` is read by
//!   `StatePostRaceDetachCamera` alone (0x57D710; its update 0x57D740 asks
//!   for a fade, 0x476890, once that time passes), a state no flow node uses
//!   [D]. So neither attribute changes the port.
//!
//! The named views are hidden views of the car's camera file, framed every
//! frame like the others (0x82C550), so no replay has to play behind the
//! screen.
use crate::camera::Cameras;
use super::{PostRace, Stage};
use bevy::prelude::*;
use grid_formats::{binxml, game_fs::read};
use std::{error::Error, path::Path};

#[derive(Resource, Clone, Debug, PartialEq)]
pub(crate) struct StatsCamera {
    /// `stats_funky_camera`'s `camera_name`.
    funky: String,
    /// Each ScreenPostRaceStats id with its `second_replay_cam`.
    second: Vec<(String, String)>,
    /// The view the funky camera replaced (+0x50); Some while it runs.
    previous: Option<usize>,
    /// The second camera is on (+0x1CA was consumed).
    second_on: bool,
}

impl StatsCamera {
    pub(crate) fn load(root: &Path) -> Result<Self, Box<dyn Error>> {
        let bytes = read(root.join("system/states.bin"))?;
        Self::from_states(&binxml::read(&bytes)?)
    }

    fn from_states(doc: &binxml::Document) -> Result<Self, Box<dyn Error>> {
        let attr = |e: &binxml::Element, key: &str| {
            e.attributes.iter().find(|&&(k, _)| k == key).map(|&(_, v)| v.to_owned())
        };
        let funky = doc
            .elements
            .iter()
            .find(|e| e.name == "StatePostRaceSetReplayCamera" && attr(e, "id").as_deref() == Some("stats_funky_camera"))
            .and_then(|e| attr(e, "camera_name"))
            .ok_or("no stats_funky_camera camera_name")?;
        let second: Vec<_> = doc
            .elements
            .iter()
            .filter(|e| e.name == "ScreenPostRaceStats")
            .filter_map(|e| Some((attr(e, "id")?, attr(e, "second_replay_cam")?)))
            .collect();
        if second.is_empty() {
            return Err("no ScreenPostRaceStats second_replay_cam".into());
        }
        Ok(Self::new(funky, second))
    }

    fn new(funky: String, second: Vec<(String, String)>) -> Self {
        Self { funky, second, previous: None, second_on: false }
    }

    /// Follows the post-race stage: the funky camera while the stats screen
    /// is up, its second camera after the big page, the saved view after.
    /// True while the stats cameras hold the view (Look and Change View off).
    pub(crate) fn update(&mut self, post: Option<&PostRace>, cameras: &mut Cameras) -> bool {
        let stats = post.filter(|p| p.stage == Stage::Stats);
        let Some(post) = stats else {
            if let Some(previous) = self.previous.take() {
                cameras.cut_to_index(previous);
                log_line!("drive_camera event=stats_exit view={}", cameras.ident());
            }
            self.second_on = false;
            return false;
        };
        if self.previous.is_none() {
            // A car without the view keeps its own [I: 0x823570 then shows
            // the manager's default entry +0x140].
            let previous = cameras.cut_to(&self.funky).unwrap_or(cameras.current);
            self.previous = Some(previous);
            self.second_on = false;
            log_line!("drive_camera event=stats_funky view={}", cameras.ident());
        }
        if !self.second_on && post.stat_kinds().len() > 1 && post.stat_page >= 1 {
            self.second_on = true;
            if let Some((_, name)) = self.second.iter().find(|(id, _)| id == post.stats_screen()) {
                cameras.cut_to(name);
                log_line!("drive_camera event=stats_second view={}", cameras.ident());
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::camera::Views;
    use crate::pause_menu::Variant;

    fn cameras() -> Cameras {
        let mut views = Views::fallback();
        let template = views.0[1].clone();
        for ident in ["replay_roof1", "replay_roof2"] {
            views.0.push(crate::camera::View { ident: ident.into(), ..template.clone() });
        }
        Cameras::new(views, "", None)
    }

    fn stats_camera() -> StatsCamera {
        StatsCamera::new(
            "replay_roof2".into(),
            ["post_race_stats_free_race", "post_race_stats_drift_scores"]
                .map(|id| (id.into(), "replay_roof1".into()))
                .into(),
        )
    }

    #[test]
    fn stats_cameras_cut_to_the_roof_views_and_back() {
        let mut cameras = cameras();
        let chosen = cameras.current;
        let mut camera = stats_camera();
        let mut post = PostRace::new(Variant::FreeRace);
        assert!(!camera.update(Some(&post), &mut cameras));
        assert_eq!(cameras.current, chosen);
        post.on_finish();
        assert!(camera.update(Some(&post), &mut cameras));
        assert_eq!(cameras.ident(), "replay_roof2");
        // The big position page, then the cue: the second camera.
        post.on_stats_time(super::super::STAT_PAUSE);
        assert!(camera.update(Some(&post), &mut cameras));
        assert_eq!(cameras.ident(), "replay_roof1");
        post.on_stats_time(super::super::STAT_PAUSE);
        assert!(camera.update(Some(&post), &mut cameras));
        assert_eq!(cameras.ident(), "replay_roof1");
        // Leaving the stats subtree restores the player's view, so the
        // saved view at exit stays the player's.
        post.stage = Stage::Results;
        assert!(!camera.update(Some(&post), &mut cameras));
        assert_eq!(cameras.current, chosen);
        assert_eq!(cameras.views.saved(cameras.current), cameras.views.0[chosen].ident);
    }

    #[test]
    fn a_single_stat_screen_keeps_the_funky_camera() {
        let mut cameras = cameras();
        let mut camera = stats_camera();
        let mut post = PostRace::new(Variant::FreeRace);
        post.drift = true;
        post.on_finish();
        camera.update(Some(&post), &mut cameras);
        post.on_stats_time(super::super::STAT_PAUSE);
        camera.update(Some(&post), &mut cameras);
        assert_eq!(cameras.ident(), "replay_roof2");
    }

    /// `stats_funky_camera` has `timeDelay=4`, so its query 0x479FF0
    /// answers `NEXT` after 4 s, but its flow node has no links and the
    /// stats screens are its children: the view holds until they end [D/I].
    #[test]
    fn the_funky_camera_holds_past_its_time_delay() {
        let mut cameras = cameras();
        let mut camera = stats_camera();
        let mut post = PostRace::new(Variant::FreeRace);
        post.drift = true;
        post.on_finish();
        for _ in 0..100 {
            post.on_stats_time(0.05);
            assert!(camera.update(Some(&post), &mut cameras));
            assert_eq!(cameras.ident(), "replay_roof2");
        }
    }

    #[test]
    fn a_car_without_the_view_keeps_its_own() {
        let mut cameras = Cameras::new(Views::fallback(), "", None);
        let chosen = cameras.current;
        let mut camera = stats_camera();
        let mut post = PostRace::new(Variant::FreeRace);
        post.on_finish();
        assert!(camera.update(Some(&post), &mut cameras));
        assert_eq!(cameras.current, chosen);
        camera.update(None, &mut cameras);
        assert_eq!(cameras.current, chosen);
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT purchased source"]
    fn stats_cameras_load_from_the_states_file() {
        let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
        let camera = StatsCamera::load(Path::new(&root)).unwrap();
        assert_eq!(camera.funky, "replay_roof2");
        let post = PostRace::new(Variant::FreeRace);
        let mut drift = post.clone();
        drift.drift = true;
        for p in [post, drift] {
            let second = camera.second.iter().find(|(id, _)| id == p.stats_screen()).unwrap();
            assert_eq!(second.1, "replay_roof1");
        }
    }
}
