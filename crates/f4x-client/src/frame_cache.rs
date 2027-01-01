//! What a frame asks of the game again and again and the game changes only now and then (task 693).

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use f4x_core::map::Plane;
use f4x_core::player::finance::Budget;
use f4x_core::player::PlayerId;
use f4x_core::wizard::magic_income::Income;
use f4x_core::world::World;
use f4x_master::Game;

#[derive(Clone, Copy)]
struct Stamped<T> {
    revision: u64,
    player: PlayerId,
    value: T,
}

type Layer = Rc<f4x_core::map::layer::Layer<bool>>;

#[derive(Default)]
pub(crate) struct FrameCache {
    budget: Cell<Option<Stamped<Budget>>>,
    income: Cell<Option<Stamped<Income>>>,
    vision: RefCell<[Option<Stamped<Layer>>; 2]>,
    #[cfg(test)]
    pub(crate) made: Cell<(u32, u32)>,
    #[cfg(test)]
    pub(crate) vision_made: Cell<u32>,
}

impl FrameCache {
    pub(crate) fn budget(&self, game: &super::revised::Revised<Game>, player: PlayerId) -> Budget {
        self.get(
            &self.budget,
            game,
            player,
            |w| w.budget(player),
            |m| m.0 += 1,
        )
    }

    pub(crate) fn income(&self, game: &super::revised::Revised<Game>, player: PlayerId) -> Income {
        self.get(
            &self.income,
            game,
            player,
            |w| w.income(player),
            |m| m.1 += 1,
        )
    }

    pub(crate) fn visibility(
        &self,
        game: &super::revised::Revised<Game>,
        player: PlayerId,
        plane: Plane,
    ) -> Layer {
        let layer = plane as usize;
        let revision = game.revision();
        let mut cache = self.vision.borrow_mut();
        if let Some(s) = &cache[layer] {
            if s.revision == revision && s.player == player {
                return Rc::clone(&s.value);
            }
        }
        let value = Rc::new(game.economy().visibility(player, plane));
        cache[layer] = Some(Stamped {
            revision,
            player,
            value: Rc::clone(&value),
        });
        #[cfg(test)]
        self.vision_made.set(self.vision_made.get() + 1);
        value
    }

    fn get<T: Copy>(
        &self,
        cell: &Cell<Option<Stamped<T>>>,
        game: &super::revised::Revised<Game>,
        player: PlayerId,
        make: impl Fn(&World) -> T,
        _count: impl Fn(&mut (u32, u32)),
    ) -> T {
        let revision = game.revision();
        if let Some(s) = cell.get() {
            if s.revision == revision && s.player == player {
                return s.value;
            }
        }
        let value = make(game);
        cell.set(Some(Stamped {
            revision,
            player,
            value,
        }));
        #[cfg(test)]
        {
            let mut m = self.made.get();
            _count(&mut m);
            self.made.set(m);
        }
        value
    }
}

#[cfg(test)]
mod tests {
    use crate::view::App;

    fn same_as_fresh(app: &App) {
        use f4x_core::map::Plane;
        for plane in [Plane::Arcanus, Plane::Myrror] {
            assert_eq!(
                *app.cache.visibility(&app.game, app.me, plane),
                app.game.economy().visibility(app.me, plane)
            );
        }
        assert_eq!(app.cache.budget(&app.game, app.me), app.game.budget(app.me));
        assert_eq!(app.cache.income(&app.game, app.me), app.game.income(app.me));
    }

    #[test]
    fn a_cached_budget_and_income_follow_commands_direct_calls_and_a_load() {
        let mut app = App::for_test();
        same_as_fresh(&app);
        let made = app.cache.made.get();
        for _ in 0..5 {
            same_as_fresh(&app);
        }
        assert_eq!(app.cache.made.get(), made, "unchanged game: not made again");

        for _ in 0..3 {
            app.game.play_round();
            same_as_fresh(&app);
        }
        assert_ne!(app.cache.made.get(), made, "a change makes them again");
        let seen = app.cache.vision_made.get();
        app.cache
            .visibility(&app.game, app.me, f4x_core::map::Plane::Arcanus);
        assert_eq!(
            app.cache.vision_made.get(),
            seen,
            "asked again: not made again"
        );

        let (_, at) = app.game.economy().cities_of(app.me)[0];
        let num = {
            let units = app.game.units();
            let first = *units
                .player_units(app.me)
                .first()
                .expect("the human has a unit");
            units.unit_def(first).expect("a unit has its rules").num
        };
        let kind = app
            .game
            .content()
            .rules
            .units
            .id_numbered(num)
            .expect("the rules have it");
        let before = app.cache.budget(&app.game, app.me);
        app.game.spawn_unit(app.me, at, kind);
        same_as_fresh(&app);
        assert_ne!(
            app.cache.budget(&app.game, app.me),
            before,
            "the new unit's upkeep"
        );

        let path = std::env::temp_dir().join(format!("f4x-cache-{}.save", std::process::id()));
        app.save_to(&path);
        app.load_from(&path).expect("the save loads");
        let _ = std::fs::remove_file(&path);
        same_as_fresh(&app);
    }
}
