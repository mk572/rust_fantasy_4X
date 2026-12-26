//! The Hall of Fame, the original's `Hall_Of_Fame_Screen` (`SCORE.c`): the ten best finished games
//! with the wizard's name, race and score, kept between games in `saves/hall_of_fame.txt` (the
//! original keeps them in `MAGIC.SET`).

use f4x_core::rules::ScoreRules;
use std::path::Path;

use crate::font::{rgb, Ink, Style};
use crate::font_ramp;
use crate::gfx::{clear_background, draw_rectangle};
use crate::input::Input;
use crate::page::Page;
use crate::text::Args;
use macroquad::prelude::*;

use crate::frame::Layout;
use crate::view::{App, Screen};

pub(crate) const FILE: &str = "saves/hall_of_fame.txt";
pub(crate) const SCORES: usize = 10;
fn hof_style(font: usize) -> Style {
    Style::inked(font, Ink::Set(font_ramp::HOF_TITLE))
        .shadow()
        .edge(rgb(0x18, 0x24, 0x45))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Entry {
    pub name: String,
    pub race: String,
    pub score: i32,
}

pub(crate) fn load(path: &Path) -> Result<Vec<Entry>, String> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(format!("{}: {e}", path.display())),
    };
    let mut table: Vec<Entry> = text
        .lines()
        .filter_map(|line| {
            let mut parts = line.split('\t');
            let score = parts.next()?.trim().parse().ok()?;
            let name = parts.next()?.to_string();
            let race = parts.next().unwrap_or_default().to_string();
            Some(Entry { name, race, score })
        })
        .collect();
    table.sort_by_key(|e| std::cmp::Reverse(e.score));
    table.truncate(SCORES);
    Ok(table)
}

pub(crate) fn save(path: &Path, table: &[Entry]) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let text: String = table
        .iter()
        .map(|e| format!("{}\t{}\t{}\n", e.score, clean(&e.name), clean(&e.race)))
        .collect();
    std::fs::write(path, text)
}

fn clean(s: &str) -> String {
    s.replace(['\t', '\n'], " ")
}

pub(crate) fn insert(table: &mut Vec<Entry>, entry: Entry) -> Option<usize> {
    let at = table
        .iter()
        .position(|e| e.score < entry.score)
        .or((table.len() < SCORES).then_some(table.len()))?;
    table.insert(at, entry);
    table.truncate(SCORES);
    Some(at)
}

pub(crate) fn plural(
    names: &crate::names::Names,
    races: &f4x_def::rules::Registry<f4x_def::rules::RaceDef>,
    race: &str,
) -> String {
    races
        .defs()
        .iter()
        .find(|r| names.race(r.num) == race)
        .map_or_else(
            || race.to_string(),
            |r| names.race_plural(r.num).to_string(),
        )
}

pub(crate) fn percent(score: i32, rules: &ScoreRules) -> i64 {
    i64::from(score) * 100 / i64::from(rules.best_possible.max(1))
}

impl App {
    pub(crate) fn open_hall_of_fame(&mut self) {
        let table = load(&self.player_dir.join(FILE)).unwrap_or_else(|why| {
            let line = self.text_with("hall.read_failed", &Args::new().text("why", why));
            self.log.push(line);
            Vec::new()
        });
        self.open_page(Screen::HallOfFame, HallPage { table });
    }

    pub(crate) fn open_test_hall_of_fame(&mut self) {
        let races = self.game.content().rules.races.defs();
        let wizards = self.game.content().rules.wizards.defs();
        let table = (0..SCORES)
            .map(|i| Entry {
                name: self
                    .names
                    .wizard(wizards[i % wizards.len()].num)
                    .to_string(),
                race: self.names.race(races[i % races.len()].num).to_string(),
                score: 7400 - 640 * i as i32,
            })
            .collect();
        self.open_page(Screen::HallOfFame, HallPage { table });
    }
}

struct HallPage {
    table: Vec<Entry>,
}

impl Page for HallPage {
    fn frame(&mut self, app: &mut App, input: &Input) {
        clear_background(BLACK);
        let lay = Layout::new();
        let view = (lay.origin.x, lay.origin.y, lay.scale);
        if app.draw_pic(&lay, "halofam", 0, 0, 0.0, 0.0).is_none() {
            let r = lay.rect(crate::resolution::SCREEN);
            draw_rectangle(r.x, r.y, r.w, r.h, Color::new(0.1, 0.08, 0.06, 1.0));
        }
        let title = app.text("hall.title");
        app.draw_styled(view, &hof_style(5).center(), &title, 160.0, 7.0);
        let (x, mut y) = (72.0, 42.0);
        for (i, e) in self.table.iter().enumerate() {
            let rank = if i == 0 {
                app.text("hall.master")
            } else {
                app.text_with("hall.rank", &Args::new().count("n", i + 1))
            };
            app.draw_styled(view, &hof_style(2).right(), &rank, x, y);
            let who = app.text_with(
                "hall.of_the",
                &Args::new().text("name", &e.name).text(
                    "race",
                    plural(&app.names, &app.game.content().rules.races, &e.race),
                ),
            );
            app.draw_styled(view, &hof_style(2), &who, x + 9.0, y);
            app.draw_styled(
                view,
                &hof_style(2).right(),
                &e.score.to_string(),
                x + 170.0,
                y,
            );
            let share = format!(
                "({}%)",
                percent(e.score, &app.game.content().rules.config.score)
            );
            app.draw_styled(view, &hof_style(2).right(), &share, x + 198.0, y);
            y += 13.0;
        }
        if input.key_pressed(KeyCode::Escape)
            || input.key_pressed(KeyCode::Enter)
            || input.mouse_pressed(MouseButton::Left)
        {
            app.open_main_menu();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(name: &str, score: i32) -> Entry {
        Entry {
            name: name.into(),
            race: "Gnoll".into(),
            score,
        }
    }

    #[test]
    fn a_new_score_goes_above_the_lower_ones_and_a_tie_below() {
        let mut t = vec![e("a", 900), e("b", 500)];
        assert_eq!(insert(&mut t, e("c", 700)), Some(1));
        assert_eq!(insert(&mut t, e("d", 700)), Some(2));
        let names: Vec<_> = t.iter().map(|x| x.name.as_str()).collect();
        assert_eq!(names, ["a", "c", "d", "b"]);
    }

    #[test]
    fn the_table_keeps_ten_and_a_low_score_misses_a_full_one() {
        let mut t: Vec<Entry> = (1..=10).map(|i| e("x", i * 100)).collect();
        t.sort_by_key(|x| std::cmp::Reverse(x.score));
        assert_eq!(insert(&mut t, e("low", 50)), None);
        assert_eq!(insert(&mut t, e("top", 5000)), Some(0));
        assert_eq!(t.len(), SCORES);
        assert_eq!(t.last().map(|x| x.score), Some(200));
    }

    #[test]
    fn the_file_round_trips_and_a_damaged_line_is_skipped() -> f4x_def::testdir::TestResult {
        let dir = f4x_def::testdir::TestDir::new("hof");
        let path = dir.join("hall.txt");
        let table = vec![e("Merlin", 1200), e("Raven", 800)];
        save(&path, &table)?;
        let mut text = std::fs::read_to_string(&path)?;
        text.push_str("garbage\n");
        std::fs::write(&path, text)?;
        assert_eq!(load(&path)?, table);
        Ok(())
    }

    #[test]
    fn a_missing_file_is_an_empty_table_and_an_unreadable_one_is_an_error(
    ) -> f4x_def::testdir::TestResult {
        let dir = f4x_def::testdir::TestDir::new("hof-read");
        assert!(load(&dir.join("nothing.txt"))?.is_empty());
        std::fs::create_dir(dir.join("hall.txt"))?;
        let why = load(&dir.join("hall.txt")).err().ok_or("read a folder")?;
        assert!(why.contains("hall.txt"), "{why}");
        Ok(())
    }

    #[test]
    fn races_are_made_plural_for_the_table() {
        let races = &crate::test_app::shipped::content().rules.races;
        assert_eq!(
            plural(crate::test_app::shipped::names(), races, "Barbarian"),
            "Barbarians"
        );
        assert_eq!(
            plural(crate::test_app::shipped::names(), races, "High Elf"),
            "High Elves"
        );
        assert_eq!(
            plural(crate::test_app::shipped::names(), races, "Lizardman"),
            "Lizardmen"
        );
        assert_eq!(
            plural(crate::test_app::shipped::names(), races, "High Men"),
            "High Men"
        );
        assert_eq!(
            plural(crate::test_app::shipped::names(), races, "Unknown"),
            "Unknown"
        );
    }

    #[test]
    fn the_percentage_is_of_the_best_possible_score() {
        let rules = &crate::test_app::shipped::content().rules.config.score;
        assert_eq!(percent(rules.best_possible, rules), 100);
        assert_eq!(percent(0, rules), 0);
    }
}
