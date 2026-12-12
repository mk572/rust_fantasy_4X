//! The Load and Save boxes of the Custom screen's Version tab: the player's own setting sets in
//! `settings/sets/` (`f4x_def::settings::set`). The screen applies what a box answers.

use std::path::{Path, PathBuf};

use crate::font::{rgb, Ink};
use crate::font_ramp;
use crate::frame::{Align, Layout};
use crate::gfx::{draw_rectangle, screen_width};
use crate::input::Input;
use crate::text::Args;
use crate::ui;
use crate::view::App;
use f4x_core::world::setting::set::SettingSet;
use macroquad::prelude::*;

/// The longest name of a set.
const NAME_LENGTH: usize = 28;
/// The files in view at once.
const VISIBLE: usize = 8;

/// What a box wants after a frame.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Answer {
    Open,
    Closed,
    /// The player picked this set.
    Loaded(SettingSet),
    /// Save the settings under this name.
    Save(String),
}

pub(crate) enum SetBox {
    Load {
        files: Vec<PathBuf>,
        top: usize,
        /// Why the file picked last could not be read.
        problem: Option<String>,
    },
    Save {
        name: String,
        /// The name whose file the player was told about: OK again replaces it.
        replace: Option<String>,
        problem: Option<String>,
    },
}

impl SetBox {
    pub(crate) fn load(dir: &Path) -> Self {
        SetBox::Load {
            files: SettingSet::files(dir),
            top: 0,
            problem: None,
        }
    }

    pub(crate) fn save() -> Self {
        SetBox::Save {
            name: String::new(),
            replace: None,
            problem: None,
        }
    }

    /// What the screen could not do with the answer.
    pub(crate) fn failed(&mut self, why: String) {
        match self {
            SetBox::Load { problem, .. } | SetBox::Save { problem, .. } => *problem = Some(why),
        }
    }

    /// Pick the file at `path`: its set, or why it cannot be read.
    fn pick(&mut self, path: &Path) -> Answer {
        match SettingSet::load(path) {
            Ok(set) => Answer::Loaded(set),
            Err(why) => {
                self.failed(why);
                Answer::Open
            }
        }
    }

    /// The characters typed this frame go on the name; Backspace takes one off.
    fn type_name(&mut self, input: &Input) {
        let SetBox::Save { name, .. } = self else {
            return;
        };
        for c in input.typed() {
            if !c.is_control() && name.chars().count() < NAME_LENGTH {
                name.push(c);
            }
        }
        if input.key_pressed(KeyCode::Backspace) {
            name.pop();
        }
    }

    /// OK of the Save box: a name is needed, and a file that is there is replaced only after
    /// a second OK.
    fn confirm(&mut self, dir: &Path) -> Answer {
        let SetBox::Save { name, replace, .. } = self else {
            return Answer::Open;
        };
        let wanted = name.trim().to_string();
        if wanted.is_empty() {
            return Answer::Open;
        }
        if SettingSet::path(dir, &wanted).exists() && replace.as_ref() != Some(&wanted) {
            *replace = Some(wanted);
            return Answer::Open;
        }
        Answer::Save(wanted)
    }

    /// Draw the box over the screen and take the input.
    pub(crate) fn frame(
        &mut self,
        app: &mut App,
        lay: &Layout,
        dir: &Path,
        input: &Input,
    ) -> Answer {
        const HEIGHT: f32 = 150.0;
        let bw = app
            .art_picture("resource", 0, 0)
            .map_or(186.0, |t| crate::resolution::logical_w(&t));
        let screen = lay.rect((0.0, 0.0, 3.0 * bw, crate::resolution::DESIGN_H));
        draw_rectangle(
            0.0,
            0.0,
            screen.x * 2.0 + screen.w,
            screen.y * 2.0 + screen.h,
            Color::new(0.0, 0.0, 0.0, 0.55),
        );
        // In the middle of the window.
        let x = ((screen_width() / 2.0 - lay.origin.x) / lay.scale - bw / 2.0).floor();
        let y = ((crate::resolution::DESIGN_H - HEIGHT) / 2.0).floor();
        let view = (lay.origin.x, lay.origin.y, lay.scale);
        app.draw_stone_box(lay, x, y, HEIGHT);
        let gold = Ink::Set(font_ramp::NOTIFY_TEXT);
        let light = Ink::Set(font_ramp::DIALOG_TEXT);
        let middle = x + bw / 2.0;
        let title = app.text(match self {
            SetBox::Load { .. } => "custom.load_title",
            SetBox::Save { .. } => "custom.save_title",
        });
        app.stone_text(view, 4, gold, &title, middle, y + 6.0, Align::Center);
        let mut picked = None;
        let message = match self {
            SetBox::Load {
                files,
                top,
                problem,
            } => {
                let last = files.len().saturating_sub(VISIBLE);
                let wheel = input.mouse_wheel().1;
                if wheel > 0.0 || input.key_pressed(KeyCode::Up) {
                    *top = top.saturating_sub(1);
                }
                if wheel < 0.0 || input.key_pressed(KeyCode::Down) {
                    *top = (*top + 1).min(last);
                }
                for (n, path) in files.iter().skip(*top).take(VISIBLE).enumerate() {
                    let iy = y + 22.0 + n as f32 * 10.0;
                    let r = lay.rect((x + 8.0, iy - 1.0, bw - 16.0, 10.0));
                    let state = ui::hit(r, true, input);
                    if state.hovered() {
                        draw_rectangle(r.x, r.y, r.w, r.h, Color::new(0.5, 0.38, 0.26, 1.0));
                    }
                    let name = path
                        .file_stem()
                        .map(|s| s.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    app.stone_text(view, 1, light, &name, x + 12.0, iy, Align::Left);
                    if state.clicked() {
                        picked = Some(path.clone());
                    }
                }
                problem.clone().or_else(|| {
                    files.is_empty().then(|| {
                        let args = Args::new().text("folder", dir.display().to_string());
                        app.text_with("custom.load_none", &args)
                    })
                })
            }
            SetBox::Save {
                name,
                replace,
                problem,
            } => {
                let label = app.text("custom.save_name");
                app.stone_text(view, 1, gold, &label, x + 12.0, y + 28.0, Align::Left);
                let r = lay.rect((x + 10.0, y + 39.0, bw - 20.0, 12.0));
                draw_rectangle(r.x, r.y, r.w, r.h, Color::new(0.16, 0.11, 0.09, 1.0));
                let typed = format!("{name}_");
                app.stone_text(view, 1, light, &typed, x + 13.0, y + 41.0, Align::Left);
                problem.clone().or_else(|| {
                    (replace.as_deref() == Some(name.trim()))
                        .then(|| app.text("custom.save_replace"))
                })
            }
        };
        if let Some(message) = message {
            let lines = app.bm_wrap(1, &message, bw - 24.0);
            for (n, line) in lines.iter().take(3).enumerate() {
                let ly = y + HEIGHT - 54.0 + 8.0 * n as f32;
                let ink = Ink::Flat(rgb(255, 150, 120));
                app.stone_text(view, 1, ink, line, middle, ly, Align::Center);
            }
        }
        let button_y = y + HEIGHT - 24.0;
        let saving = matches!(self, SetBox::Save { .. });
        let cancel_label = app.text("ui.cancel");
        let cancel_x = if saving { x + 20.0 } else { middle - 30.0 };
        let cancel = app.red_button_sized(lay, &cancel_label, cancel_x, button_y, 60.0, input);
        let ok = saving && {
            let label = app.text("ui.ok");
            app.red_button_sized(lay, &label, x + bw - 80.0, button_y, 60.0, input)
        };
        if cancel || input.key_pressed(KeyCode::Escape) {
            return Answer::Closed;
        }
        self.type_name(input);
        if let Some(path) = picked {
            return self.pick(&path);
        }
        if ok || (saving && input.key_pressed(KeyCode::Enter)) {
            return self.confirm(dir);
        }
        Answer::Open
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use f4x_def::testdir::TestDir;

    fn typed(text: &str) -> Input {
        Input {
            chars: text.chars().collect(),
            ..Input::default()
        }
    }

    #[test]
    fn a_name_is_typed_up_to_its_length_and_ok_wants_one() {
        let dir = TestDir::new("set-box-name");
        let mut b = SetBox::save();
        b.type_name(&typed("   "));
        assert_eq!(b.confirm(&dir), Answer::Open, "a blank name");
        b.type_name(&typed("Mine\u{7}"));
        b.type_name(&Input::key(KeyCode::Backspace));
        assert_eq!(b.confirm(&dir), Answer::Save("Min".into()));
        b.type_name(&typed(&"x".repeat(60)));
        let SetBox::Save { name, .. } = &b else {
            panic!("a save box")
        };
        assert_eq!(name.chars().count(), NAME_LENGTH);
    }

    #[test]
    fn a_file_that_is_there_is_replaced_only_after_a_second_ok() -> std::io::Result<()> {
        let dir = TestDir::new("set-box-replace");
        std::fs::write(dir.join("mine.ron"), "()")?;
        let mut b = SetBox::save();
        b.type_name(&typed("Mine"));
        assert_eq!(b.confirm(&dir), Answer::Open);
        assert_eq!(b.confirm(&dir), Answer::Save("Mine".into()));
        Ok(())
    }

    #[test]
    fn picking_a_bad_file_says_why_and_a_good_one_is_loaded() -> std::io::Result<()> {
        let dir = TestDir::new("set-box-load");
        std::fs::write(dir.join("bad.ron"), "(changes: {\"no_such\": 1})")?;
        std::fs::write(dir.join("good.ron"), "(changes: {\"max_tile\": 12})")?;
        let mut b = SetBox::load(&dir);
        assert_eq!(b.pick(&dir.join("bad.ron")), Answer::Open);
        let SetBox::Load { files, problem, .. } = &b else {
            panic!("a load box")
        };
        assert_eq!(files.len(), 2);
        assert!(problem.as_ref().is_some_and(|p| p.contains("no_such")));
        let Answer::Loaded(set) = b.pick(&dir.join("good.ron")) else {
            panic!("not loaded")
        };
        assert_eq!(set.name, "good");
        Ok(())
    }
}
