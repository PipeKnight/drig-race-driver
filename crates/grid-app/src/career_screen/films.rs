//! The films that explain the special disciplines, on the details of an event or a driver offer
//! (docs/FILMS.md): once before the player goes on, and always with Button 3.
use super::{Page, Screen};
use crate::{
    film::{self, Film},
    menu_panel::{Key, Prompt},
};

impl Screen {
    /// The discipline of the open details and its film, if it has one.
    fn discipline_film(&self) -> Option<(&str, Film)> {
        let event = match self.page {
            Page::Details(i) => self.offers.get(i)?.event_id,
            Page::OfferDetails(i) => self.cat.driver_offers.get(&self.driver_offers.get(i)?.offer_id)?.event_id,
            _ => return None,
        };
        let name = &self.cat.event(event)?.discipline;
        Some((name, film::discipline(name)?))
    }

    pub(super) fn film_prompt(&self) -> Option<Prompt> {
        self.discipline_film()?;
        Some(Prompt::new(Key::Button3, self.text("view_discipline_video", "View Discipline Video")))
    }

    /// The film to play now: with `help` always, else only until it was seen once in this career
    /// (0x5798F0) [V]. It counts as seen from here on.
    pub(super) fn explain_discipline(&mut self, help: bool) -> Option<Film> {
        let (name, film) = self.discipline_film()?;
        if self.career.films_seen.contains(name) {
            return help.then_some(film);
        }
        let name = name.to_owned();
        self.career.films_seen.insert(name);
        if let Err(error) = self.save() {
            eprintln!("career save: {error}");
        }
        Some(film)
    }
}

#[cfg(test)]
mod tests {
    use super::super::*;
    use std::collections::BTreeSet;

    /// Every event run by special rules has its film, and the files are there.
    /// The details offer it once, and with Button 3 again.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn special_disciplines_have_their_films() {
        let root = PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        let cat = Catalogue::load(&root).unwrap();
        let mut films = BTreeSet::new();
        for event in cat.events.values() {
            let film = crate::film::discipline(&event.discipline);
            assert!(film.is_some() || !(2..=7).contains(&event.competition_format_id), "{} {}", event.id, event.discipline);
            assert!(film.is_none() || event.discipline != "Touring_Car");
            films.extend(film.map(|f| f.file));
        }
        assert_eq!(films.len(), 6);
        for file in films.into_iter().chain([crate::film::OPENING, crate::film::FIRST_RACE, crate::film::CREDITS].map(|f| f.file)) {
            grid_formats::bink::Film::open(grid_formats::game_fs::open(root.join("video").join(file)).unwrap()).unwrap();
        }

        let has = |special: bool| {
            let mut offers = cat.driver_offers.values();
            let is = |o: &&grid_tools::career::data::DriverOffer| {
                cat.event(o.event_id).is_some_and(|e| crate::film::discipline(&e.discipline).is_some() == special)
            };
            let offer = offers.find(is).unwrap();
            let race = offer.races[0].clone();
            OfferRun { offer_id: offer.id, label: String::new(), car: String::new(), field_cars: Vec::new(), race: (race, String::new()) }
        };
        let runs = vec![has(false), has(true)];
        let dir = std::env::temp_dir().join(format!("grid-films-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut s = Screen::new(cat, Career::new(), dir.clone(), Labels::default(), root);
        s.driver_offers = runs;
        s.page = Page::OfferDetails(0);
        assert!(s.film_prompt().is_none() && s.explain_discipline(true).is_none());
        s.page = Page::OfferDetails(1);
        assert_eq!(s.film_prompt().unwrap().key, crate::menu_panel::Key::Button3);
        let film = s.explain_discipline(false);
        assert!(film.is_some());
        assert_eq!((s.explain_discipline(false), s.explain_discipline(true)), (None, film));
        assert_eq!(save::load(&dir.join(SAVE)).unwrap().films_seen.len(), 1);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
