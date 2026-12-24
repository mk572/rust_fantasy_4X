//! A screen that owns its state.

use std::mem::{discriminant, Discriminant};

use crate::audio::Track;
use crate::input::Input;
use crate::spell_help::SpellHit;
use crate::view::{App, Screen};

pub(crate) trait Page {
    fn music(&self, _app: &App) -> Option<Track> {
        None
    }

    fn help_at(&self, _app: &App, _x: i32, _y: i32) -> Option<(u16, (f32, f32, f32, f32))> {
        None
    }

    fn spell_at(&self, _app: &App, _x: f32, _y: f32) -> Option<SpellHit> {
        None
    }

    fn start_test_turn(&mut self, _app: &mut App, _forward: bool, _seconds: f64) {}

    fn melee_icon(&self) -> Option<char> {
        None
    }

    fn animating(&self) -> bool {
        false
    }

    fn test_effect(&mut self, _app: &mut App, _kind: &str) {}

    fn frame(&mut self, app: &mut App, input: &Input);
}

#[derive(Default)]
pub(crate) struct Pages(Vec<(Discriminant<Screen>, Box<dyn Page>)>);

impl Pages {
    pub(crate) fn get(&self, screen: &Screen) -> Option<&dyn Page> {
        let key = discriminant(screen);
        self.0.iter().find(|(k, _)| *k == key).map(|(_, p)| &**p)
    }

    fn take(&mut self, screen: &Screen) -> Option<Box<dyn Page>> {
        let key = discriminant(screen);
        let at = self.0.iter().position(|(k, _)| *k == key)?;
        Some(self.0.swap_remove(at).1)
    }

    fn put(&mut self, screen: &Screen, page: Box<dyn Page>) {
        self.take(screen);
        self.0.push((discriminant(screen), page));
    }
}

impl App {
    pub(crate) fn open_page(&mut self, screen: Screen, page: impl Page + 'static) {
        self.pages.put(&screen, Box::new(page));
        self.screen = screen;
    }

    pub(crate) fn show_page(&mut self, screen: Screen, open: impl FnOnce(&mut App)) {
        if self.pages.get(&screen).is_some() {
            self.screen = screen;
        } else {
            open(self);
        }
    }

    pub(crate) fn page_frame(&mut self, input: &Input) {
        let shown = self.screen;
        let Some(mut page) = self.pages.take(&shown) else {
            self.screen = Screen::Map;
            return;
        };
        page.frame(self, input);
        if self.pages.get(&shown).is_none() {
            self.pages.put(&shown, page);
        }
    }

    pub(crate) fn close_page(&mut self, screen: &Screen) {
        self.pages.take(screen);
    }

    pub(crate) fn with_page(&mut self, with: impl FnOnce(&mut dyn Page, &mut App)) {
        let shown = self.screen;
        if let Some(mut page) = self.pages.take(&shown) {
            with(page.as_mut(), self);
            if self.pages.get(&shown).is_none() {
                self.pages.put(&shown, page);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Twice(u8);

    impl Page for Twice {
        fn frame(&mut self, app: &mut App, _input: &Input) {
            self.0 += 1;
            if self.0 == 2 {
                app.screen = Screen::Map;
            }
        }
    }

    #[test]
    fn a_page_stays_for_its_screen_to_come_back_to() {
        let mut app = App::for_test();
        app.open_page(Screen::Wizard, Twice(0));
        app.page_frame(&Input::default());
        assert!(matches!(app.screen, Screen::Wizard));
        app.page_frame(&Input::default());
        assert!(matches!(app.screen, Screen::Map));
        app.screen = Screen::Wizard;
        app.page_frame(&Input::default());
        assert!(matches!(app.screen, Screen::Wizard));
        assert!(app.pages.get(&Screen::Wizard).is_some());
    }

    #[test]
    fn opening_a_screen_again_replaces_its_page() {
        let mut app = App::for_test();
        app.open_page(Screen::Wizard, Twice(1));
        app.open_page(Screen::Wizard, Twice(0));
        app.page_frame(&Input::default());
        assert!(matches!(app.screen, Screen::Wizard));
    }

    #[test]
    fn a_screen_without_a_page_goes_back_to_the_map() {
        let mut app = App::for_test();
        app.screen = Screen::HallOfFame;
        app.page_frame(&Input::default());
        assert!(matches!(app.screen, Screen::Map));
    }
}
