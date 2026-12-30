//! What the career podium shows (`screen/career_podium` of the garage,
//! docs/GARAGE_WORLD.md "The podium"): a box a licence, and in it the events
//! that licence opens. Drawn by grid-app `career_podium`.
use super::data::{Catalogue, Event, Region};
use super::state::Career;

/// A box of the podium.
#[derive(Clone, Debug, PartialEq)]
pub struct PodiumBox {
    pub region: Region,
    /// The rank it takes, 0 (rookie) to 3 (International).
    pub rank: usize,
    /// The name of its tier (`tier.name_string_id`).
    pub tier: String,
    pub open: bool,
    /// The reputation still missing for it (`required_to_unlock_text`).
    pub required: Option<i64>,
    /// Its head-to-head: whether it is open or won, and the board's texts.
    pub rival: Option<Rival>,
    pub slates: Vec<Slate>,
}

/// The head-to-head of a box.
#[derive(Clone, Debug, PartialEq)]
pub struct Rival {
    pub open: bool,
    pub won: bool,
    /// The name of its discipline.
    pub discipline: String,
    /// The team it is driven against.
    pub team: String,
    pub prize: i64,
    /// The files of its cars; the board has a picture of one.
    pub cars: Vec<String>,
}

/// One event in a box.
#[derive(Clone, Debug, PartialEq)]
pub struct Slate {
    /// Its place in the box.
    pub slot: &'static str,
    pub discipline: String,
    pub name: String,
    /// `event.podium_image_file_string`.
    pub picture: String,
    /// The file of the event's sponsor.
    pub sponsor: Option<String>,
    pub label: Label,
    /// The best result of an entered event, 0 for the win.
    pub best: Option<usize>,
}

/// The sticker on a slate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Label {
    None,
    /// Open, and never entered.
    New,
    /// Open, but the team has no car for it: the price of the cheapest.
    From(i64),
}

/// The name of a box in the podium's glyph (0x50DAC0).
pub fn box_name(region: Region, rank: usize) -> Option<String> {
    let rank = match rank {
        0 => "rookie",
        1 => "pro",
        2 => "expert",
        _ => return Some("international".into()),
    };
    let place = match region {
        Region::UnitedStates => 1,
        Region::Europe => 2,
        Region::Japan => 3,
        _ => return None,
    };
    Some(format!("{rank}_{place}"))
}

/// The places of a box's events, by `event.order_index` (0x50DB50).
fn slots(rank: usize) -> &'static [&'static str] {
    match rank {
        3 => &["top_left", "top_middle", "top_right", "bottom_left", "bottom_middle", "bottom_right"],
        2 => &["top", "middle", "bottom"],
        _ => &["top_left", "top_right", "middle_left", "middle_right", "bottom_left", "bottom_right"],
    }
}

impl PodiumBox {
    pub fn name(&self) -> String {
        box_name(self.region, self.rank).unwrap_or_default()
    }
}

impl Career {
    /// Every box of the podium, as the career stands.
    pub fn podium(&self, catalogue: &Catalogue) -> Vec<PodiumBox> {
        let home = [Region::UnitedStates, Region::Europe, Region::Japan];
        (0..3)
            .flat_map(|rank| home.map(|region| (region, rank)))
            .chain([(Region::International, 3)])
            .filter_map(|(region, rank)| self.podium_box(catalogue, region, rank))
            .collect()
    }

    fn podium_box(&self, catalogue: &Catalogue, region: Region, rank: usize) -> Option<PodiumBox> {
        // The menus' own tiers stand in the International region too, after it.
        let tier = catalogue
            .tiers
            .iter()
            .filter(|t| !t.driver_offers && t.region == region && catalogue.rank_index(t.rank_id) == Some(rank))
            .min_by_key(|t| t.id)?;
        let open = self.tier_open(catalogue, tier.id);
        let threshold = catalogue.ranks.get(rank)?.reputation_to_unlock;
        let events = catalogue.tier_events(tier.id);
        let slates = events.iter().filter(|e| !e.head_to_head).filter_map(|e| {
            Some(self.slate(catalogue, e, open, slots(rank).get(usize::try_from(e.order_index).ok()?)?))
        });
        Some(PodiumBox {
            region,
            rank,
            tier: tier.name.clone(),
            open,
            required: (!open && (1..3).contains(&rank)).then(|| threshold - self.reputation[region as usize]),
            rival: events.iter().find(|e| e.head_to_head).map(|e| Rival {
                open: self.event_open(catalogue, e.id),
                won: self.event_results.get(&e.id) == Some(&0),
                discipline: e.discipline.clone(),
                team: catalogue.teams.get(&catalogue.guest_group().0).cloned().unwrap_or_default(),
                prize: e.prize_money_for_first,
                cars: e.vehicles.iter().filter_map(|id| Some(catalogue.vehicles.get(id)?.stem.clone())).collect(),
            }),
            slates: slates.collect(),
        })
    }

    fn slate(&self, catalogue: &Catalogue, event: &Event, open: bool, slot: &'static str) -> Slate {
        let best = self.event_results.get(&event.id).copied();
        let owned = self.cars.iter().any(|c| event.vehicles.contains(&c.vehicle_id));
        // 0x4ECC00: the least `purchase_price` above nothing, or used price
        // on eBay for such a car.
        let mut ebay = self.ebay.clone();
        let cheapest = event
            .vehicles
            .iter()
            .filter_map(|&id| {
                let price = catalogue.vehicles.get(&id)?.purchase_price;
                let used = if price > 0 { ebay.cheapest(catalogue, id) } else { None };
                Some(used.map_or(price, |used| used.min(price)))
            })
            .filter(|&price| price > 0)
            .min();
        Slate {
            slot,
            discipline: event.discipline.clone(),
            name: event.name.clone(),
            picture: event.podium_picture.clone(),
            sponsor: catalogue.sponsors.get(&event.sponsor_id).map(|s| s.file.clone()),
            label: match cheapest {
                _ if !open => Label::None,
                Some(price) if !owned => Label::From(price),
                _ if best.is_none() => Label::New,
                _ => Label::None,
            },
            best: best.filter(|_| open),
        }
    }
}
