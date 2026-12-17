//! The pictures of the neutral players (task 522, 523): a portrait, gem and hall picture for each
//! race, named by the race table (`race_art.ron`). The client carries the new art of the shipped
//! races (`assets/neutral/`, installed by `scripts/neutral_art.py`). The diplomacy screen shows the portrait; the gem and the hall
//! picture are the sizes of a wizard's `lilwiz` and `halofam` pictures.

use crate::gfx::{draw_texture_ex, Texture2D};
use macroquad::prelude::*;
use std::cell::RefCell;
use std::collections::HashMap;

use crate::frame::Layout;
use crate::view::App;

/// Which picture of a race. The hall picture is not drawn anywhere yet.
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    /// 109x109, for the diplomacy screen.
    Portrait,
    /// 41x43, for lists.
    Gem,
    /// 30x32, for the hall of fame.
    Hall,
}

/// The pictures the client carries, by the name the race table (`race_art.ron`) asks for them.
const CARRIED: &[(&str, &[u8])] = &[
    (
        "neutral/barbarian/portrait",
        include_bytes!("../assets/neutral/barbarian/portrait.png"),
    ),
    (
        "neutral/barbarian/gem",
        include_bytes!("../assets/neutral/barbarian/gem.png"),
    ),
    (
        "neutral/barbarian/hall",
        include_bytes!("../assets/neutral/barbarian/hall.png"),
    ),
    (
        "neutral/beastmen/portrait",
        include_bytes!("../assets/neutral/beastmen/portrait.png"),
    ),
    (
        "neutral/beastmen/gem",
        include_bytes!("../assets/neutral/beastmen/gem.png"),
    ),
    (
        "neutral/beastmen/hall",
        include_bytes!("../assets/neutral/beastmen/hall.png"),
    ),
    (
        "neutral/dark_elf/portrait",
        include_bytes!("../assets/neutral/dark_elf/portrait.png"),
    ),
    (
        "neutral/dark_elf/gem",
        include_bytes!("../assets/neutral/dark_elf/gem.png"),
    ),
    (
        "neutral/dark_elf/hall",
        include_bytes!("../assets/neutral/dark_elf/hall.png"),
    ),
    (
        "neutral/draconian/portrait",
        include_bytes!("../assets/neutral/draconian/portrait.png"),
    ),
    (
        "neutral/draconian/gem",
        include_bytes!("../assets/neutral/draconian/gem.png"),
    ),
    (
        "neutral/draconian/hall",
        include_bytes!("../assets/neutral/draconian/hall.png"),
    ),
    (
        "neutral/dwarven/portrait",
        include_bytes!("../assets/neutral/dwarven/portrait.png"),
    ),
    (
        "neutral/dwarven/gem",
        include_bytes!("../assets/neutral/dwarven/gem.png"),
    ),
    (
        "neutral/dwarven/hall",
        include_bytes!("../assets/neutral/dwarven/hall.png"),
    ),
    (
        "neutral/gnoll/portrait",
        include_bytes!("../assets/neutral/gnoll/portrait.png"),
    ),
    (
        "neutral/gnoll/gem",
        include_bytes!("../assets/neutral/gnoll/gem.png"),
    ),
    (
        "neutral/gnoll/hall",
        include_bytes!("../assets/neutral/gnoll/hall.png"),
    ),
    (
        "neutral/halfling/portrait",
        include_bytes!("../assets/neutral/halfling/portrait.png"),
    ),
    (
        "neutral/halfling/gem",
        include_bytes!("../assets/neutral/halfling/gem.png"),
    ),
    (
        "neutral/halfling/hall",
        include_bytes!("../assets/neutral/halfling/hall.png"),
    ),
    (
        "neutral/high_elf/portrait",
        include_bytes!("../assets/neutral/high_elf/portrait.png"),
    ),
    (
        "neutral/high_elf/gem",
        include_bytes!("../assets/neutral/high_elf/gem.png"),
    ),
    (
        "neutral/high_elf/hall",
        include_bytes!("../assets/neutral/high_elf/hall.png"),
    ),
    (
        "neutral/high_men/portrait",
        include_bytes!("../assets/neutral/high_men/portrait.png"),
    ),
    (
        "neutral/high_men/gem",
        include_bytes!("../assets/neutral/high_men/gem.png"),
    ),
    (
        "neutral/high_men/hall",
        include_bytes!("../assets/neutral/high_men/hall.png"),
    ),
    (
        "neutral/klackon/portrait",
        include_bytes!("../assets/neutral/klackon/portrait.png"),
    ),
    (
        "neutral/klackon/gem",
        include_bytes!("../assets/neutral/klackon/gem.png"),
    ),
    (
        "neutral/klackon/hall",
        include_bytes!("../assets/neutral/klackon/hall.png"),
    ),
    (
        "neutral/lizardman/portrait",
        include_bytes!("../assets/neutral/lizardman/portrait.png"),
    ),
    (
        "neutral/lizardman/gem",
        include_bytes!("../assets/neutral/lizardman/gem.png"),
    ),
    (
        "neutral/lizardman/hall",
        include_bytes!("../assets/neutral/lizardman/hall.png"),
    ),
    (
        "neutral/nomad/portrait",
        include_bytes!("../assets/neutral/nomad/portrait.png"),
    ),
    (
        "neutral/nomad/gem",
        include_bytes!("../assets/neutral/nomad/gem.png"),
    ),
    (
        "neutral/nomad/hall",
        include_bytes!("../assets/neutral/nomad/hall.png"),
    ),
    (
        "neutral/orc/portrait",
        include_bytes!("../assets/neutral/orc/portrait.png"),
    ),
    (
        "neutral/orc/gem",
        include_bytes!("../assets/neutral/orc/gem.png"),
    ),
    (
        "neutral/orc/hall",
        include_bytes!("../assets/neutral/orc/hall.png"),
    ),
    (
        "neutral/troll/portrait",
        include_bytes!("../assets/neutral/troll/portrait.png"),
    ),
    (
        "neutral/troll/gem",
        include_bytes!("../assets/neutral/troll/gem.png"),
    ),
    (
        "neutral/troll/hall",
        include_bytes!("../assets/neutral/troll/hall.png"),
    ),
    (
        "neutral/xuanyuan/portrait",
        include_bytes!("../assets/neutral/xuanyuan/portrait.png"),
    ),
    (
        "neutral/xuanyuan/gem",
        include_bytes!("../assets/neutral/xuanyuan/gem.png"),
    ),
    (
        "neutral/xuanyuan/hall",
        include_bytes!("../assets/neutral/xuanyuan/hall.png"),
    ),
    (
        "neutral/rakhshasa/portrait",
        include_bytes!("../assets/neutral/rakhshasa/portrait.png"),
    ),
    (
        "neutral/rakhshasa/gem",
        include_bytes!("../assets/neutral/rakhshasa/gem.png"),
    ),
    (
        "neutral/rakhshasa/hall",
        include_bytes!("../assets/neutral/rakhshasa/hall.png"),
    ),
    (
        "neutral/hawkmen/portrait",
        include_bytes!("../assets/neutral/hawkmen/portrait.png"),
    ),
    (
        "neutral/hawkmen/gem",
        include_bytes!("../assets/neutral/hawkmen/gem.png"),
    ),
    (
        "neutral/hawkmen/hall",
        include_bytes!("../assets/neutral/hawkmen/hall.png"),
    ),
    (
        "neutral/goblin/portrait",
        include_bytes!("../assets/neutral/goblin/portrait.png"),
    ),
    (
        "neutral/goblin/gem",
        include_bytes!("../assets/neutral/goblin/gem.png"),
    ),
    (
        "neutral/goblin/hall",
        include_bytes!("../assets/neutral/goblin/hall.png"),
    ),
];

fn carried(name: &str) -> Option<&'static [u8]> {
    CARRIED.iter().find(|(n, _)| *n == name).map(|(_, b)| *b)
}

thread_local! {
    static TEXTURES: RefCell<HashMap<&'static str, Texture2D>> = RefCell::new(HashMap::new());
}

/// A carried picture, made into a texture the first time.
fn texture(name: &str) -> Option<Texture2D> {
    TEXTURES.with(|cache| {
        let mut cache = cache.borrow_mut();
        if let Some(t) = cache.get(name) {
            return Some(t.clone());
        }
        let (name, bytes) = (CARRIED.iter().find(|(n, _)| *n == name)?.0, carried(name)?);
        let tex = Texture2D::from_file_with_format(bytes, Some(ImageFormat::Png));
        tex.set_filter(FilterMode::Nearest);
        cache.insert(name, tex.clone());
        Some(tex)
    })
}

impl App {
    /// Draw a race's neutral picture with its top left at (`x`, `y`) in the original's pixels.
    pub(crate) fn draw_neutral(
        &mut self,
        lay: &Layout,
        race: u16,
        kind: Kind,
        x: f32,
        y: f32,
    ) -> Option<Rect> {
        let row = self.art.race(race)?;
        let name = match kind {
            Kind::Portrait => &row.portrait,
            Kind::Gem => &row.gem,
            Kind::Hall => &row.hall,
        }
        .clone()?;
        // A picture of a mod's or the player's own folders first, then the client's.
        // A file's picture is enlarged to the art scale; a carried one is not.
        let (tex, size) = match self.art.file_picture(&name, 0) {
            Some(tex) => (tex.clone(), crate::resolution::logical_size(tex)),
            None => texture(&name).map(|tex| {
                let size = vec2(tex.width(), tex.height());
                (tex, size)
            })?,
        };
        let at = lay.point(x, y);
        let size = size * lay.scale;
        draw_texture_ex(
            &tex,
            at.x,
            at.y,
            WHITE,
            DrawTextureParams {
                dest_size: Some(size),
                ..Default::default()
            },
        );
        Some(Rect::new(at.x, at.y, size.x, size.y))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The size a PNG says in its header.
    fn size(png: &[u8]) -> (u32, u32) {
        let at = |i: usize| u32::from_be_bytes([png[i], png[i + 1], png[i + 2], png[i + 3]]);
        (at(16), at(20))
    }

    #[test]
    fn every_carried_picture_of_the_table_has_the_size_of_a_wizards() {
        let rules = &f4x_def::testdir::shipped().rules;
        let art = crate::test_app::shipped::race_art();
        for (_, race) in rules.races.iter() {
            let row = art
                .iter()
                .find(|r| r.num == race.num)
                .unwrap_or_else(|| panic!("no pictures for {}", race.id));
            for (name, want) in [
                (&row.portrait, (109, 109)),
                (&row.gem, (41, 43)),
                (&row.hall, (30, 32)),
            ] {
                let bytes = name
                    .as_deref()
                    .and_then(carried)
                    .unwrap_or_else(|| panic!("{}: {name:?} is not carried", race.id));
                assert_eq!(size(bytes), want, "{}", race.id);
            }
        }
    }
}
