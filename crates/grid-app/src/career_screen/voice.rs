//! The guide speaks as the career's pages open (docs/CAREER_GUIDE_SPEECH.md
//! section 4): one system compares the page on show with the last one and
//! names the speech states the original's flow has there.
use super::*;
use crate::guide_voice::GuideVoice;
use grid_tools::career::data::OfferObjective;
use grid_tools::career::guide::{Moment, Reward as Earned};
use grid_tools::career::{GarageScene, Payout, Prize};

/// What Help says on eBay's buying page (`speech_id` of `buy_vehicle_ebay_3`).
const EBAY_HELP: &str = "Ebay_Buy_Help";

/// The event behind the Rewards pages, for the guide's comment.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Rewarded {
    pub payout: Payout,
    pub event: Option<i32>,
    pub offer: Option<(OfferObjective, bool)>,
    pub first: bool,
    pub licence: bool,
}

/// Where the player is, as far as the guide cares.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Place {
    MainMenu,
    /// A scene of the garage.
    Scene(GarageScene),
    Page(Page),
}

/// What the system saw last.
#[derive(Default)]
pub(super) struct Seen {
    place: Option<Place>,
    /// The hired team mate's driver.
    mate: Option<Option<i32>>,
    listings: Option<usize>,
}

/// The states of a page opened from `from`, in the flow's order. A state
/// belongs to the page's way in: coming back to it from a page below stays
/// silent, as the original's `back=true` links pass the parent by.
pub(super) fn states(from: Option<&Place>, to: &Place, s: &Screen) -> Vec<&'static str> {
    let page = match to {
        Place::MainMenu => return vec!["trigger_speech_enter_main_menu"],
        Place::Scene(scene) => {
            return match scene {
                GarageScene::FirstGarage => vec!["trigger_after_first_race_speech"],
                GarageScene::NewCar => vec!["trigger_entered_team_name", "trigger_describe_livery"],
                GarageScene::SecondGarage => vec!["speech_garage_two_unlock"],
                GarageScene::ThirdGarage => vec!["speech_garage_three_unlock"],
                // `present_f_main_vehicle_speech` [D].
                GarageScene::CarWon => vec!["speech_vehicle_unlock"],
                GarageScene::FirstSponsor => vec!["first_sponsor_speech"],
                // The licences' lines are spoken over the reputation.
                _ => Vec::new(),
            };
        }
        Place::Page(page) => page,
    };
    let from = match from {
        Some(Place::Page(page)) => Some(page),
        _ => None,
    };
    let c = &s.career;
    match page {
        // The garage's scenes speak for themselves ([`Place::Scene`]); the
        // pages without the 3D garage have only their voice [I: one a
        // visit]. Then GRID World's own remark.
        Page::Home if from.is_none_or(|p| matches!(p, Page::Rewards(..) | Page::SeasonStart | Page::Livery(_) | Page::TeamMate)) => {
            let mut all = Vec::new();
            match c.garages(&s.cat) {
                _ if s.scenes => {}
                3 => all.push("speech_garage_three_unlock"),
                2 => all.push("speech_garage_two_unlock"),
                _ => {}
            }
            // `present_f_main_vehicle_speech`: the car a won head-to-head brings.
            // The race leads here at once, or over the team's news. The scene
            // of a car won has the line to itself.
            let shown = |p: &Payout| s.scenes && matches!(p.rival_prize, Some(Prize::Car(_)));
            if from.is_none_or(|p| matches!(p, Page::Rewards(..)))
                && s.rewarded.as_ref().is_some_and(|r| r.payout.head_to_head && r.first && !shown(&r.payout))
            {
                all.push("speech_vehicle_unlock");
            }
            if !s.scenes && !c.sponsor_offers.is_empty() {
                all.push("first_sponsor_speech");
            }
            all.push("speech_career_menu");
            all
        }
        Page::TeamName(_) if c.team_name.is_empty() => vec!["trigger_describe_team_name"],
        Page::Livery(_) if c.team_livery.is_none() && !s.scenes => vec!["trigger_entered_team_name", "trigger_describe_livery"],
        // Until the team exists the career opens here.
        Page::DriverOffers if !s.scenes && !c.team_founded && from.is_none_or(|p| matches!(p, Page::Rewards(..))) => {
            vec!["trigger_after_first_race_speech", "speech_intro_driver_offers"]
        }
        Page::DriverOffers if !matches!(from, Some(Page::OfferDetails(_))) => vec!["speech_intro_driver_offers"],
        // The second garage: its line, then the offer of a team mate.
        Page::TeamMate if s.on_way_in && !s.scenes => vec!["speech_garage_two_unlock"],
        Page::Team if matches!(from, Some(Page::Home)) => vec!["speech_intro_team_management"],
        Page::Regions if matches!(from, Some(Page::Home)) => vec!["trigger_describe_podium"],
        Page::Events(_) if !matches!(from, Some(Page::Details(_))) => vec!["speech_suggest_head_2_head"],
        Page::Details(i) if !matches!(from, Some(Page::Cars(_))) && s.head_to_head(*i) => vec!["speech_accepted_head_2_head"],
        Page::Cars(_) if matches!(from, Some(Page::Details(_))) => vec!["speech_no_owned_vehicles"],
        Page::Options(_) if !matches!(from, Some(Page::Aids(_))) => {
            vec!["speech_intro_event_options", "speech_event_options_guidance"]
        }
        Page::Ebay(_) => vec!["speech_intro_ebay_buy"],
        Page::SellEbay(..) => vec!["speech_intro_ebay_sell"],
        // Turning the board's pages is no new visit.
        Page::Rankings { board, .. } if !matches!(from, Some(Page::Rankings { board: b, .. }) if b == board)
            && !matches!(from, Some(Page::RankHire(_))) =>
        {
            match board {
                Board::Drivers => vec!["speech_intro_driver_leaders", "speech_driver_leaderboard"],
                Board::Teams => vec!["speech_intro_team_leaders", "speech_team_leaderboard"],
            }
        }
        Page::SeasonStart => vec!["speech_new_season"],
        Page::Rewards(pages, at) => {
            // The loading screen has no voice: what the guide says of the
            // reputation there comes with the first page after it.
            let late = s.reputation_shown && !matches!(from, Some(Page::Rewards(..)));
            let own = pages.get(*at).map(|p| &p.reward);
            let mut all = Vec::new();
            if late || matches!(own, Some(Reward::Reputation(_))) {
                all.extend(["speech_little_rep_remains", "speech_license_unlocks"]);
            }
            if matches!(own, Some(Reward::Bank(_))) {
                all.push("speech_bank_account_reward");
            }
            all
        }
        _ => Vec::new(),
    }
}

impl Screen {
    fn head_to_head(&self, offer: usize) -> bool {
        self.offers.get(offer).and_then(|o| self.cat.event(o.event_id)).is_some_and(|e| e.head_to_head)
    }

    /// The tier of a region's page: the highest one open [I: the original
    /// asks for each tier's own page].
    fn shown_tier(&self) -> Option<i32> {
        let Page::Events(region) = self.page else { return None };
        self.cat
            .tiers
            .iter()
            .filter(|t| t.region == region && self.career.tier_open(&self.cat, t.id))
            .max_by_key(|t| t.rank_id)
            .map(|t| t.id)
    }
}

/// Runs after the pages' input.
pub(super) fn speak(
    mut screen: ResMut<Screen>,
    voice: Option<ResMut<GuideVoice>>,
    camera: Option<Res<crate::garage_world::GarageCamera>>,
    fade: Res<crate::transition::Fade>,
    mut seen: Local<Seen>,
) {
    let Some(mut voice) = voice else { return };
    if fade.leaving() {
        return;
    }
    // While the garage camera travels the place is where it goes.
    if screen.scene.is_none() && screen.behind_scene(camera.as_deref()) {
        return;
    }
    let place = match camera {
        _ if screen.scene.is_some() => Place::Scene(screen.scene.expect("checked")),
        Some(camera) if matches!(camera.zone(), 1 | crate::garage_menu::OPTIONS_ZONE) => Place::MainMenu,
        _ => Place::Page(screen.page.clone()),
    };
    // Questions over a page do not leave it.
    if matches!(&place, Place::Page(Page::ExitAsk | Page::UpdateAsk | Page::ResumeEvent | Page::DiscardEvent | Page::OffRoadAsk)) {
        return;
    }
    if screen.help {
        screen.help = false;
        voice.help(EBAY_HELP);
    }
    let mate = screen.career.team_mate.as_ref().map(|m| m.driver_id);
    let listings = screen.career.ebay.listings.len();
    let (mate_before, listed_before) = (seen.mate.replace(mate), seen.listings.replace(listings));
    let moved = seen.place.as_ref() != Some(&place);
    // A line that began since: its count belongs in the save.
    if voice.began() {
        let heard = screen.career.off_road.line().filter(|(file, _)| *file == voice.message());
        if let Some((_, next)) = heard {
            screen.career.off_road = next;
        }
        if (voice.store(&mut screen.career) || heard.is_some()) && let Err(error) = screen.save() {
            warn!("career: {error}");
        }
    }
    if !moved && mate_before == Some(mate) && listed_before == Some(listings) {
        return;
    }
    let mut ids = Vec::new();
    // The race leads to GRID World at once, or over the team's news.
    let back = matches!(place, Place::Page(Page::Home))
        && matches!(seen.place, None | Some(Place::Page(Page::Rewards(..))));
    if moved {
        voice.leave();
        ids = states(seen.place.as_ref(), &place, &screen);
        seen.place = Some(place);
    }
    if mate.is_some() && mate_before.is_some_and(|before| before != mate) {
        ids.push("speech_new_driver_hired");
    }
    if listed_before.is_some_and(|before| before < listings) {
        ids.push("speech_first_ebay_sell");
    }
    let s = &mut *screen;
    let rank = |driver: i32| s.cat.hireable.iter().find(|h| h.driver_id == driver).map_or(0, |h| h.rank_id);
    let event = match s.page {
        Page::Cars(i) => s.offers.get(i).map(|o| o.event_id),
        _ => None,
    };
    let rewarded = s.rewarded.clone();
    let moment = Moment {
        currency: Some((s.cat.currency.name.as_str(), s.cat.currency.rate)),
        tier: s.shown_tier(),
        event,
        mates: mate.map(|new| (mate_before.flatten().map(rank), rank(new))),
        reward: rewarded.as_ref().map(|r| Earned {
            payout: &r.payout,
            event: r.event,
            offer: r.offer,
            first: r.first,
            sponsors_met: u32::from(r.payout.sponsor_money > 0),
            licence: r.licence,
        }),
        bracket: None,
    };
    let mut changed = false;
    for id in ids {
        changed |= voice.open(id, &s.cat, &mut s.career, &moment);
    }
    if moved && back {
        voice.extra_after_event(&s.career, &moment);
    }
    // The off-road past (row 832), after what the page says itself.
    if moved
        && s.cat.extras
        && matches!(seen.place, Some(Place::Page(Page::Home | Page::DriverOffers)))
        && let Some((file, _)) = s.career.off_road.line()
    {
        voice.afterwards(file);
    }
    if changed && let Err(error) = s.save() {
        warn!("career: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The pages of a visit, as the player opens them, against the states
    /// they name; every name exists in the shipped data.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn pages_name_their_speech_states_on_the_way_in_only() {
        let root = PathBuf::from(std::env::var_os("GRID_GAME_ROOT").expect("GRID_GAME_ROOT"));
        let guide = grid_tools::career::guide::Guide::load(&root).unwrap();
        let mut s = Screen::new(
            Catalogue::load(&root).unwrap(),
            Career::new(),
            std::env::temp_dir(),
            Labels::default(),
            root.clone(),
        );
        s.career.first_race_done = true;
        let walk = |s: &Screen, from: Option<Page>, to: Page| {
            let ids = states(from.map(Place::Page).as_ref(), &Place::Page(to), s);
            ids.iter().for_each(|id| assert!(guide.state(id).is_some(), "{id}"));
            ids
        };
        assert_eq!(states(None, &Place::MainMenu, &s), ["trigger_speech_enter_main_menu"]);
        assert_eq!(walk(&s, None, Page::DriverOffers), ["trigger_after_first_race_speech", "speech_intro_driver_offers"]);
        assert_eq!(walk(&s, None, Page::TeamName(String::new())), ["trigger_describe_team_name"]);
        s.career.team_founded = true;
        s.career.team_name = "Team".into();
        s.career.sponsor_offers = vec![1];
        assert_eq!(walk(&s, None, Page::Home), ["first_sponsor_speech", "speech_career_menu"]);
        // Back from a page of the menu: silent.
        assert!(walk(&s, Some(Page::Team), Page::Home).is_empty());
        assert_eq!(walk(&s, Some(Page::Home), Page::Team), ["speech_intro_team_management"]);
        assert_eq!(walk(&s, Some(Page::Home), Page::DriverOffers), ["speech_intro_driver_offers"]);
        assert!(walk(&s, Some(Page::OfferDetails(0)), Page::DriverOffers).is_empty());
        let options = Page::Options(Entry::Offer(0));
        assert_eq!(walk(&s, Some(Page::OfferDetails(0)), options.clone()), ["speech_intro_event_options", "speech_event_options_guidance"]);
        assert!(walk(&s, Some(Page::Aids(Entry::Offer(0))), options).is_empty());
        let board = |top| Page::Rankings { board: Board::Drivers, top, at: top, season_end: false };
        assert_eq!(walk(&s, Some(Page::Team), board(0)), ["speech_intro_driver_leaders", "speech_driver_leaderboard"]);
        assert!(walk(&s, Some(board(0)), board(10)).is_empty());
        let page = |reward| RewardPage { title: String::new(), lines: Vec::new(), reward, on_loading: false };
        let pages = vec![page(Reward::Quiet), page(Reward::Reputation(1)), page(Reward::Bank(vec![1]))];
        let at = |i| Page::Rewards(pages.clone(), i);
        assert!(walk(&s, None, at(0)).is_empty());
        assert_eq!(walk(&s, Some(at(0)), at(1)), ["speech_little_rep_remains", "speech_license_unlocks"]);
        assert_eq!(walk(&s, Some(at(1)), at(2)), ["speech_bank_account_reward"]);
        // A won head-to-head is remarked on the way back to GRID World.
        let payout = Payout { head_to_head: true, position: Some(0), ..Default::default() };
        s.rewarded = Some(Rewarded { payout, event: None, offer: None, first: true, licence: false });
        for from in [Some(at(2)), None] {
            assert_eq!(walk(&s, from, Page::Home), ["speech_vehicle_unlock", "first_sponsor_speech", "speech_career_menu"]);
        }
        // A car won has its scene and its line there, once.
        s.scenes = true;
        s.rewarded.as_mut().unwrap().payout.rival_prize = Some(Prize::Car(43));
        assert_eq!(states(None, &Place::Scene(GarageScene::CarWon), &s), ["speech_vehicle_unlock"]);
        assert!(!walk(&s, None, Page::Home).contains(&"speech_vehicle_unlock"));
        s.scenes = false;
        assert!(walk(&s, None, Page::Home).contains(&"speech_vehicle_unlock"), "no garage to show it");
        assert!(walk(&s, Some(Page::Team), Page::Home).is_empty());
    }
}
