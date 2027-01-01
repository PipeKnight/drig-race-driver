//! Select Car and View Cars in the garage: a fan of car cards, and the
//! buttons of the front one after Select (`event_vehicle_select`,
//! `buy_vehicle_buttons`, `vehicle_select`, `view_vehicle_buttons` of
//! `system/states.bin`; docs/CAREER_SCREEN.md). Devices without the garage
//! keep the text pages of the same `Page`s.
use super::*;
use crate::career_cards::{Card, Pressed, Stat, View};
use crate::garage_menu::{fan::CARDS, pages};
use grid_tools::hud_audio::Cue;

/// The scene of View Car (`view_vehicle` of `system/states.bin`).
const VIEW_SCENE: &str = "car_unlock";
/// How long a card rests before its car comes into the garage (0xCC3BF8) [D].
const REST_SECONDS: f32 = 3.;

/// The car on show in the garage.
#[derive(Default)]
pub(super) struct Showroom {
    /// The car asked for last; `None`: still the one of the program's start.
    pub asked: Option<String>,
    /// The front card and how long it has rested.
    front: String,
    rested: f32,
    /// View Car runs: the page waits.
    pub viewing: bool,
}

pub(super) const METRES_A_MILE: f64 = 1_609.344;

/// A car on a card, and what Select does with it: a step at once, or its
/// buttons.
struct Choice {
    card: Card,
    enter: Option<Action>,
    buttons: Vec<(String, Action)>,
}

/// One step on from `at` round a ring of `n`.
fn round(at: usize, n: usize, forward: bool) -> usize {
    (at + if forward { 1 } else { n - 1 }) % n
}

impl Screen {
    /// The garage shows this page's cars itself.
    pub(super) fn car_page(&self) -> bool {
        matches!(self.page, Page::Cars(_) | Page::Garage | Page::Car(_)) && self.car_view().is_some()
    }

    fn car_card(&self, vehicle_id: i32, price: (&str, &str, i64), owned: bool, listed: bool) -> Card {
        let stem = self.stem(vehicle_id);
        let known = self.names.ratings.get(&stem);
        let (maker, model) = known.and_then(|car| car.names.clone()).unwrap_or_else(|| (String::new(), self.names.car(&stem)));
        let [speed, acceleration, grip, brakes, _] = known.map_or([0; 5], |car| car.ratings);
        let row = |id: &str, fallback: &str, stat: Stat| (self.text(id, fallback), stat);
        Card {
            maker,
            model,
            stats: vec![
                row(price.0, price.1, Stat::Words(self.cat.money(price.2))),
                row("vehicle_class_header", "Discipline", Stat::Words(known.map(|car| car.class.clone()).unwrap_or_default())),
                row("top_speed_rating_header", "Top Speed", Stat::Dots(speed)),
                row("acceleration_rating_header", "Acceleration", Stat::Dots(acceleration)),
                row("grip_rating_header", "Grip", Stat::Dots(grip)),
                row("brakes_rating_header", "Brakes", Stat::Dots(brakes)),
            ],
            logo: known.map(|car| format!("l_{}", car.maker)).unwrap_or_default(),
            grade: known.map(|car| car.grade.clone()).unwrap_or_default(),
            car: stem,
            listed,
            owned,
        }
    }

    fn own_card(&self, car: &grid_tools::career::state::OwnedCar) -> Card {
        let value = self.cat.vehicles.get(&car.vehicle_id).map_or(0, |v| v.sale_price);
        let listed = self.career.ebay.listings.iter().any(|l| l.vehicle_id == car.vehicle_id);
        self.car_card(car.vehicle_id, ("sale_value_header", "Sale Value", value), true, listed)
    }

    /// The cars of the page, as many as the fan holds.
    fn car_choices(&self) -> Vec<Choice> {
        let mut choices: Vec<Choice> = match &self.page {
            Page::Cars(i) => self.offers.get(*i).into_iter().flat_map(|offer| {
                offer.field_cars.iter().filter_map(move |stem| {
                    let own = self.career.cars.iter().find(|c| self.cat.vehicles.get(&c.vehicle_id).is_some_and(|v| v.stem == *stem));
                    if let Some(own) = own {
                        let enter = Action::Go(Page::Options(Entry::Event(*i, stem.clone())));
                        return Some(Choice { card: self.own_card(own), enter: Some(enter), buttons: Vec::new() });
                    }
                    let car = self.event_vehicle(offer.event_id, stem).filter(|car| car.purchasable)?;
                    let new = (self.text("buy_new_button_header", "Buy New"), Action::BuyNew(car.id));
                    let used = (self.text("buy_on_ebay_button_header", "Buy On eBay"), Action::Go(Page::Ebay(Some(*i))));
                    let price = ("purchase_price_header", "Purchase Price", car.purchase_price);
                    Some(Choice { card: self.car_card(car.id, price, false, false), enter: None, buttons: vec![new, used] })
                })
            }).collect(),
            Page::Garage | Page::Car(_) | Page::SellConfirm(_) => self.career.cars.iter().enumerate()
                .map(|(i, car)| Choice { card: self.own_card(car), enter: Some(Action::Go(Page::Car(i))), buttons: self.own_buttons(i) })
                .collect(),
            _ => Vec::new(),
        };
        choices.truncate(CARDS);
        choices
    }

    /// The buttons of a car of one's own: as the rows of its text page, by
    /// their plain names.
    fn own_buttons(&self, car: usize) -> Vec<(String, Action)> {
        let rows = self.car_rows(car);
        rows.into_iter().map(|(row, action)| {
            let name = match action {
                Action::Go(Page::SellConfirm(_)) => self.text("sell_vehicle_button_header", "Sell Car"),
                _ => row,
            };
            (name, action)
        }).collect()
    }

    /// The front car, and the chosen button while its buttons are out.
    fn car_front(&self) -> (usize, Option<usize>) {
        match self.page {
            Page::Car(i) => (i, Some(self.cursor)),
            Page::SellConfirm(i) => {
                let sell = |(_, action): &(String, Action)| *action == Action::Go(Page::SellConfirm(i));
                (i, self.own_buttons(i).iter().position(sell).or(Some(0)))
            }
            _ => (self.cursor, self.pill),
        }
    }

    /// What the garage shows of the page. The question before a sale stands
    /// over it.
    pub(super) fn car_view(&self) -> Option<View> {
        if !self.cards {
            return None;
        }
        let choices = self.car_choices();
        let (front, pill) = self.car_front();
        let front = front.min(choices.len().checked_sub(1)?);
        let buttons = &choices[front].buttons;
        let pill = pill.map(|pill| pill.min(buttons.len().saturating_sub(1)));
        Some(View {
            title: self.text("vehicle_select_title", "Select Car"),
            garage: !matches!(self.page, Page::Cars(_)),
            front,
            pills: pill.map(|_| buttons.iter().map(|(name, _)| name.clone()).collect()).unwrap_or_default(),
            pill: pill.unwrap_or(0),
            cards: choices.into_iter().map(|choice| choice.card).collect(),
        })
    }

    /// The front card's car, and whether it is one's own; on Race Options
    /// the car that enters the event.
    fn front_car(&self) -> Option<(String, bool)> {
        if let Page::Options(entry) = &self.page {
            return match entry {
                Entry::Event(_, car) if self.cards => Some((car.clone(), true)),
                _ => None,
            };
        }
        let choices = self.car_choices();
        let card = &choices.get(self.car_front().0.min(choices.len().checked_sub(1)?))?.card;
        Some((card.car.clone(), card.owned))
    }

    /// View Car, which cars of one's own have on the third button
    /// (`select_change_car` 0x53F250, +0x3FA) [D].
    pub(super) fn view_prompt(&self) -> Option<Prompt> {
        self.front_car().filter(|(_, own)| *own)
            .map(|_| Prompt::new(Key::Button3, self.text("buttontext_view_car", "View Car")))
    }

    /// A frame of the front card: when it has rested, its car is asked for.
    pub(super) fn rest_car(&mut self, seconds: f32) {
        let Some((car, _)) = self.front_car() else { return };
        let room = &mut self.showroom;
        if room.front != car {
            (room.front, room.rested) = (car, 0.);
        } else if room.asked.as_ref() != Some(&car) {
            room.rested += seconds;
            if room.rested > REST_SECONDS {
                room.asked = Some(car);
            }
        }
    }

    /// A chosen car comes in without the rest (0x53A580) [V].
    pub(super) fn chosen_car(&mut self) {
        if matches!(self.page, Page::Options(_))
            && let Some((car, _)) = self.front_car()
        {
            self.showroom.asked = Some(car);
        }
    }

    /// View Car: its car at once, and the garage turns round it.
    pub(super) fn view_car(&mut self, camera: &mut crate::garage_world::GarageCamera) {
        if let Some((car, true)) = self.front_car()
            && camera.present_held(VIEW_SCENE)
        {
            log_line!("drive_career version=1 event=view_car car={car}");
            self.showroom.asked = Some(car);
            self.showroom.viewing = true;
            self.sounds.push(Cue::Select);
        }
    }

    /// An eBay page that stands in the cars' zone.
    pub(super) fn ebay_page(&self) -> bool {
        self.cards && match self.page {
            Page::Ebay(_) => !self.used.is_empty(),
            Page::SellEbay(..) | Page::SellEbayConfirm(..) => true,
            _ => false,
        }
    }

    /// Help, which eBay's offers have on the fourth button.
    pub(super) fn help_prompt(&self) -> Option<Prompt> {
        (matches!(self.page, Page::Ebay(_)) && !self.used.is_empty())
            .then(|| Prompt::new(Key::Button4, self.text("ebay_buy_help", "Help")))
    }

    /// The offers of one model (`ebay_buy_car`), or the terms of an auction
    /// of one's own (`ebay_sell_car`).
    pub(super) fn ebay_view(&self) -> Option<pages::View> {
        if !self.ebay_page() {
            return None;
        }
        let mut view = pages::View::default();
        view.pictures.insert("ebay_logo".into(), pages::EBAY_SIGNS[0].into());
        match self.page {
            Page::Ebay(_) => {
                view.glyph = pages::EBAY_BUY;
                view.choices = Some((&pages::EBAY_CARS, self.cursor));
                let grounds = grid_tools::career::ebay::grounds(&self.used);
                for (i, item) in pages::EBAY_CARS.into_iter().enumerate() {
                    let Some(car) = self.used.get(i) else {
                        view.hidden.push(item.into());
                        continue;
                    };
                    let team = |driver| self.cat.hireable.iter().find(|h| h.driver_id == driver).map(|h| super::team_name(&self.cat, h.team_id, &self.labels));
                    let seller = car.seller.map(|driver| self.driver_name(driver)).unwrap_or_default();
                    let details = self.text("ebay_buy_screen_seller", "Seller: [SELLER]")
                        .replace("[SELLER]", &seller)
                        .replace("[SELLER_TEAM]", &car.seller.and_then(team).unwrap_or_default());
                    self.auction_item(&mut view, item, car.vehicle_id, details, [
                        self.length(f64::from(car.miles) * METRES_A_MILE),
                        car.event_wins.to_string(),
                        car.events.to_string(),
                        car.major_crashes.to_string(),
                    ]);
                    // A seller counts the events entered, one's own page the races won.
                    view.texts.insert(format!("{item}/pill/info_header_3"), self.text("ebay_buy_screen_events_entered", "Events Entered"));
                    if let Some(livery) = self.cat.sale_pictures.livery(car) {
                        view.pictures.insert(format!("{item}/car"), format!("{}{livery}", pages::EBAY_CAR));
                    }
                    view.pictures.insert(format!("{item}/bg"), format!("{}{}", pages::EBAY_GROUND, grounds[i]));
                    view.texts.insert(format!("{item}/pill/price"), self.cat.money(car.price));
                    view.pictures.insert(format!("{item}/logo"), pages::EBAY_SIGNS[1].into());
                }
            }
            Page::SellEbay(i, terms) | Page::SellEbayConfirm(i, terms) => {
                view.glyph = pages::EBAY_SELL;
                let row = if matches!(self.page, Page::SellEbay(..)) { self.cursor } else { usize::MAX };
                view.choices = Some((&pages::EBAY_TERMS, row));
                view.lit = Some("car_pill");
                for (item, [low, high]) in pages::EBAY_TERMS.into_iter().zip(terms.ends()) {
                    view.ends.extend([(item, true, low), (item, false, high)].into_iter().filter(|end| end.2).map(|(item, left, _)| (item, left)));
                }
                let car = self.career.cars.get(i)?;
                let new = self.cat.vehicles.get(&car.vehicle_id).map_or(0, |v| v.purchase_price);
                let details = self.text("ebay_sell_price_as_new", "Price as new: [PRICE]").replace("[PRICE]", &self.cat.money(new));
                self.auction_item(&mut view, "car_pill", car.vehicle_id, details, [
                    self.length(car.odometer_m),
                    car.event_wins.to_string(),
                    car.race_wins.to_string(),
                    car.major_crashes.to_string(),
                ]);
                // A car of one's own has no price yet.
                view.hidden.push("buy_it_now".into());
                let events = match terms.events {
                    1 => self.text("ebay_event_non_plural", "Event"),
                    _ => self.text("ebay_event_plural", "Events"),
                };
                for (item, key, fallback, value) in [
                    ("duration", "ebay_sell_auction_duration", "Set Listing Duration", format!("{} {events}", terms.events)),
                    ("start_price", "ebay_sell_start_price", "Set Listing Start Price", self.cat.money(terms.start)),
                    ("buy_now_price", "ebay_sell_fixed_price", "Set Fixed Price", self.cat.money(terms.fixed)),
                ] {
                    view.texts.insert(format!("{item}/header"), self.text(key, fallback));
                    view.texts.insert(format!("{item}/content"), value);
                }
                view.pictures.insert("buy_now_price/logo".into(), pages::EBAY_SIGNS[1].into());
            }
            _ => return None,
        }
        Some(view)
    }

    /// A car's distance, in miles or kilometres by the units option and
    /// without decimals (0x4CEEA0, 0x4E7200 and 0x4CF3F0) [D].
    pub(super) fn length(&self, metres: f64) -> String {
        crate::nationality::length((metres / 1000.) as f32, self.imperial, 0, |key, english| self.text(key, english))
    }

    /// A car as eBay lists it: its picture, names and history.
    fn auction_item(&self, view: &mut pages::View, item: &str, vehicle: i32, details: String, history: [String; 4]) {
        let stem = self.stem(vehicle);
        let names = self.names.ratings.get(&stem).and_then(|car| car.names.clone());
        let (maker, model) = names.unwrap_or_else(|| (String::new(), self.names.car(&stem)));
        let mut text = |part: &str, text: String| {
            view.texts.insert(format!("{item}/pill/{part}"), text);
        };
        text("header", maker);
        text("subheader", model);
        text("details", details);
        let heads = [
            ("ebay_buy_screen_mileage", "Total Mileage"),
            ("ebay_buy_screen_event_wins", "Event Wins"),
            ("ebay_buy_screen_race_wins", "Race Wins"),
            ("ebay_buy_screen_terminal_crashes", "Wrecked"),
        ];
        for (i, ((key, fallback), content)) in heads.into_iter().zip(history).enumerate() {
            text(&format!("info_header_{}", i + 1), self.text(key, fallback));
            text(&format!("info_content_{}", i + 1), content);
        }
        // The special cars of an unlock wear their model's picture.
        let model = stem.split_once("_bonus").map_or(stem.as_str(), |(model, _)| model);
        view.pictures.insert(format!("{item}/car"), format!("{}{model}_user", pages::EBAY_CAR));
        view.pictures.insert(format!("{item}/bg"), format!("{}{}", pages::EBAY_GROUND, grid_tools::career::ebay::own_ground(vehicle)));
    }

    /// How many cars the page has, for the sound of a change.
    pub(super) fn car_count(&self) -> usize {
        self.car_choices().len()
    }

    /// The card a page opens with, coming from `from`: the car that was left,
    /// else the first of one's own (AUTHORED).
    pub(super) fn first_card(&self, from: &Page) -> usize {
        let choices = self.car_choices();
        let left = match (from, &self.page) {
            (Page::Options(Entry::Event(_, stem)), Page::Cars(_)) => choices.iter().position(|c| c.card.car == *stem),
            (Page::Ebay(_), Page::Cars(_)) => Some(self.car_left),
            (Page::Car(i) | Page::SellConfirm(i), Page::Garage) => Some(*i),
            (_, Page::Cars(_)) => choices.iter().position(|c| c.enter.is_some()),
            _ => None,
        };
        left.unwrap_or(0).min(choices.len().saturating_sub(1))
    }

    /// One frame of input on the cards; the action it chose.
    pub(super) fn choose_car(&mut self, nav: &Nav, pressed: Option<Pressed>) -> Option<Action> {
        let mut choices = self.car_choices();
        let (front, pill) = self.car_front();
        let front = front.min(choices.len().checked_sub(1)?);
        let count = choices.len();
        let choice = choices.swap_remove(front);
        let back = nav.back || nav.pause;
        let way = match pressed {
            Some(Pressed::Turn(forward)) => Some(forward),
            _ => (nav.left != nav.right).then_some(nav.right),
        };
        let Some(pill) = pill else {
            self.cursor = front;
            if back {
                return self.parent().map(Action::Go);
            }
            if let Some(forward) = way.filter(|_| count > 1) {
                self.cursor = round(front, count, forward);
                return None;
            }
            if nav.select || pressed == Some(Pressed::Card) {
                if choice.enter.is_none() && !choice.buttons.is_empty() {
                    self.pill = Some(0);
                    self.sounds.push(Cue::Select);
                }
                return choice.enter;
            }
            return None;
        };
        let last = choice.buttons.len().checked_sub(1)?;
        let pill = pill.min(last);
        let mut to = way.map_or(pill, |forward| round(pill, last + 1, forward));
        let mut select = nav.select;
        if let Some(Pressed::Pill(at)) = pressed
            && at <= last
        {
            select |= at == pill;
            to = at;
        }
        if to != pill {
            self.sounds.push(Cue::UdlrMove);
        }
        if matches!(self.page, Page::Car(_)) {
            self.cursor = to;
            if back {
                return self.parent().map(Action::Go);
            }
        } else {
            self.pill = (!back).then_some(to);
            if back {
                self.sounds.push(Cue::Back);
                return None;
            }
        }
        let new = choice.buttons.first().map(|button| button.1.clone());
        let action = choice.buttons.into_iter().nth(to).map(|(_, action)| action).filter(|_| select)?;
        if matches!(self.page, Page::Cars(_)) {
            (self.pill, self.car_left) = (None, front);
            // eBay shows offers of this one model.
            if let Some(&Action::BuyNew(car)) = new.as_ref() {
                self.used_model = Some(car);
            }
        }
        Some(action)
    }
}

/// A press anywhere ends View Car, as Select does: its picture has no hints
/// to press (AUTHORED).
pub(super) fn press_ends_view(
    screen: Res<Screen>,
    camera: Option<ResMut<crate::garage_world::GarageCamera>>,
    mouse: Res<ButtonInput<MouseButton>>,
    touches: Res<Touches>,
) {
    if let Some(mut camera) = camera
        && screen.showroom.viewing
        && camera.presenting()
        && (mouse.just_pressed(MouseButton::Left) || touches.any_just_pressed())
    {
        camera.skip();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The team's cars go round, Select brings the front one's buttons, and
    /// Back takes them away before it leaves; a sale is asked for over them.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn the_cards_of_the_teams_cars() {
        let root = PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        let cat = Catalogue::load(&root).unwrap();
        let db = grid_tools::read_database(&root).unwrap();
        let mut career = Career::new();
        career.money = 90_000_000;
        let mut ids: Vec<i32> = cat.vehicles.values().filter(|v| v.purchasable).map(|v| v.id).collect();
        ids.sort_unstable();
        ids[..3].iter().for_each(|&id| career.buy_car(&cat, id).unwrap());
        let mut s = Screen::new(cat, career, std::env::temp_dir(), Labels::load(&root), root.clone());
        s.names = Names::load(&root, &db, &BTreeMap::new(), &s.labels);
        let n = s.career.cars.len();
        s.page = Page::Garage;
        assert!(!s.car_page() && s.car_view().is_none(), "without the garage the text page stays");
        s.cards = true;
        let key = |set: fn(&mut Nav)| {
            let mut nav = Nav::default();
            set(&mut nav);
            nav
        };
        let (left, right, select, back) = (key(|n| n.left = true), key(|n| n.right = true), key(|n| n.select = true), key(|n| n.back = true));
        let view = s.car_view().unwrap();
        println!("{:#?}", view.cards[0]);
        assert_eq!((view.cards.len(), view.front, view.pills.len()), (n, 0, 0));
        for card in &view.cards {
            assert!(!card.maker.is_empty() && !card.model.is_empty() && !card.grade.is_empty(), "{card:?}");
            assert!(card.stats.iter().all(|(name, stat)| !name.is_empty() && !matches!(stat, Stat::Words(w) if w.is_empty()) && !matches!(stat, Stat::Dots(d) if !(1..=10).contains(d))), "{card:?}");
        }
        // A card that rests brings its car, a turn starts the time anew.
        assert!(s.view_prompt().is_some());
        s.rest_car(1.);
        s.rest_car(2.5);
        assert_eq!(s.showroom.asked, None);
        s.cursor = 1;
        s.rest_car(1.);
        s.rest_car(2.5);
        assert_eq!(s.showroom.asked, None);
        s.rest_car(1.);
        assert_eq!(s.showroom.asked.as_deref(), Some(view.cards[1].car.as_str()));
        // View Car asks at once; Select ends it.
        s.cursor = 0;
        let mut camera = crate::garage_world::GarageCamera::load(&root, crate::garage_world::DATABASE, "garage_01", crate::career_cards::VIEW_ZONE).unwrap();
        s.view_car(&mut camera);
        assert!(s.showroom.viewing && s.showroom.asked.as_deref() == Some(view.cards[0].car.as_str()));
        let run = |camera: &mut crate::garage_world::GarageCamera, seconds: f32| {
            (0..(seconds * 32.) as usize).for_each(|_| camera.step(1. / 32.));
            camera.presenting()
        };
        assert!(run(&mut camera, 5.) && camera.dark(), "it waits for the car");
        camera.release();
        assert!(run(&mut camera, 3.) && !camera.dark());
        camera.skip();
        assert!(!run(&mut camera, 2.) && !camera.dark(), "the page is back");
        s.showroom.viewing = false;
        // Race Options shows the car that was chosen for the event at once;
        // a driver offer has no car of one's own.
        s.page = Page::Options(Entry::Event(0, "350".into()));
        s.chosen_car();
        assert!(s.showroom.asked.as_deref() == Some("350") && s.view_prompt().is_some());
        assert!(s.sheet().prompts.iter().any(|p| p.key == Key::Button3));
        s.page = Page::Options(Entry::Offer(0));
        s.chosen_car();
        assert!(s.showroom.asked.as_deref() == Some("350") && s.view_prompt().is_none());
        s.page = Page::Garage;
        assert_eq!((s.choose_car(&left, None), s.cursor), (None, n - 1));
        assert_eq!((s.choose_car(&Nav::default(), Some(Pressed::Turn(true))), s.cursor), (None, 0));
        assert_eq!((s.choose_car(&right, None), s.cursor), (None, 1));
        assert_eq!(s.choose_car(&back, None), Some(Action::Go(Page::Home)));
        assert_eq!(s.choose_car(&select, None), Some(Action::Go(Page::Car(1))));
        (s.page, s.cursor) = (Page::Car(1), 0);
        let view = s.car_view().unwrap();
        println!("{:?}", view.pills);
        assert_eq!((view.front, view.pill, view.pills.len()), (1, 0, s.own_buttons(1).len()));
        // A press on another button chooses it, on the chosen one goes on.
        let sell = s.own_buttons(1).iter().position(|b| b.1 == Action::Go(Page::SellConfirm(1))).unwrap();
        assert_eq!(s.choose_car(&Nav::default(), Some(Pressed::Pill(sell))).is_some(), sell == 0);
        assert_eq!(s.choose_car(&Nav::default(), Some(Pressed::Pill(sell))), Some(Action::Go(Page::SellConfirm(1))));
        s.page = Page::SellConfirm(1);
        assert!(!s.car_page());
        assert_eq!(s.car_view().map(|v| (v.front, v.pill)), Some((1, sell)));
        s.page = Page::Car(1);
        assert_eq!(s.choose_car(&back, None), Some(Action::Go(Page::Garage)));
        s.page = Page::Garage;
        assert_eq!(s.first_card(&Page::Car(1)), 1);
        // Both eBay pages fill every name of the language file's sentences.
        s.used = ids.iter().flat_map(|&id| s.career.ebay.offers(&s.cat, id, None)).take(3).collect();
        assert!(!s.used.is_empty());
        let terms = grid_tools::career::ebay::SaleTerms { events: 1, start: 1000, fixed: 2000 };
        for page in [Page::Ebay(None), Page::SellEbay(1, terms)] {
            s.page = page;
            let view = s.ebay_view().unwrap();
            println!("{:?}", view.texts);
            assert!(view.texts.values().all(|text| !text.contains('[')), "{:?}", view.texts);
        }
        // One event is the least; the prices are free both ways.
        assert_eq!(s.ebay_view().unwrap().ends, [("duration", true)]);
        s.page = Page::SellEbay(1, grid_tools::career::ebay::SaleTerms { events: 4, start: 2000, fixed: 2000 });
        assert_eq!(s.ebay_view().unwrap().ends, [("duration", false), ("start_price", false), ("buy_now_price", true)]);
    }
}
