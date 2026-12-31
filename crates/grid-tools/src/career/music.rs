//! The career's key races and their songs (0x6766B0, called by the music manager's 0x434440;
//! docs/MUSIC_RESEARCH.md §5): the race whose pay founds the own team, every race of a
//! head-to-head, and the race whose win earns the region's next licence. The database names
//! each song (`audio_index`, 1 to 8 = `music01` to `music08`).
use super::{
    data::{Catalogue, Region},
    rules::{RaceResult, RaceSettings},
    state::{Career, apply_driver_offer, apply_event, result},
};
use crate::career::rules::Entrant;
use std::collections::BTreeMap;

/// The songs the database names.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct KeySongs {
    /// `career_global_settings.start_team_audio_index_id`.
    pub founding: Option<u32>,
    /// `event.audio_index_id` of the head-to-heads.
    pub events: BTreeMap<i32, u32>,
    /// `license_audio`: the rank (0 rookie to 3 international) and region of the new licence.
    pub licences: BTreeMap<(usize, i32), u32>,
}

/// The race about to start.
#[derive(Clone, Copy, Debug)]
pub struct NextRace<'a> {
    pub event_id: i32,
    /// `driver_offer.id` of a race for another team.
    pub offer: Option<i32>,
    /// The event's races so far, and how many it has.
    pub results: &'a [RaceResult],
    pub races: usize,
    pub settings: &'a RaceSettings,
}

/// The song of the race, `None` for an ordinary one. The tests come in the original's order.
pub fn key_song(catalogue: &Catalogue, career: &Career, race: &NextRace) -> Option<u32> {
    let songs = &catalogue.key_songs;
    // Both rules look at the event's last race, won by the player; no other car's points of
    // that race are counted (0x637330, 0x675F40).
    let won = (race.results.len() + 1 == race.races)
        .then(|| {
            let mut after = career.clone();
            let mut results = race.results.to_vec();
            results.push(result(&[Entrant::Player]));
            let payout = match race.offer {
                Some(offer) => apply_driver_offer(catalogue, &mut after, offer, true, &results, race.settings),
                None => apply_event(catalogue, &mut after, race.event_id, &results, race.settings),
            };
            payout.ok().map(|payout| (after, payout.team_founded))
        })
        .flatten();
    if !career.team_founded && won.as_ref().is_some_and(|(_, founded)| *founded) {
        return songs.founding;
    }
    let event = catalogue.event(race.event_id);
    if race.offer.is_none()
        && let Some(event) = event.filter(|e| e.head_to_head)
        && let Some(song) = songs.events.get(&event.id)
    {
        return Some(*song);
    }
    let tier = match race.offer {
        Some(offer) => catalogue.driver_offers.get(&offer)?.tier_id,
        None => event?.tier_id,
    };
    let region = catalogue.tier(tier)?.region;
    let (after, _) = won?;
    let rank = career.rank(catalogue, region);
    if career.overall_rank(catalogue) >= 3 || after.rank(catalogue, region) <= rank {
        return None;
    }
    let next = rank + 1;
    let region = if next == 3 { Region::International } else { region };
    songs.licences.get(&(next, region.id())).copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn key_races_have_the_databases_songs() {
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").expect("GRID_GAME_ROOT required"));
        let cat = Catalogue::load(&root).unwrap();
        let songs = &cat.key_songs;
        assert_eq!((songs.founding, songs.licences.len(), songs.events.len()), (Some(3), 7, 10));
        let settings = RaceSettings::default();
        let next = |event_id, offer, results, races| NextRace { event_id, offer, results, races, settings: &settings };

        // The offer whose pay brings the bank to 40,000 founds the team.
        let (&offer, terms) = cat
            .driver_offers
            .iter()
            .find(|(_, o)| cat.tier(o.tier_id).is_some_and(|t| t.region == Region::Europe) && o.per_race_wage > 1)
            .unwrap();
        let pay = terms.per_race_wage + terms.objective_money_bonus;
        let mut career = Career::new();
        career.money = cat.start_money - pay;
        assert_eq!(key_song(&cat, &career, &next(0, Some(offer), &[], 1)), Some(3));
        assert_eq!(key_song(&cat, &career, &next(0, Some(offer), &[], 2)), None, "not its last race");
        career.money -= 1;
        assert_eq!(key_song(&cat, &career, &next(0, Some(offer), &[], 1)), None);

        // Every race of a head-to-head has the event's song.
        career.team_founded = true;
        assert_eq!(key_song(&cat, &career, &next(69, None, &[], 3)), Some(8));
        assert_eq!(key_song(&cat, &career, &next(78, None, &[], 3)), Some(1));

        // One point of reputation short of a licence: any won event earns it.
        for (region, rank, song) in [
            (Region::Europe, 1, 8),
            (Region::UnitedStates, 1, 2),
            (Region::Japan, 1, 7),
            (Region::Europe, 2, 4),
            (Region::UnitedStates, 2, 6),
            (Region::Japan, 2, 5),
        ] {
            let event = cat
                .events
                .values()
                .find(|e| !e.head_to_head && e.reputation_pot > 0 && cat.tier(e.tier_id).is_some_and(|t| t.region == region))
                .unwrap();
            let threshold = cat.ranks[rank].reputation_to_unlock;
            career.reputation = Default::default();
            career.reputation[region as usize] = threshold - 1;
            assert_eq!(key_song(&cat, &career, &next(event.id, None, &[], 1)), Some(song), "{region:?} {rank}");
            career.reputation[region as usize] = threshold;
            assert_eq!(key_song(&cat, &career, &next(event.id, None, &[], 1)), None, "{region:?} {rank} held");
        }
    }
}
