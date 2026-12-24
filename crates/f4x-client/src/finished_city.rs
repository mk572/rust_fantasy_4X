//! A city of the human's that has finished its production has nothing in hand (`game-flow.md` 6).

use crate::built_popup::FinishedNotice;
use crate::preferences::Pref;
use crate::view::{App, Screen, HUMAN};
use f4x_core::city::production::ProductionItem;

impl App {
    pub(crate) fn note_finished(&mut self, city: hecs::Entity, item: ProductionItem) {
        if self.game.economy().city_owner(city) == Some(HUMAN) {
            self.finished_cities.push_back((city, item));
        }
    }

    pub(crate) fn finished_city_frame(&mut self) -> bool {
        if self.finished_cities.is_empty()
            || self.game.in_battle()
            || !matches!(self.screen, Screen::Map)
            || self.turn_events.is_some()
            || !self.modals.is_empty()
            || !self.game.offers(HUMAN).is_empty()
        {
            return false;
        }
        if !self.prefs.get(Pref::OpenFinishedCities) {
            self.finished_cities.clear();
            return false;
        }
        while let Some((city, item)) = self.finished_cities.pop_front() {
            let economy = self.game.economy();
            if economy.city_owner(city) != Some(HUMAN) {
                continue;
            }
            if economy.city_production(city).item.is_none() {
                self.open_city_screen(city);
                match item {
                    ProductionItem::Building(b) => self.announce_built(city, b),
                    _ => self.modals.enqueue(FinishedNotice { city, item }),
                }
                return true;
            }
            if let ProductionItem::Building(b) = item {
                self.announce_built(city, b);
                return true;
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use crate::view::{App, Screen, HUMAN};
    use f4x_core::city::production::ProductionItem;
    use f4x_core::player::PlayerId;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    fn city_of(app: &App, player: PlayerId) -> Result<hecs::Entity, &'static str> {
        app.game
            .economy()
            .cities_of(player)
            .first()
            .map(|(e, _)| *e)
            .ok_or("the wizard has no city")
    }

    #[test]
    fn a_city_that_finished_opens_its_screen_on_the_map() -> TestResult {
        let mut app = App::for_test();
        let city = city_of(&app, HUMAN)?;
        app.game.scenario_clear_production(city);
        app.note_finished(city, ProductionItem::Housing);
        assert!(app.finished_city_frame());
        assert!(matches!(app.screen, Screen::City(c) if c == city));
        assert!(
            app.modals.has(crate::modal::kind::BUILT),
            "the message is over the city screen"
        );
        assert!(app.finished_cities.is_empty(), "the queue is empty now");
        Ok(())
    }

    #[test]
    fn nothing_opens_for_a_city_of_another_player_or_one_that_has_an_item_again() -> TestResult {
        let mut app = App::for_test();
        let rival = (0..4)
            .map(PlayerId)
            .filter(|&p| p != HUMAN)
            .find_map(|p| city_of(&app, p).ok())
            .ok_or("no rival city")?;
        app.game.scenario_clear_production(rival);
        app.note_finished(rival, ProductionItem::Housing);
        assert!(
            app.finished_cities.is_empty(),
            "a rival's city is not noted"
        );
        let own = city_of(&app, HUMAN)?;
        app.game
            .set_production(own, ProductionItem::TradeGoods)
            .map_err(|e| format!("{e:?}"))?;
        app.note_finished(own, ProductionItem::Housing);
        assert!(!app.finished_city_frame(), "it has an item again");
        assert!(matches!(app.screen, Screen::Map));
        Ok(())
    }

    #[test]
    fn with_the_switch_off_no_city_opens_and_the_queue_is_dropped() -> TestResult {
        let mut app = App::for_test();
        let city = city_of(&app, HUMAN)?;
        app.game.scenario_clear_production(city);
        app.note_finished(city, ProductionItem::Housing);
        app.prefs
            .set(crate::preferences::Pref::OpenFinishedCities, false);
        assert!(!app.finished_city_frame());
        assert!(matches!(app.screen, Screen::Map));
        assert!(app.finished_cities.is_empty());
        Ok(())
    }

    #[test]
    fn the_screen_waits_while_the_turn_changes() -> TestResult {
        let mut app = App::for_test();
        let city = city_of(&app, HUMAN)?;
        app.game.scenario_clear_production(city);
        app.note_finished(city, ProductionItem::Housing);
        app.turn_events = Some(Vec::new());
        assert!(!app.finished_city_frame());
        app.turn_events = None;
        assert!(app.finished_city_frame());
        Ok(())
    }
}
