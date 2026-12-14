//! The score screen shown when the game ends, the original's `End_Of_Game_Score`
//! (`SCORE.c`): the wizard's name, then a row of icons for each part of the score (a book for
//! each spell known, a townsfolk for every two thousand citizens, the banished wizards' portraits,
//! fame, time, the Spell of Mastery), the final score and a bar of `score / 40` up to 200. A click
//! or Esc goes on: the score is entered in the Hall of Fame and the table is shown.

use crate::font::{rgb, Style};
use crate::gfx::{clear_background, draw_rectangle, draw_rectangle_lines};
use crate::input::Input;
use crate::page::Page;
use crate::text::{Args, Texts};
use f4x_core::world::endgame::EndKind;
use macroquad::prelude::*;

use crate::frame::Layout;
use crate::hall_of_fame::{self, Entry};
use crate::view::{App, Screen, HUMAN};

/// The headline and the reason, for the human player's point of view.
pub fn headline(texts: &Texts, won: bool, kind: EndKind, winner: Args) -> (String, String) {
    let (title, reason) = match (won, kind) {
        (true, EndKind::SpellOfMastery) => ("end.victory", "end.won_mastery"),
        (true, EndKind::Conquest) => ("end.victory", "end.won_conquest"),
        (false, EndKind::SpellOfMastery) => ("end.defeat", "end.lost_mastery"),
        (false, EndKind::Conquest) => ("end.defeat", "end.lost_conquest"),
    };
    (texts.get(title, &Args::new()), texts.get(reason, &winner))
}

/// Where the left edge of the rows is.
/// The text of the score screen: set 4 with `Shadow_Down` and `Set_Outline_Color(250)`, an entry
/// of the hall of fame's palette.
fn score_style(font: usize) -> Style {
    Style::sh_set(font, 4).edge(rgb(0x18, 0x24, 0x45))
}

const X: f32 = 47.0;
/// The bar's width in pixels at most (`score / 40`).
const BAR_MAX: i32 = 200;

/// Width of the bar for a score.
pub(crate) fn bar_width(score: i32) -> i32 {
    (score / 40).clamp(0, BAR_MAX)
}

impl App {
    /// For the screenshot check: end the game as a win by the Spell of Mastery now.
    pub fn open_test_game_over(&mut self) {
        self.game.world_mut().complete_mastery(HUMAN);
        self.game.check_end();
    }
}

pub(crate) struct GameOverPage;

impl Page for GameOverPage {
    fn frame(&mut self, app: &mut App, input: &Input) {
        clear_background(BLACK);
        let Some(over) = app.game.game_over() else {
            app.screen = Screen::Map;
            return;
        };
        let lay = Layout::new();
        let view = (lay.origin.x, lay.origin.y, lay.scale);
        if app.draw_pic(&lay, "halofam", 0, 0, 0.0, 0.0).is_none() {
            let r = lay.rect(crate::resolution::SCREEN);
            draw_rectangle(r.x, r.y, r.w, r.h, Color::new(0.1, 0.08, 0.06, 1.0));
        }
        let wizard = app.game.wizard(HUMAN);
        let name = wizard.map_or_else(String::new, |w| w.name());
        let race = wizard.and_then(|w| w.capital_race());
        let race_icon = race
            .and_then(|r| app.art.race(r.num())?.score_icon)
            .unwrap_or(0);
        app.draw_styled(view, &score_style(3).center(), &name, 160.0, 3.0);
        let score = app.game.score(HUMAN, app.game.round());

        // One point for each spell known, a book each (fifty at most).
        app.draw_styled(
            view,
            &score_style(2),
            &app.text_with(
                "end.spells",
                &Args::new()
                    .count("n", score.spells)
                    .count("points", score.spells),
            ),
            X,
            15.0,
        );
        let (mut x, mut y) = (X, 25.0);
        for i in 0..score.spells.min(50) {
            app.draw_pic(&lay, "halofam", 30, 0, x, y);
            x += 8.0;
            if i == 24 {
                (x, y) = (X + 4.0, y + 3.0);
            }
        }
        // Half a point for each thousand citizens.
        app.draw_styled(
            view,
            &score_style(2),
            &app.text_with(
                "end.townsfolk",
                &Args::new()
                    .count("n", score.people)
                    .count("points", score.townsfolk),
            ),
            X,
            37.0,
        );
        let (mut x, mut y) = (X, 46.0);
        for i in 0..score.townsfolk.min(100) {
            app.draw_pic(&lay, "halofam", race_icon, 0, x, y);
            x += 9.0;
            if i > 0 && (i + 1) % 25 == 0 {
                x = if matches!((i + 1) / 25, 1 | 3) {
                    X + 4.0
                } else {
                    X
                };
                y += 5.0;
            }
        }
        // Fifty points for each wizard banished.
        let banished = app.game.banished_wizards(HUMAN);
        let count = banished.len();
        let args = Args::new()
            .count("n", count)
            .count("points", score.conquests);
        app.draw_styled(
            view,
            &score_style(2),
            &app.text_with("end.banished", &args),
            X,
            78.0,
        );
        for (i, id) in banished.iter().take(4).enumerate() {
            let slot = app.game.wizard(*id).map_or(0, |w| w.portrait());
            let hall = app.art.wizard(slot).hall;
            app.draw_pic(&lay, &hall, 0, 0, X + 35.0 * i as f32, 87.0);
        }
        // Fame, time and the Spell of Mastery.
        app.draw_pic(&lay, "halofam", 31, 0, X, 123.0);
        let fame = app.game.fame(HUMAN);
        app.draw_styled(
            view,
            &score_style(2),
            &app.text_with(
                "end.fame",
                &Args::new().count("n", fame).count("points", score.fame),
            ),
            X + 18.0,
            128.0,
        );
        app.draw_pic(&lay, "halofam", 29, 0, X, 142.0);
        let sign = if score.time >= 0 { "+" } else { "" };
        let time = app.text_with(
            "end.year",
            &Args::new()
                .count("year", over.turn / 12 + 1400)
                .text("points", format!("{sign}{}", score.time)),
        );
        app.draw_styled(view, &score_style(2), &time, X + 18.0, 147.0);
        app.draw_pic(&lay, "halofam", 32, 0, X, 161.0);
        app.draw_styled(
            view,
            &score_style(2),
            &app.text_with("end.mastery", &Args::new().count("points", score.mastery)),
            X + 18.0,
            166.0,
        );
        let total = score.total();
        app.draw_styled(
            view,
            &score_style(2),
            &app.text_with("end.final_score", &Args::new().count("n", total)),
            X,
            180.0,
        );
        // The bar: a frame, and green for each forty points.
        let frame = lay.rect((47.0, 189.0, 205.0, 9.0));
        draw_rectangle_lines(
            frame.x,
            frame.y,
            frame.w,
            frame.h,
            1.0,
            Color::new(0.5, 0.4, 0.3, 1.0),
        );
        let fill = lay.rect((49.0, 191.0, bar_width(total) as f32 + 1.0, 5.0));
        draw_rectangle(
            fill.x,
            fill.y,
            fill.w,
            fill.h,
            Color::new(0.3, 0.75, 0.2, 1.0),
        );

        let leave = input.key_pressed(KeyCode::Escape)
            || input.key_pressed(KeyCode::Enter)
            || input.mouse_pressed(MouseButton::Left);
        if leave {
            // The score goes in the table once, then the table is shown.
            let race = race.map_or_else(String::new, |r| {
                app.names
                    .race(app.game.content().rules.races.get(r).num)
                    .to_string()
            });
            let entry = Entry {
                name,
                race,
                score: total,
            };
            let table = app.player_dir.join(hall_of_fame::FILE);
            app.keep_score(&table, entry);
            // The log keeps who won and how.
            let winner = app.wizard_arg(Args::new(), "winner", over.winner);
            let (title, reason) = headline(app.texts(), over.winner == HUMAN, over.kind, winner);
            app.log.push(app.text_with(
                "end.log",
                &Args::new().text("title", title).text("reason", reason),
            ));
            app.game_over_seen = true;
            app.open_hall_of_fame();
        }
    }
}

impl App {
    /// Put the score in the table kept at `path`; a table that cannot be written is told in the
    /// log (the score is then lost, which the player should know).
    fn keep_score(&mut self, path: &std::path::Path, entry: Entry) {
        // A game that used the cheat mode never enters the table (the log is saved with the game).
        if self.game.cheated() {
            let line = self.text("end.hall_cheated");
            self.log.push(line);
            return;
        }
        // A table that cannot be read is not taken for empty: the score would be written over it.
        let mut table = match hall_of_fame::load(path) {
            Ok(table) => table,
            Err(why) => {
                let line = self.text_with("end.hall_read_failed", &Args::new().text("why", why));
                self.log.push(line);
                return;
            }
        };
        if hall_of_fame::insert(&mut table, entry).is_none() {
            return;
        }
        if let Err(e) = hall_of_fame::save(path, &table) {
            let line = self.text_with(
                "end.hall_save_failed",
                &Args::new().text("why", e.to_string()),
            );
            self.log.push(line);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(unix)]
    fn a_hall_of_fame_that_cannot_be_written_is_told_in_the_log(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let dir = std::env::temp_dir().join(format!("f4x-hall-{}", std::process::id()));
        std::fs::create_dir_all(&dir)?;
        // A read-only folder: the table is not there (an empty one), and the write cannot
        // succeed.
        let blocker = dir.join("saves");
        std::fs::create_dir(&blocker)?;
        std::fs::set_permissions(
            &blocker,
            std::os::unix::fs::PermissionsExt::from_mode(0o555),
        )?;
        let mut app = App::for_test();
        let entry = Entry {
            name: "Merlin".into(),
            race: "High Men".into(),
            score: 100,
        };
        app.keep_score(&blocker.join("hall_of_fame.txt"), entry.clone());
        let line = app.log.last().ok_or("nothing was logged")?.clone();
        assert!(
            line.starts_with("The Hall of Fame could not be saved"),
            "{line}"
        );
        std::fs::set_permissions(
            &blocker,
            std::os::unix::fs::PermissionsExt::from_mode(0o755),
        )?;
        // A table that can be written says nothing.
        let ok = dir.join("ok").join("hall_of_fame.txt");
        let before = app.log.len();
        app.keep_score(&ok, entry);
        assert_eq!(app.log.len(), before);
        assert_eq!(hall_of_fame::load(&ok)?.len(), 1);
        std::fs::remove_dir_all(&dir)?;
        Ok(())
    }

    #[test]
    fn a_game_that_used_the_cheat_mode_does_not_enter_the_hall_of_fame(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let dir = std::env::temp_dir().join(format!("f4x-hall-cheat-{}", std::process::id()));
        std::fs::create_dir_all(&dir)?;
        let path = dir.join("hall_of_fame.txt");
        let mut app = App::for_test();
        app.game.record_override("mode override");
        let entry = Entry {
            name: "Merlin".into(),
            race: "High Men".into(),
            score: 100,
        };
        app.keep_score(&path, entry);
        let line = app.log.last().ok_or("nothing was logged")?.clone();
        assert!(line.contains("cheat mode"), "{line}");
        assert!(!path.exists(), "the table was written");
        std::fs::remove_dir_all(&dir)?;
        Ok(())
    }

    #[test]
    fn a_hall_of_fame_that_cannot_be_read_is_not_written_over(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let dir = std::env::temp_dir().join(format!("f4x-hall-read-{}", std::process::id()));
        std::fs::create_dir_all(&dir)?;
        // A folder where the file should be: it is there, and it cannot be read.
        let path = dir.join("hall_of_fame.txt");
        std::fs::create_dir(&path)?;
        let mut app = App::for_test();
        let entry = Entry {
            name: "Merlin".into(),
            race: "High Men".into(),
            score: 100,
        };
        app.keep_score(&path, entry);
        let line = app.log.last().ok_or("nothing was logged")?.clone();
        assert!(
            line.starts_with("The Hall of Fame could not be read"),
            "{line}"
        );
        assert!(path.is_dir(), "the table was written over");
        std::fs::remove_dir_all(&dir)?;
        Ok(())
    }

    #[test]
    fn the_bar_grows_a_pixel_for_forty_points_up_to_two_hundred() {
        assert_eq!(bar_width(-50), 0);
        assert_eq!(bar_width(400), 10);
        assert_eq!(bar_width(20000), 200);
    }

    #[test]
    fn the_headline_says_who_won_and_how() {
        let texts = crate::test_app::shipped::texts();
        let rival = || Args::new().text("winner", "Rival");
        let (t, r) = headline(texts, true, EndKind::SpellOfMastery, rival());
        assert_eq!(t, "Victory!");
        assert!(r.contains("Spell of Mastery"));
        let (t, r) = headline(texts, false, EndKind::Conquest, rival());
        assert_eq!(t, "Defeat");
        assert!(r.contains("Rival"));
    }
}
