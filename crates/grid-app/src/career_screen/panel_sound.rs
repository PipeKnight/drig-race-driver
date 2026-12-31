//! The sounds the original's front-end panels play while they animate
//! (docs/AUDIO_RESEARCH.md §55): the `sfx` keys of the panel events and the
//! money and reputation counters of the screens after an event.
//!
//! The port shows those screens as text without the panel animation, so the
//! moments are the original's own event times counted from the first frame
//! the page takes input [I]; the samples and the lengths are data [D].

use super::Page;
use crate::hud_sound::{HudSink, Message};

/// A list row's `activate` event and the time its whoosh key is reached.
const BANK_ROW: f32 = 0.4;
const BANK_ROW_WHOOSH: f32 = 0.322;
/// `bank_account_count_up` (persistentdatacommon.xml).
const COUNT_UP: f32 = 1.5;
/// `ScreenSponsorObjectivesUpdate`: `spin_pause_time`, then the 0.2 s
/// `show_reward_*` event with its whack; money counts at 50,000 a second.
const SPONSOR_STEP: f32 = 0.6;
const SPONSOR_WHACK: f32 = 0.573;
const SPONSOR_RATE: f32 = 50_000.;
/// `ScreenDriverOfferUpdate`: the fee's and the bonus's whack, the total.
const OFFER_WHACKS: [f32; 2] = [0.873, 1.973];
const OFFER_TOTAL: f32 = 2.9;
/// `race_licence` `enter`: its whoosh; `initial_pause` before the count.
const LICENCE_WHOOSH: f32 = 0.677;
const LICENCE_PAUSE: f32 = 0.5;

const WHACK: [&str; 2] = ["postrace_driveroffer_whack", "postrace_bank_whooshes"];

/// What a screen after an event counts.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Reward {
    /// Standings and news: no panel sound.
    #[default]
    Quiet,
    /// The money of each sponsor's objective.
    Sponsors(Vec<i64>),
    /// A driver offer's money (wages and reward).
    Offer(i64),
    /// The reputation points earned.
    Reputation(i64),
    /// The bank screen's amounts, row by row.
    Bank(Vec<i64>),
}

/// A counter's looped tick and its last sound (`SFX_tick`, `SFX_complete`).
struct Ticker(&'static str, &'static str);
const OFFER_TICKER: Ticker = Ticker("postrace_driveroffer_ticks", "postrace_driveroffer_finish");
const REPUTATION_TICKER: Ticker = Ticker("postrace_rep_ticker_ticks", "postrace_rep_ticker_finish");
const BANK_TICKER: Ticker = Ticker("postrace_bank_ticker_ticks", "postrace_bank_ticker_finish");

type Orders = Vec<(f32, Message)>;

fn play(at: f32, name: &str) -> (f32, Message) {
    (at, Message::Sample(name.to_owned()))
}

impl Ticker {
    /// One count: the loop starts with the first change (0x49E2F0) and stops
    /// by name before the last sound (0x49E510).
    fn count(&self, from: f32, to: f32, orders: &mut Orders) {
        orders.push(play(from, self.0));
        orders.push((to, Message::StopSample(self.0.to_owned())));
        orders.push(play(to, self.1));
    }
}

/// The orders of a reward screen, by seconds from its start.
fn reward_orders(reward: &Reward) -> Orders {
    let mut orders = Vec::new();
    match reward {
        Reward::Quiet => {}
        Reward::Sponsors(money) => {
            // One running total: money that arrives during a count adds to it.
            let mut run: Option<(f32, f32)> = None;
            for (n, &money) in money.iter().enumerate() {
                let step = SPONSOR_STEP * n as f32;
                orders.extend(WHACK.map(|name| play(step + SPONSOR_WHACK, name)));
                if money <= 0 {
                    continue;
                }
                let (at, secs) = (step + SPONSOR_STEP, money as f32 / SPONSOR_RATE);
                run = Some(match run {
                    Some((from, to)) if at <= to => (from, to + secs),
                    ended => {
                        if let Some((from, to)) = ended {
                            OFFER_TICKER.count(from, to, &mut orders);
                        }
                        (at, at + secs)
                    }
                });
            }
            if let Some((from, to)) = run {
                OFFER_TICKER.count(from, to, &mut orders);
            }
        }
        Reward::Offer(total) => {
            for at in OFFER_WHACKS {
                orders.extend(WHACK.map(|name| play(at, name)));
            }
            if *total != 0 {
                OFFER_TICKER.count(OFFER_TOTAL, OFFER_TOTAL + COUNT_UP, &mut orders);
            }
        }
        Reward::Reputation(points) => {
            orders.push(play(LICENCE_WHOOSH, "postrace_bank_whooshes"));
            if *points > 0 {
                // 0x520710: `empty_anim_fast` / `_med` / `_slow` by the
                // points, lengths `reputation_sphere_*_empty`.
                let secs = match points {
                    ..1_000 => 2.5,
                    1_000..10_000 => 3.5,
                    _ => 4.5,
                };
                REPUTATION_TICKER.count(LICENCE_PAUSE, LICENCE_PAUSE + secs, &mut orders);
            }
        }
        Reward::Bank(rows) => {
            // Every amount re-aims the running total over 1.5 s (0x48CEE0),
            // so rows with money 0.4 s apart keep one count going.
            let mut run: Option<(f32, f32)> = None;
            for (n, &amount) in rows.iter().enumerate() {
                let start = BANK_ROW * n as f32;
                orders.push(play(start + BANK_ROW_WHOOSH, "postrace_bank_whooshes"));
                if amount == 0 {
                    continue;
                }
                let at = start + BANK_ROW;
                run = Some(match run {
                    Some((from, to)) if at <= to => (from, at + COUNT_UP),
                    ended => {
                        if let Some((from, to)) = ended {
                            BANK_TICKER.count(from, to, &mut orders);
                        }
                        (at, at + COUNT_UP)
                    }
                });
            }
            if let Some((from, to)) = run {
                BANK_TICKER.count(from, to, &mut orders);
            }
        }
    }
    orders.sort_by(|a, b| a.0.total_cmp(&b.0));
    orders
}

/// The panels a page stands for.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Panel {
    #[default]
    Other,
    /// `career_podium`: the regions and a region's events.
    Podium,
    /// The event's details on the podium (`career_podium_event_details`).
    Details,
    /// Driver Offers and one offer's details (`driver_offers`).
    Offers,
    OfferDetails,
    /// Select Car and View Cars (`car_select`).
    Cars,
    Reward(usize),
}

impl Panel {
    fn of(page: &Page) -> Self {
        match page {
            Page::Regions | Page::Events(_) => Panel::Podium,
            Page::Details(_) => Panel::Details,
            Page::DriverOffers => Panel::Offers,
            Page::OfferDetails(_) => Panel::OfferDetails,
            Page::Cars(_) | Page::Garage | Page::Car(_) => Panel::Cars,
            Page::Rewards(_, at) => Panel::Reward(*at),
            _ => Panel::Other,
        }
    }

    fn on_podium(self) -> bool {
        matches!(self, Panel::Podium | Panel::Details)
    }
}

/// The samples of a change of panel: `career_podium` enter and exit, the
/// details tab's `open` and `close`.
fn change_samples(before: Panel, after: Panel) -> Vec<&'static str> {
    let mut samples = Vec::new();
    if before.on_podium() != after.on_podium() {
        samples.push(if after.on_podium() {
            "podium_lower"
        } else {
            "podium_raise"
        });
    }
    match (before, after) {
        (Panel::Details, Panel::Podium) | (Panel::OfferDetails, Panel::Offers) => {
            samples.push("tab_slide_up")
        }
        (Panel::Details, Panel::Details) | (Panel::OfferDetails, Panel::OfferDetails) => {}
        (_, Panel::Details | Panel::OfferDetails) => samples.push("tab_slide_down"),
        _ => {}
    }
    samples
}

/// The panel sounds under way.
#[derive(Default)]
pub(super) struct PanelSound {
    panel: Panel,
    /// The page's cars (rows before the eBay button) and the shown one.
    car: usize,
    /// The front pane of an open driver offer.
    pane: usize,
    clock: f32,
    /// Orders not yet due, by time.
    due: Orders,
}

impl PanelSound {
    /// One frame of `page` with the cursor on row `cursor`, of which the
    /// first `cars` are cars (Select Car). Returns the orders now due.
    fn step(&mut self, page: &Page, cursor: usize, cars: usize, dt: f32) -> Vec<Message> {
        let panel = Panel::of(page);
        let mut out = Vec::new();
        if panel == self.panel {
            self.clock += dt;
        } else {
            // The page was left during a count: its loop ends with it [I].
            out.extend(
                self.due
                    .drain(..)
                    .map(|(_, order)| order)
                    .filter(|o| matches!(o, Message::StopSample(_))),
            );
            // The glyph's `exitback`, which only the Back links run.
            if self.panel == Panel::Cars && matches!(page, Page::Details(_) | Page::Home) {
                out.push(Message::Sample("carselect_zoom_out".to_owned()));
            }
            out.extend(
                change_samples(self.panel, panel)
                    .into_iter()
                    .map(|name| Message::Sample(name.to_owned())),
            );
            if let Page::Rewards(pages, at) = page
                && let Some(page) = pages.get(*at)
            {
                self.due = reward_orders(&page.reward);
            }
            self.clock = 0.;
        }
        if panel == Panel::Cars && self.panel == Panel::Cars && cursor < cars && self.car != cursor
        {
            // 0x53F250: every change of the shown car.
            // Past the last one the ring goes on at the first.
            let ring = cars > 2 && self.car.abs_diff(cursor) == cars - 1;
            let name = if (cursor < self.car) != ring {
                "car_select_left"
            } else {
                "car_select_right"
            };
            out.push(Message::Sample(name.to_owned()));
        }
        if cursor < cars || panel != Panel::Cars {
            self.car = cursor;
        }
        if panel != self.panel {
            // An offer opens with its first pane, whatever the last one showed.
            self.pane = 0;
        }
        self.panel = panel;
        let due = self.due.partition_point(|(at, _)| *at <= self.clock);
        out.extend(self.due.drain(..due).map(|(_, order)| order));
        out
    }

    /// The panes of an open offer turn: the tabs' `next` and `previous`.
    fn turn(&mut self, pane: usize) -> Option<&'static str> {
        let before = std::mem::replace(&mut self.pane, pane);
        match pane.cmp(&before) {
            _ if self.panel != Panel::OfferDetails => None,
            std::cmp::Ordering::Greater => Some("minitab_up"),
            std::cmp::Ordering::Less => Some("minitab_down"),
            std::cmp::Ordering::Equal => None,
        }
    }
}

/// Plays one frame of the career screen's panel sounds.
pub(super) fn play_frame(screen: &mut super::Screen, dt: f32, sink: Option<&HudSink>) {
    let cars = match &screen.page {
        // While its buttons are out the front car stays.
        Page::Cars(_) | Page::Garage if screen.car_page() => screen.car_count(),
        Page::Cars(_) => screen.actions().len().saturating_sub(1),
        _ => 0,
    };
    let mut orders = screen
        .panel_sound
        .step(&screen.page, screen.cursor, cars, dt);
    let turned = screen.panel_sound.turn(screen.offer_tab);
    orders.extend(turned.map(|name| Message::Sample(name.to_owned())));
    for order in orders {
        if let Some(sink) = sink {
            sink.send(order);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::RewardPage;
    use super::*;

    fn sample(name: &str) -> Message {
        Message::Sample(name.into())
    }

    fn stop(name: &str) -> Message {
        Message::StopSample(name.into())
    }

    fn rewards(reward: Reward) -> Page {
        Page::Rewards(
            vec![RewardPage {
                title: String::new(),
                lines: Vec::new(),
                reward,
                on_loading: false,
            }],
            0,
        )
    }

    /// Every order of a page held for ten seconds, with its time.
    fn run(page: &Page, dt: f32) -> Orders {
        let mut sound = PanelSound::default();
        let mut orders = Vec::new();
        for frame in 0..(10. / dt) as usize {
            orders.extend(
                sound
                    .step(page, 0, 0, dt)
                    .into_iter()
                    .map(|o| (frame as f32 * dt, o)),
            );
        }
        orders
    }

    #[test]
    fn a_bank_screen_whooshes_by_row_and_counts_once() {
        let page = rewards(Reward::Bank(vec![20_000, 0, 5_000, 0]));
        for dt in [1. / 144., 1. / 60., 1. / 25.] {
            let orders = run(&page, dt);
            let at = |m: &Message| {
                orders
                    .iter()
                    .filter(|(_, o)| o == m)
                    .map(|(t, _)| *t)
                    .collect::<Vec<_>>()
            };
            let near = |times: Vec<f32>, want: &[f32]| {
                assert_eq!(times.len(), want.len(), "{times:?}");
                for (t, w) in times.iter().zip(want) {
                    assert!(*t >= w - 1e-3 && *t < w + dt + 1e-3, "{t} {w} at {dt}");
                }
            };
            near(
                at(&sample("postrace_bank_whooshes")),
                &[0.322, 0.722, 1.122, 1.522],
            );
            near(at(&sample("postrace_bank_ticker_ticks")), &[0.4]);
            near(at(&stop("postrace_bank_ticker_ticks")), &[2.7]);
            near(at(&sample("postrace_bank_ticker_finish")), &[2.7]);
        }
        let empty = reward_orders(&Reward::Bank(vec![0, 0]));
        assert_eq!(empty.len(), 2, "no money, no count");
    }

    #[test]
    fn sponsors_offers_and_reputation_follow_their_screens() {
        // A failed objective has its whack and no count; 50,000 count 1 s.
        let orders = reward_orders(&Reward::Sponsors(vec![50_000, 0, 25_000]));
        let whacks: Vec<f32> = orders
            .iter()
            .filter(|(_, o)| *o == sample(WHACK[0]))
            .map(|(t, _)| *t)
            .collect();
        assert_eq!(whacks.len(), 3);
        assert!((whacks[2] - 1.773).abs() < 1e-4);
        let finish: Vec<f32> = orders
            .iter()
            .filter(|(_, o)| *o == sample(OFFER_TICKER.1))
            .map(|(t, _)| *t)
            .collect();
        assert_eq!(
            finish.len(),
            2,
            "the first count ended before the third sponsor's money"
        );
        assert!(
            (finish[0] - 1.6).abs() < 1e-4 && (finish[1] - 2.3).abs() < 1e-4,
            "{finish:?}"
        );

        assert_eq!(reward_orders(&Reward::Offer(0)).len(), 4);
        let offer = reward_orders(&Reward::Offer(9_000));
        assert_eq!(
            offer.last(),
            Some(&(4.4, sample("postrace_driveroffer_finish")))
        );

        let end = |points| {
            reward_orders(&Reward::Reputation(points))
                .last()
                .map(|(t, _)| *t)
        };
        assert_eq!(
            [999, 1_000, 10_000].map(end),
            [Some(3.), Some(4.), Some(5.)]
        );
        assert_eq!(reward_orders(&Reward::Reputation(0)).len(), 1);
        assert!(reward_orders(&Reward::Quiet).is_empty());
    }

    #[test]
    fn leaving_a_screen_ends_its_count() {
        let mut sound = PanelSound::default();
        let page = rewards(Reward::Reputation(5_000));
        sound.step(&page, 0, 0, 0.);
        sound.step(&page, 0, 0, 1.);
        assert_eq!(
            sound.step(&Page::Home, 0, 0, 0.1),
            [stop("postrace_rep_ticker_ticks")]
        );
        assert_eq!(sound.step(&Page::Home, 0, 0, 10.), []);
    }

    #[test]
    fn the_podium_the_tabs_and_the_cars_move() {
        let mut sound = PanelSound::default();
        let region = grid_tools::career::data::Region::Europe;
        let mut go = |page: Page, cursor| sound.step(&page, cursor, 3, 0.1);
        assert_eq!(go(Page::Home, 0), []);
        assert_eq!(go(Page::Regions, 0), [sample("podium_lower")]);
        assert_eq!(go(Page::Events(region), 0), []);
        assert_eq!(go(Page::Details(0), 0), [sample("tab_slide_down")]);
        assert_eq!(go(Page::Events(region), 0), [sample("tab_slide_up")]);
        assert_eq!(go(Page::Details(0), 0), [sample("tab_slide_down")]);
        assert_eq!(go(Page::Cars(0), 0), [sample("podium_raise")]);
        assert_eq!(go(Page::Cars(0), 0), []);
        assert_eq!(go(Page::Cars(0), 1), [sample("car_select_right")]);
        assert_eq!(go(Page::Cars(0), 3), [], "the eBay row shows no car");
        assert_eq!(go(Page::Cars(0), 0), [sample("car_select_left")]);
        assert_eq!(go(Page::DriverOffers, 0), []);
        assert_eq!(go(Page::OfferDetails(1), 0), [sample("tab_slide_down")]);
        assert_eq!(go(Page::DriverOffers, 0), [sample("tab_slide_up")]);
        // Only Back runs the cars' `exitback`.
        go(Page::Cars(0), 0);
        assert_eq!(go(Page::Ebay(Some(0)), 0), []);
        go(Page::Cars(0), 0);
        assert_eq!(
            go(Page::Details(0), 0),
            ["carselect_zoom_out", "podium_lower", "tab_slide_down"].map(sample)
        );
    }

    #[test]
    fn the_panes_of_an_offer_turn_with_their_sounds() {
        let mut sound = PanelSound::default();
        sound.step(&Page::DriverOffers, 0, 0, 0.1);
        assert_eq!(sound.turn(1), None, "no offer is open");
        sound.step(&Page::OfferDetails(0), 0, 0, 0.1);
        assert_eq!([0, 1, 1, 0].map(|pane| sound.turn(pane)), [None, Some("minitab_up"), None, Some("minitab_down")]);
        sound.turn(1);
        sound.step(&Page::DriverOffers, 0, 0, 0.1);
        sound.step(&Page::OfferDetails(1), 0, 0, 0.1);
        assert_eq!(sound.turn(0), None, "an offer opens with its first pane");
    }
}
