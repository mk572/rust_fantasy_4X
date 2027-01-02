//! The input of one frame, read from the window once at the top of the loop (`Input::read`) and
//! handed down to every screen and prompt that asks.

use std::collections::HashSet;

use macroquad::prelude::{KeyCode, MouseButton};

#[derive(Clone, Debug)]
pub(crate) struct Input {
    pub(crate) mouse: (f32, f32),
    pub(crate) wheel: (f32, f32),
    pub(crate) buttons_pressed: Vec<MouseButton>,
    pub(crate) buttons_down: Vec<MouseButton>,
    pub(crate) keys_pressed: HashSet<KeyCode>,
    pub(crate) keys_down: HashSet<KeyCode>,
    pub(crate) chars: Vec<char>,
    pub(crate) pasted: Option<String>,
}

/// Outside the window, where the pointer touches nothing and scrolls nothing.
const NOWHERE: (f32, f32) = (-1.0, -1.0);

/// Nobody at the mouse or the keys: what a screen under an open box is drawn with.
impl Default for Input {
    fn default() -> Self {
        Self {
            mouse: NOWHERE,
            wheel: (0.0, 0.0),
            buttons_pressed: Vec::new(),
            buttons_down: Vec::new(),
            keys_pressed: HashSet::new(),
            keys_down: HashSet::new(),
            chars: Vec::new(),
            pasted: None,
        }
    }
}

const BUTTONS: &[MouseButton] = &[MouseButton::Left, MouseButton::Right, MouseButton::Middle];

impl Input {
    pub(crate) fn read() -> Input {
        use macroquad::prelude as mq;
        let mut chars = Vec::new();
        while let Some(c) = mq::get_char_pressed() {
            chars.push(c);
        }
        let keys_pressed = mq::get_keys_pressed();
        let keys_down = mq::get_keys_down();
        let command = [
            mq::KeyCode::LeftControl,
            mq::KeyCode::RightControl,
            mq::KeyCode::LeftSuper,
            mq::KeyCode::RightSuper,
        ]
        .iter()
        .any(|k| keys_down.contains(k));
        let pasted = (command && keys_pressed.contains(&mq::KeyCode::V))
            .then(macroquad::miniquad::window::clipboard_get)
            .flatten();
        Input {
            mouse: mq::mouse_position(),
            wheel: crate::gfx::mouse_wheel(),
            buttons_pressed: BUTTONS
                .iter()
                .copied()
                .filter(|&b| mq::is_mouse_button_pressed(b))
                .collect(),
            buttons_down: BUTTONS
                .iter()
                .copied()
                .filter(|&b| mq::is_mouse_button_down(b))
                .collect(),
            keys_pressed,
            keys_down,
            chars,
            pasted,
        }
    }

    pub(crate) fn mouse_position(&self) -> (f32, f32) {
        self.mouse
    }

    pub(crate) fn mouse_wheel(&self) -> (f32, f32) {
        self.wheel
    }

    pub(crate) fn mouse_pressed(&self, button: MouseButton) -> bool {
        self.buttons_pressed.contains(&button)
    }

    pub(crate) fn mouse_down(&self, button: MouseButton) -> bool {
        self.buttons_down.contains(&button)
    }

    pub(crate) fn key_pressed(&self, key: KeyCode) -> bool {
        self.keys_pressed.contains(&key)
    }

    pub(crate) fn key_down(&self, key: KeyCode) -> bool {
        self.keys_down.contains(&key)
    }

    pub(crate) fn any_key_pressed(&self) -> bool {
        !self.keys_pressed.is_empty()
    }

    pub(crate) fn dismisses(&self) -> bool {
        self.mouse_pressed(MouseButton::Left)
            || self.mouse_pressed(MouseButton::Right)
            || self.key_pressed(KeyCode::Enter)
            || self.key_pressed(KeyCode::Escape)
            || self.key_pressed(KeyCode::Space)
    }

    pub(crate) fn typed(&self) -> impl Iterator<Item = char> + '_ {
        self.chars.iter().copied()
    }

    pub(crate) fn pasted(&self) -> Option<&str> {
        self.pasted.as_deref()
    }
}

#[cfg(test)]
impl Input {
    pub(crate) fn key(key: KeyCode) -> Input {
        Input {
            keys_pressed: [key].into(),
            keys_down: [key].into(),
            ..Input::default()
        }
    }

    pub(crate) fn wheel(by: f32, x: f32, y: f32) -> Input {
        Input {
            wheel: (0.0, by),
            mouse: (x, y),
            ..Input::default()
        }
    }

    pub(crate) fn click(button: MouseButton, x: f32, y: f32) -> Input {
        Input {
            mouse: (x, y),
            buttons_pressed: vec![button],
            buttons_down: vec![button],
            ..Input::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_notice_closes_on_a_click_or_one_of_its_keys_only() {
        for frame in [
            Input::click(MouseButton::Left, 5.0, 5.0),
            Input::click(MouseButton::Right, 5.0, 5.0),
            Input::key(KeyCode::Enter),
            Input::key(KeyCode::Escape),
            Input::key(KeyCode::Space),
        ] {
            assert!(frame.dismisses());
        }
        assert!(!Input::default().dismisses());
        assert!(!Input::key(KeyCode::A).dismisses());
        assert!(!Input::click(MouseButton::Middle, 5.0, 5.0).dismisses());
    }

    #[test]
    fn a_built_frame_answers_every_asker_the_same() {
        let input = Input {
            mouse: (3.0, 4.0),
            buttons_pressed: vec![MouseButton::Left],
            keys_pressed: [KeyCode::Escape].into(),
            chars: vec!['a', 'b'],
            ..Input::default()
        };
        assert_eq!(input.mouse_position(), (3.0, 4.0));
        assert!(input.mouse_pressed(MouseButton::Left) && !input.mouse_pressed(MouseButton::Right));
        assert!(input.key_pressed(KeyCode::Escape) && input.any_key_pressed());
        assert_eq!(input.typed().collect::<String>(), "ab");
    }

    #[test]
    fn the_default_frame_has_no_input() {
        let input = Input::default();
        assert!(!input.key_pressed(KeyCode::Enter) && input.typed().next().is_none());
        let (x, y) = input.mouse_position();
        assert!(x < 0.0 && y < 0.0, "the pointer is outside the window");
    }

    #[test]
    fn a_frame_with_no_key_has_no_key_pressed_and_one_with_a_key_has() {
        assert!(!Input::default().any_key_pressed());
        assert!(Input::key(KeyCode::A).any_key_pressed());
        assert!(
            !Input::default().key_pressed(KeyCode::A) && !Input::default().key_down(KeyCode::A)
        );
        assert!(
            Input::key(KeyCode::A).key_down(KeyCode::A)
                && !Input::key(KeyCode::A).key_pressed(KeyCode::B)
        );
    }
}
