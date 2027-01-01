//! Pictures; all optional: a missing file draws a flat placeholder.

use crate::icon_art::IconArt;
use crate::race_art::RaceArt;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::gfx::BmFont;
use crate::gfx::Texture2D;
use crate::spell_art::{Role, SpellArt};
use crate::unit_art::UnitArt;
use crate::wizard_art::{WizardArt, WizardPictures};
use macroquad::prelude::*;
use macroquad_bitmap_font_engine::{self as bm, FontData};

pub const TILE_W: f32 = 20.0;
pub const TILE_H: f32 = 18.0;

pub mod terrain_type {
    pub const MYRROR_OFFSET: usize = 762;
}

#[derive(Default)]
pub struct MinimapColours {
    terrain: Vec<Color>,
    banners: Vec<Color>,
    neutral: Option<Color>,
    box_: Option<Color>,
    mark: Option<Color>,
    named: HashMap<String, Color>,
}

impl MinimapColours {
    fn parse(text: &str) -> Self {
        let mut c = Self::default();
        for line in text.lines() {
            let f: Vec<&str> = line.split('\t').collect();
            let (Some(&kind), Some(rgb)) = (f.first(), f.get(2..5)) else {
                continue;
            };
            let Ok([r, g, b]) = rgb
                .iter()
                .map(|v| v.parse::<f32>())
                .collect::<Result<Vec<_>, _>>()
                .map(|v| [v[0], v[1], v[2]])
            else {
                continue;
            };
            let alpha = f
                .get(5)
                .and_then(|a| a.parse::<f32>().ok())
                .unwrap_or(255.0);
            let colour = Color::new(r / 255.0, g / 255.0, b / 255.0, alpha / 255.0);
            match kind {
                "terrain" => c.terrain.push(colour),
                "banner" => c.banners.push(colour),
                "neutral" => c.neutral = Some(colour),
                "box" => c.box_ = Some(colour),
                "mark" => c.mark = Some(colour),
                other => {
                    c.named.insert(other.to_string(), colour);
                }
            }
        }
        c
    }

    pub fn terrain(&self, terrain_type: usize) -> Color {
        self.terrain.get(terrain_type).copied().unwrap_or(BLACK)
    }

    pub fn city(&self, banner: u8) -> Color {
        self.banners
            .get(usize::from(banner))
            .copied()
            .or(self.neutral)
            .unwrap_or(WHITE)
    }

    pub fn window_box(&self) -> Color {
        self.box_.unwrap_or(MAGENTA)
    }

    pub fn mark(&self) -> Color {
        self.mark.unwrap_or(WHITE)
    }

    pub fn named(&self, kind: &str, fallback: Color) -> Color {
        self.named.get(kind).copied().unwrap_or(fallback)
    }
}

const FONTS: &[(&str, &[u8])] = &[
    (
        include_str!("../assets/fonts/style0.fnt"),
        include_bytes!("../assets/fonts/style0.png"),
    ),
    (
        include_str!("../assets/fonts/style1.fnt"),
        include_bytes!("../assets/fonts/style1.png"),
    ),
    (
        include_str!("../assets/fonts/style2.fnt"),
        include_bytes!("../assets/fonts/style2.png"),
    ),
    (
        include_str!("../assets/fonts/style3.fnt"),
        include_bytes!("../assets/fonts/style3.png"),
    ),
    (
        include_str!("../assets/fonts/style4.fnt"),
        include_bytes!("../assets/fonts/style4.png"),
    ),
    (
        include_str!("../assets/fonts/style5.fnt"),
        include_bytes!("../assets/fonts/style5.png"),
    ),
    (
        include_str!("../assets/fonts/style6.fnt"),
        include_bytes!("../assets/fonts/style6.png"),
    ),
    (
        include_str!("../assets/fonts/style7.fnt"),
        include_bytes!("../assets/fonts/style7.png"),
    ),
];

/// A font whose files are built into the program.
#[expect(clippy::expect_used, reason = "the font files are built in")]
pub(crate) fn built_in_font(fnt: &str, png: &[u8]) -> BmFont {
    BmFont::from_bytes(fnt, png).expect("a built-in font loads")
}

pub(crate) fn load_font(style: usize) -> BmFont {
    let (fnt, png) = FONTS[style];
    built_in_font(fnt, png)
}

const SYMBOL_FONT: (&str, &[u8]) = (
    include_str!("../assets/fonts/symbols.fnt"),
    include_bytes!("../assets/fonts/symbols.png"),
);

pub(crate) fn load_symbol_font() -> BmFont {
    built_in_font(SYMBOL_FONT.0, SYMBOL_FONT.1)
}

pub(crate) fn symbol_runs(text: &str) -> Vec<(bool, &str)> {
    let mut runs = Vec::new();
    let mut start = 0;
    let mut kind = None;
    for (at, c) in text.char_indices() {
        let symbol = f4x_lang::symbol::is_symbol(c);
        if kind.is_some_and(|k| k != symbol) {
            runs.push((kind == Some(true), &text[start..at]));
            start = at;
        }
        kind = Some(symbol);
    }
    if let Some(k) = kind {
        runs.push((k, &text[start..]));
    }
    runs
}

pub type FigureKey = (usize, u8, u8, u8);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FigureEffect {
    Asleep,
    Warped,
    Revealed,
}

pub struct Art {
    dir: PathBuf,
    mods: Vec<PathBuf>,
    font_data: Vec<FontData>,
    symbol_data: FontData,
    type_tiles: Vec<usize>,
    type_dirs: Vec<String>,
    textures: HashMap<PathBuf, Option<Texture2D>>,
    placed: HashMap<String, HashMap<usize, String>>,
    autotile: Vec<Vec<usize>>,
    type_anim: Vec<bool>,
    minimap: MinimapColours,
    banners: Vec<[Color; 5]>,
    river_overlays: HashMap<usize, Option<Texture2D>>,
    city_bases: HashMap<u8, Option<Texture2D>>,
    figures: HashMap<FigureKey, Option<Texture2D>>,
    unit_pictures: HashMap<(usize, u8), Option<Texture2D>>,
    masked: HashMap<(String, usize, usize, usize, usize), Option<Texture2D>>,
    pixels: HashMap<(String, usize, usize), Option<Image>>,
    gems: HashMap<(u8, u8), Option<Texture2D>>,
    glows: HashMap<(FigureKey, usize, usize), Option<Texture2D>>,
    unit_glows: HashMap<(usize, u8, usize, usize), Option<Texture2D>>,
    spells: SpellArt,
    units: Vec<UnitArt>,
    unit_rows: HashMap<u16, usize>,
    races: Vec<RaceArt>,
    wizards: Vec<WizardArt>,
    icons: IconArt,
}

pub const BANNER_NAMES: &[&str] = &[
    "blue",
    "green",
    "purple",
    "red",
    "yellow",
    "pink",
    "brown",
    "turquoise",
    "dark_blue",
    "orange",
    "neutral",
];

/// The part of a picture that is not clear, in the pixels of the original; all of an empty one.
pub(crate) fn drawn_part(image: &Image) -> Rect {
    let (w, h) = (usize::from(image.width), usize::from(image.height));
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
    for y in 0..h {
        for x in 0..w {
            if image.bytes[(y * w + x) * 4 + 3] > 0 {
                x0 = x0.min(x);
                y0 = y0.min(y);
                x1 = x1.max(x + 1);
                y1 = y1.max(y + 1);
            }
        }
    }
    if x1 <= x0 {
        (x0, y0, x1, y1) = (0, 0, w, h);
    }
    let scale = f32::from(crate::resolution::art_scale());
    Rect::new(
        x0 as f32 / scale,
        y0 as f32 / scale,
        (x1 - x0) as f32 / scale,
        (y1 - y0) as f32 / scale,
    )
}

pub fn background_entry(banner: u8) -> usize {
    match banner {
        0..=4 => 14 + usize::from(banner),
        5..=9 => 95 + usize::from(banner),
        _ => 19,
    }
}

fn table(path: &Path) -> String {
    match read_table(path) {
        Ok(text) => text,
        Err(why) => {
            eprintln!("{why}");
            String::new()
        }
    }
}

fn read_table(path: &Path) -> Result<String, String> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

fn say_bad_lines(path: &Path, lines: &[usize]) {
    for n in lines {
        eprintln!("{}:{n}: line not understood, skipped", path.display());
    }
}

fn parse_autotile(text: &str) -> (Vec<Vec<usize>>, Vec<usize>) {
    let mut autotile = vec![vec![0usize; 256]; 5];
    let mut bad = Vec::new();
    for (n, line) in text.lines().enumerate() {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let mut f = line.split('\t').map(|v| v.trim().parse::<usize>().ok());
        match (f.next(), f.next(), f.next()) {
            (Some(Some(table)), Some(Some(mask)), Some(Some(t))) if table < 5 && mask < 256 => {
                autotile[table][mask] = t;
            }
            _ => bad.push(n + 1),
        }
    }
    (autotile, bad)
}

fn parse_banners(text: &str) -> (Vec<[Color; 5]>, Vec<usize>) {
    let mut banners = Vec::new();
    let mut bad = Vec::new();
    for (n, line) in text.lines().enumerate() {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let shades: Vec<Color> = line
            .split('\t')
            .skip(2)
            .filter_map(|c| {
                let v: Vec<f32> = c.split(',').filter_map(|n| n.parse().ok()).collect();
                (v.len() == 3).then(|| Color::new(v[0] / 255.0, v[1] / 255.0, v[2] / 255.0, 1.0))
            })
            .collect();
        match <[Color; 5]>::try_from(shades) {
            Ok(five) => banners.push(five),
            Err(_) => bad.push(n + 1),
        }
    }
    (banners, bad)
}

impl Art {
    #[expect(clippy::expect_used, reason = "the font files are built in")]
    pub fn load(
        dir: PathBuf,
        spells: SpellArt,
        units: Vec<UnitArt>,
        wizards: Vec<WizardArt>,
        icons: IconArt,
        races: Vec<RaceArt>,
    ) -> Self {
        let types = table(&dir.join("map/tiles/types.tsv"));
        let type_tiles = types
            .lines()
            .filter_map(|l| l.split('\t').nth(1)?.parse().ok())
            .collect();
        let type_dirs = types
            .lines()
            .map(|l| l.split('\t').nth(3).unwrap_or("other").trim().to_string())
            .collect();
        let type_anim = types
            .lines()
            .map(|l| l.split('\t').nth(2).is_some_and(|v| v.trim() == "1"))
            .collect();
        let autotile_file = dir.join("map/tiles/autotile.tsv");
        let (autotile, bad) = parse_autotile(&table(&autotile_file));
        say_bad_lines(&autotile_file, &bad);
        let banners_file = dir.join("map/banners.tsv");
        let (banners, bad) = parse_banners(&table(&banners_file));
        say_bad_lines(&banners_file, &bad);
        let minimap = MinimapColours::parse(&table(&dir.join("map/tiles/minimap.tsv")));
        let placed = parse_placed(&table(&dir.with_file_name("index.tsv")));
        Self {
            dir,
            mods: Vec::new(),
            placed,
            font_data: FONTS
                .iter()
                .map(|(fnt, _)| FontData::parse(fnt).expect("an embedded font parses"))
                .collect(),
            symbol_data: FontData::parse(SYMBOL_FONT.0).expect("the embedded symbol font parses"),
            type_tiles,
            type_dirs,
            textures: HashMap::new(),
            autotile,
            type_anim,
            minimap,
            banners,
            river_overlays: HashMap::new(),
            city_bases: HashMap::new(),
            figures: HashMap::new(),
            glows: HashMap::new(),
            unit_glows: HashMap::new(),
            unit_pictures: HashMap::new(),
            masked: HashMap::new(),
            pixels: HashMap::new(),
            gems: HashMap::new(),
            spells,
            unit_rows: units
                .iter()
                .enumerate()
                .map(|(row, u)| (u.num, row))
                .collect(),
            units,
            wizards,
            icons,
            races,
        }
    }

    pub fn race(&self, num: u16) -> Option<&RaceArt> {
        self.races.iter().find(|r| r.num == num)
    }

    pub fn icons(&self) -> &IconArt {
        &self.icons
    }

    pub fn summon_figure(&self, unit: u16) -> Option<usize> {
        self.units.get(self.unit_row(unit)?)?.summon
    }

    pub fn dir(&self) -> &std::path::Path {
        &self.dir
    }

    pub fn with_mods(mut self, mods: Vec<PathBuf>) -> Self {
        self.mods = mods;
        self
    }

    pub fn ability_picture(&mut self, num: u16) -> Option<&Texture2D> {
        let (file, at) = self.icons.ability(num)?;
        let path = PathBuf::from(format!("../{file}_{at:02}.png"));
        self.texture(path)
    }

    pub fn has_wizard(&self, slot: u8) -> bool {
        self.wizards.iter().any(|w| w.num == u16::from(slot))
    }

    pub fn wizard(&self, slot: u8) -> WizardPictures {
        self.wizards
            .iter()
            .find(|w| w.num == u16::from(slot))
            .map_or_else(WizardPictures::default, |w| w.pictures.clone())
    }

    pub fn item_file(&self, item: &f4x_core::item::Item) -> String {
        let own = item.prefab.and_then(|id| self.icons.item(id.num()));
        own.or_else(|| self.icons.item_picture(item.icon))
            .unwrap_or_default()
            .to_string()
    }

    pub fn item_type_file(&self, num: u16) -> String {
        self.icons.item_picture(num).unwrap_or_default().to_string()
    }

    pub fn battle_info_file(&self, key: &str) -> Option<String> {
        self.icons.battle_info(key).map(str::to_string)
    }

    pub fn unit_row(&self, unit: u16) -> Option<usize> {
        self.unit_rows.get(&unit).copied()
    }

    pub fn unit_file(&self, row: usize) -> Option<&str> {
        self.units.get(row)?.picture.as_deref()
    }

    pub fn portrait_file(&self, row: usize) -> Option<&str> {
        self.units.get(row)?.portrait.as_deref()
    }

    pub fn hero_portrait(&self, unit: u16) -> Option<usize> {
        self.unit_row(unit)
            .filter(|&row| self.portrait_file(row).is_some())
    }

    pub fn building_file(&self, num: u16) -> Option<&str> {
        self.icons.buildings.get(&num).map(String::as_str)
    }

    pub fn file_picture(&mut self, file: &str, at: usize) -> Option<&Texture2D> {
        self.texture(PathBuf::from(format!("../{file}_{at:02}.png")))
    }

    pub fn has_file_in(&self, mods: &[PathBuf], file: &str) -> bool {
        let path = PathBuf::from(format!("../{file}_00.png"));
        read_image_at_one_scale_in(mods, &self.dir, &path).is_some()
    }

    pub fn spells(&self) -> &SpellArt {
        &self.spells
    }

    pub fn line_picture(&self, key: &str) -> Option<(String, usize)> {
        let (file, at) = self.icons.line(key)?;
        Some((file.to_string(), at))
    }

    pub fn spell_picture(&self, spell: u16, role: &Role) -> Option<(String, usize)> {
        let (lbx, entry) = self.spells.picture(spell, role)?;
        Some((lbx.to_string(), entry))
    }

    pub fn shared_picture(&self, role: &Role) -> Option<(String, usize)> {
        let (lbx, entry) = self.spells.shared(role)?;
        Some((lbx.to_string(), entry))
    }

    pub fn draw_bitmap_text(
        &mut self,
        style: usize,
        set: usize,
        text: &str,
        (x, y): (f32, f32),
        scale: f32,
    ) -> f32 {
        self.draw_engine_text(style, bm::Ink::Set(set), text, (x, y), scale)
    }

    pub fn draw_flat_text(
        &mut self,
        style: usize,
        text: &str,
        at: (f32, f32),
        scale: f32,
        colour: Color,
    ) -> f32 {
        self.draw_engine_text(style, bm::Ink::Tint(colour), text, at, scale)
    }

    fn draw_engine_text(
        &mut self,
        style: usize,
        ink: bm::Ink,
        text: &str,
        (x, y): (f32, f32),
        scale: f32,
    ) -> f32 {
        let font = crate::font::shared_font(style);
        let params = bm::TextParams {
            scale,
            ink,
            ..Default::default()
        };
        font.draw_text_ex(text, x, y + font.base * scale, &params);
        font.measure_text(text, scale).width
    }

    pub fn text_width(&self, style: usize, text: &str) -> f32 {
        symbol_runs(text)
            .into_iter()
            .map(|(symbol, run)| {
                let font = if symbol {
                    &self.symbol_data
                } else {
                    &self.font_data[style]
                };
                font.layout(run).width()
            })
            .sum()
    }

    pub fn text_height(&self, style: usize) -> f32 {
        self.font_data[style].base
    }

    pub fn available(&self) -> bool {
        !self.type_tiles.is_empty()
    }

    fn texture(&mut self, relative: PathBuf) -> Option<&Texture2D> {
        let (dir, mods, relative_path) = (self.dir.clone(), self.mods.clone(), relative.clone());
        self.textures
            .entry(relative)
            .or_insert_with(|| load_texture(&mods, &dir, &relative_path))
            .as_ref()
    }

    pub fn autotile_type(&self, table: usize, mask: usize) -> usize {
        self.autotile
            .get(table)
            .and_then(|t| t.get(mask))
            .copied()
            .unwrap_or(0)
    }

    pub fn minimap(&self) -> &MinimapColours {
        &self.minimap
    }

    pub fn banner_color(&self, banner: u8) -> Color {
        self.banners
            .get(usize::from(banner))
            .map_or_else(|| default_banner_color(banner), |s| s[2])
    }

    pub fn banner_picture(&mut self, name: &str, banner: u8, frame: usize) -> Option<&Texture2D> {
        let colour = BANNER_NAMES
            .get(usize::from(banner))
            .copied()
            .unwrap_or("neutral");
        self.texture(PathBuf::from(format!(
            "map/locations/{name}_{colour}_{frame:02}.png"
        )))
    }

    /// The tower drawn over a wizard's fortress city, for a version that has the picture.
    pub fn fortress_tower(&mut self) -> Option<&Texture2D> {
        self.texture(PathBuf::from("map/locations/fortress_tower_00.png"))
    }

    pub fn terrain_frame(&mut self, terrain_type: usize, frame: usize) -> Option<&Texture2D> {
        let tile = *self.type_tiles.get(terrain_type)?;
        let animated = self.type_anim.get(terrain_type).copied().unwrap_or(false);
        let tile = if animated { tile + frame % 4 } else { tile };
        let path = self.tile_path(terrain_type, tile);
        self.texture(path)
    }

    pub fn river_overlay(&mut self, terrain_type: usize) -> Option<&Texture2D> {
        if !self.river_overlays.contains_key(&terrain_type) {
            let tex = self.type_tiles.get(terrain_type).and_then(|&tile| {
                let mut img = read_image_at_one_scale_in(
                    &self.mods,
                    &self.dir,
                    &self.tile_path(terrain_type, tile),
                )?;
                for px in img.bytes.as_chunks_mut::<4>().0.iter_mut() {
                    let water = i32::from(px[2]) > i32::from(px[0]) + 40
                        && i32::from(px[2]) > i32::from(px[1]) + 25;
                    if !water {
                        px[3] = 0;
                    }
                }
                let tex = Texture2D::from_image(&img);
                tex.set_filter(FilterMode::Nearest);
                Some(tex)
            });
            self.river_overlays.insert(terrain_type, tex);
        }
        self.river_overlays
            .get(&terrain_type)
            .and_then(Option::as_ref)
    }

    pub fn turned_city_base(&mut self, quarters: u8) -> Option<&Texture2D> {
        if !self.city_bases.contains_key(&quarters) {
            let scale = usize::from(crate::resolution::art_scale());
            let tex = self.pixels("cmbtcity", 0, 0).and_then(|img| {
                let (w, h) = (usize::from(img.width), usize::from(img.height));
                let bytes = crate::battle_city_base::turned(&img.bytes, w, h, scale, quarters)?;
                let tex = Texture2D::from_image(&Image {
                    bytes,
                    width: img.width,
                    height: img.height,
                });
                tex.set_filter(FilterMode::Nearest);
                Some(tex)
            });
            self.city_bases.insert(quarters, tex);
        }
        self.city_bases.get(&quarters).and_then(Option::as_ref)
    }

    pub fn figure(
        &mut self,
        unit_type: usize,
        direction: u8,
        frame: u8,
        banner: u8,
    ) -> Option<&Texture2D> {
        let key = (unit_type, direction, frame, banner);
        if !self.figures.contains_key(&key) {
            let tex = self.load_figure(unit_type, direction, frame, banner);
            self.figures.insert(key, tex);
        }
        self.figures.get(&key).and_then(Option::as_ref)
    }

    pub fn glowing_figure(
        &mut self,
        figure: FigureKey,
        realm: usize,
        step: usize,
    ) -> Option<&Texture2D> {
        const REALMS: &[&str] = &["chaos", "death", "life", "nature", "sorcery"];
        let key = (figure, realm, step % 8);
        if !self.glows.contains_key(&key) {
            let ramp: Vec<Color> = (0..8)
                .map(|i| {
                    self.minimap.named(
                        &format!("outline_{}_{}", REALMS[realm % 5], (i + step) % 8),
                        WHITE,
                    )
                })
                .collect();
            let glow = self
                .figure(figure.0, figure.1, figure.2, figure.3)
                .cloned()
                .map(|tex| {
                    let mut img = tex.get_texture_data();
                    outline_pixels(&mut img, &ramp);
                    let glowing = Texture2D::from_image(&img);
                    glowing.set_filter(FilterMode::Nearest);
                    glowing
                });
            self.glows.insert(key, glow);
        }
        self.glows.get(&key).and_then(Option::as_ref)
    }

    fn glow_ramp(&self, realm: usize, step: usize) -> Vec<Color> {
        const REALMS: &[&str] = &["chaos", "death", "life", "nature", "sorcery"];
        (0..8)
            .map(|i| {
                self.minimap.named(
                    &format!("outline_{}_{}", REALMS[realm % 5], (i + step) % 8),
                    WHITE,
                )
            })
            .collect()
    }

    pub fn unit_glow(
        &mut self,
        row: usize,
        banner: u8,
        realm: usize,
        step: usize,
    ) -> Option<&Texture2D> {
        let key = (row, banner, realm, step % 8);
        if !self.unit_glows.contains_key(&key) {
            let ramp = self.glow_ramp(realm, step);
            let glow = self.unit_picture(row, banner).cloned().map(|tex| {
                let mut img = tex.get_texture_data();
                outline_pixels(&mut img, &ramp);
                let glowing = Texture2D::from_image(&img);
                glowing.set_filter(FilterMode::Nearest);
                glowing
            });
            self.unit_glows.insert(key, glow);
        }
        self.unit_glows.get(&key).and_then(Option::as_ref)
    }

    pub fn affected_figure(
        &mut self,
        figure: FigureKey,
        effect: FigureEffect,
    ) -> Option<&Texture2D> {
        let key = (figure, 100 + effect as usize, 0);
        let glass = self
            .minimap
            .named("glass_1", Color::new(0.55, 0.65, 0.9, 0.4));
        if !self.glows.contains_key(&key) {
            let changed = self
                .figure(figure.0, figure.1, figure.2, figure.3)
                .cloned()
                .map(|tex| {
                    let mut img = tex.get_texture_data();
                    for px in img
                        .bytes
                        .as_chunks_mut::<4>()
                        .0
                        .iter_mut()
                        .filter(|p| p[3] > 0)
                    {
                        let grey =
                            (u32::from(px[0]) * 30 + u32::from(px[1]) * 59 + u32::from(px[2]) * 11)
                                / 100;
                        let grey = grey as u8;
                        match effect {
                            FigureEffect::Asleep => px[..3].fill(grey),
                            FigureEffect::Revealed => {
                                px[..3].copy_from_slice(&[
                                    (glass.r * 255.0) as u8,
                                    (glass.g * 255.0) as u8,
                                    (glass.b * 255.0) as u8,
                                ]);
                                px[3] = (f32::from(px[3]) * glass.a) as u8;
                            }
                            FigureEffect::Warped => {
                                let v = 255 - grey;
                                px[..3].copy_from_slice(&[v, v / 4, v / 4]);
                            }
                        }
                    }
                    let tex = Texture2D::from_image(&img);
                    tex.set_filter(FilterMode::Nearest);
                    tex
                });
            self.glows.insert(key, changed);
        }
        self.glows.get(&key).and_then(Option::as_ref)
    }

    fn load_figure(
        &self,
        unit_type: usize,
        direction: u8,
        frame: u8,
        banner: u8,
    ) -> Option<Texture2D> {
        let figure = self.units.get(unit_type)?.figure.as_ref()?;
        self.load_painted(&format!("../{figure}_{direction}_{frame:02}"), banner)
    }

    fn load_painted(&self, base: &str, banner: u8) -> Option<Texture2D> {
        let mut img = read_image_in(&self.mods, &self.dir, Path::new(&format!("{base}.png")))?;
        if let Some(shades) = self.banners.get(usize::from(banner)) {
            if let Some(mask) = read_image_in(
                &self.mods,
                &self.dir,
                Path::new(&format!("{base}_banner.png")),
            ) {
                let rgb = shades.map(|c| [c.r, c.g, c.b].map(|v| (v * 255.0).round() as u8));
                paint_banner(&mut img.bytes, &mask.bytes, &rgb);
            }
        }
        let tex = Texture2D::from_image(&img);
        tex.set_filter(FilterMode::Nearest);
        Some(tex)
    }

    pub fn unit_picture(&mut self, row: usize, banner: u8) -> Option<&Texture2D> {
        let key = (row, banner);
        if !self.unit_pictures.contains_key(&key) {
            let tex = self.units.get(row).and_then(|u| u.picture.as_ref());
            let tex = tex.and_then(|f| self.load_painted(&format!("../{f}_00"), banner));
            self.unit_pictures.insert(key, tex);
        }
        self.unit_pictures.get(&key).and_then(Option::as_ref)
    }

    fn tile_path(&self, terrain_type: usize, tile: usize) -> PathBuf {
        let folder = self
            .type_dirs
            .get(terrain_type)
            .map_or("other", String::as_str);
        PathBuf::from(format!("map/tiles/{folder}/tile_{tile:04}.png"))
    }

    pub fn river(&mut self, shape: usize, frame: usize, myrror: bool) -> Option<&Texture2D> {
        let frame = frame % crate::river_art::FRAMES;
        let key = PathBuf::from(format!("river/{}_{shape}_{frame}", u8::from(myrror)));
        if !self.textures.contains_key(&key) {
            let tex = crate::river_art::png(shape, frame, myrror).and_then(|bytes| {
                let img = Image::from_file_with_format(bytes, Some(ImageFormat::Png)).ok()?;
                let tex = Texture2D::from_image(&enlarged(
                    img,
                    usize::from(crate::resolution::art_scale()),
                ));
                tex.set_filter(FilterMode::Nearest);
                Some(tex)
            });
            self.textures.insert(key.clone(), tex);
        }
        self.textures.get(&key)?.as_ref()
    }

    pub fn embedded(&mut self, key: &str, bytes: &'static [u8]) -> Option<&Texture2D> {
        let path = PathBuf::from(format!("embedded/{key}"));
        if !self.textures.contains_key(&path) {
            let tex = Image::from_file_with_format(bytes, Some(ImageFormat::Png))
                .ok()
                .map(|img| {
                    let tex = Texture2D::from_image(&enlarged(
                        img,
                        usize::from(crate::resolution::art_scale()),
                    ));
                    tex.set_filter(FilterMode::Nearest);
                    tex
                });
            self.textures.insert(path.clone(), tex);
        }
        self.textures.get(&path)?.as_ref()
    }

    pub fn cycle_mask(&mut self, lbx: &str, entry: usize, frame: usize) -> Option<&Texture2D> {
        let base = picture_base(&self.placed, lbx, entry, frame);
        let picture = PathBuf::from(format!("{base}.png"));
        let (dir, mods) = (&self.dir, &self.mods);
        self.textures
            .entry(PathBuf::from(format!("{base}_cycle.png")))
            .or_insert_with_key(|mask| {
                read_mask_in(mods, dir, &picture, mask).map(|image| nearest_texture(&image))
            })
            .as_ref()
    }

    pub fn slide_frame(
        &mut self,
        lbx: &str,
        entry: usize,
        frame: usize,
        step: usize,
    ) -> Option<&Texture2D> {
        let base = picture_base(&self.placed, lbx, entry, frame);
        self.texture(PathBuf::from(format!("{base}_slide_{}.png", step % 8)))
    }

    pub fn summon_picture(
        &mut self,
        lbx: &str,
        entry: usize,
        frame: usize,
        palette: usize,
    ) -> Option<&Texture2D> {
        let base = picture_base(&self.placed, lbx, entry, frame);
        let variant = PathBuf::from(format!("{base}_summon_{palette}.png"));
        if self.texture(variant.clone()).is_some() {
            return self.texture(variant);
        }
        self.picture(lbx, entry, frame)
    }

    pub fn frames(&mut self, lbx: &str, entry: usize) -> usize {
        (0..64)
            .take_while(|&f| self.picture(lbx, entry, f).is_some())
            .count()
    }

    pub fn cursor(&mut self, number: usize) -> Option<&Texture2D> {
        self.texture(PathBuf::from(format!("cursors/{number:02}.png")))
    }

    pub fn masked_picture(
        &mut self,
        lbx: &str,
        entry: usize,
        frame: usize,
        mask: (&str, usize),
        mask_frame: usize,
    ) -> Option<&Texture2D> {
        let key = (lbx.to_string(), entry, frame, mask.1, mask_frame);
        if !self.masked.contains_key(&key) {
            let tex = self.load_masked(lbx, entry, frame, mask, mask_frame);
            self.masked.insert(key.clone(), tex);
        }
        self.masked.get(&key).and_then(Option::as_ref)
    }

    fn load_masked(
        &self,
        lbx: &str,
        entry: usize,
        frame: usize,
        mask: (&str, usize),
        mask_frame: usize,
    ) -> Option<Texture2D> {
        let read = |lbx: &str, entry: usize, frame: usize| {
            read_image_in(
                &self.mods,
                &self.dir,
                &picture_path(&self.placed, lbx, entry, frame),
            )
        };
        let mut img = read(lbx, entry, frame)?;
        let mask = read(mask.0, mask.1, mask_frame)?;
        let (w, h) = (usize::from(img.width), usize::from(img.height));
        let (mw, mh) = (usize::from(mask.width), usize::from(mask.height));
        for y in 0..h {
            for x in 0..w {
                let solid = x < mw && y < mh && mask.bytes[(y * mw + x) * 4 + 3] > 0;
                if !solid {
                    img.bytes[(y * w + x) * 4 + 3] = 0;
                }
            }
        }
        let tex = Texture2D::from_image(&img);
        tex.set_filter(FilterMode::Nearest);
        Some(tex)
    }

    pub fn pixels(&mut self, lbx: &str, entry: usize, frame: usize) -> Option<&Image> {
        let key = (lbx.to_string(), entry, frame);
        if !self.pixels.contains_key(&key) {
            let image = self
                .picture(lbx, entry, frame)
                .map(Texture2D::get_texture_data);
            self.pixels.insert(key.clone(), image);
        }
        self.pixels.get(&key).and_then(Option::as_ref)
    }

    pub fn gem(&mut self, portrait: u8, banner: u8) -> Option<&Texture2D> {
        let key = (portrait, banner);
        if !self.gems.contains_key(&key) {
            let made = self.make_gem(portrait, banner);
            self.gems.insert(key, made);
        }
        self.gems.get(&key)?.as_ref()
    }

    fn make_gem(&mut self, portrait: u8, banner: u8) -> Option<Texture2D> {
        let pictures = self.wizard(portrait);
        let frame = crate::gem::frame(banner)?;
        let scale = usize::from(crate::resolution::art_scale());
        let big = self.pixels(&pictures.face, 0, 0)?;
        let face = crate::gem::shrunk(big, scale);
        let gem = crate::gem::compose(&frame, &face, pictures.face_origin());
        let tex = Texture2D::from_image(&enlarged(gem, scale));
        tex.set_filter(FilterMode::Nearest);
        Some(tex)
    }

    pub fn picture(&mut self, lbx: &str, entry: usize, frame: usize) -> Option<&Texture2D> {
        let path = picture_path(&self.placed, lbx, entry, frame);
        self.texture(path)
    }
}

fn outline_pixels(img: &mut Image, ramp: &[Color]) {
    let (width, h) = (usize::from(img.width), usize::from(img.height));
    let inside: Vec<bool> = (0..width * h).map(|i| img.bytes[i * 4 + 3] > 0).collect();
    let (mut at, mut step) = (0usize, 0usize);
    for x in 0..width {
        for y in 0..h {
            let near = |dx: isize, dy: isize| {
                let (nx, ny) = (x as isize + dx, y as isize + dy);
                (0..width as isize).contains(&nx)
                    && (0..h as isize).contains(&ny)
                    && inside[ny as usize * width + nx as usize]
            };
            if !inside[y * width + x] && (near(-1, 0) || near(1, 0) || near(0, -1) || near(0, 1)) {
                let c = ramp[at % ramp.len()];
                let i = (y * width + x) * 4;
                img.bytes[i..i + 4].copy_from_slice(&[
                    (c.r * 255.0) as u8,
                    (c.g * 255.0) as u8,
                    (c.b * 255.0) as u8,
                    255,
                ]);
            }
            at = (at + step) & 7;
            step = (step + 1) & 7;
        }
    }
}

fn parse_placed(text: &str) -> HashMap<String, HashMap<usize, String>> {
    let mut placed: HashMap<String, HashMap<usize, String>> = HashMap::new();
    for line in text.lines() {
        let mut f = line.split('\t');
        if let (Some(lbx), Some(Ok(entry)), Some(place)) =
            (f.next(), f.next().map(str::parse::<usize>), f.next())
        {
            placed
                .entry(lbx.to_string())
                .or_default()
                .insert(entry, place.to_string());
        }
    }
    placed
}

fn picture_base(
    placed: &HashMap<String, HashMap<usize, String>>,
    lbx: &str,
    entry: usize,
    frame: usize,
) -> String {
    if lbx.contains('/') {
        return format!("../{lbx}_{frame:02}");
    }
    match placed.get(lbx).and_then(|e| e.get(&entry)) {
        Some(place) => format!("../{place}_{frame:02}"),
        None => format!("{lbx}/{entry:03}_{frame:02}"),
    }
}

fn read_image(dir: &Path, relative: &Path) -> Option<Image> {
    trace_read(relative);
    let scale = crate::resolution::art_scale();
    if scale > 1 {
        let fine = dir.join(format!("x{scale}")).join(relative);
        if let Some(image) = std::fs::read(fine)
            .ok()
            .and_then(|bytes| Image::from_file_with_format(&bytes, Some(ImageFormat::Png)).ok())
        {
            return Some(image);
        }
    }
    let image = match crate::pack_set::read(dir, relative) {
        Some(image) => image,
        None => {
            let bytes = std::fs::read(loose_file(dir, relative)).ok()?;
            Image::from_file_with_format(&bytes, Some(ImageFormat::Png)).ok()?
        }
    };
    Some(enlarged(image, usize::from(scale)))
}

fn loose_file(dir: &Path, relative: &Path) -> PathBuf {
    let mut path = dir.to_path_buf();
    for part in relative.components() {
        match part {
            std::path::Component::ParentDir => {
                path.pop();
            }
            other => path.push(other),
        }
    }
    path
}

fn read_image_at_one_scale(dir: &Path, relative: &Path) -> Option<Image> {
    if let Some(image) = crate::pack_set::read(dir, relative) {
        return Some(image);
    }
    let bytes = std::fs::read(loose_file(dir, relative)).ok()?;
    Image::from_file_with_format(&bytes, Some(ImageFormat::Png)).ok()
}

fn trace_read(relative: &Path) {
    use std::io::Write;
    if let Some(Ok(mut file)) = std::env::var_os("F4X_TRACE_ART").map(|path| {
        std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
    }) {
        if let Err(e) = writeln!(file, "{}", relative.display()) {
            eprintln!("F4X_TRACE_ART: {e}");
        }
    }
}

fn enlarged(image: Image, by: usize) -> Image {
    if by <= 1 {
        return image;
    }
    let (w, h) = (usize::from(image.width), usize::from(image.height));
    let mut bytes = Vec::with_capacity(w * h * by * by * 4);
    for y in 0..h * by {
        for x in 0..w * by {
            let at = ((y / by) * w + x / by) * 4;
            bytes.extend_from_slice(&image.bytes[at..at + 4]);
        }
    }
    Image {
        bytes,
        width: (w * by) as u16,
        height: (h * by) as u16,
    }
}

fn beside<'a>(dir: &'a Path, relative: &'a Path) -> (&'a Path, &'a Path) {
    match (relative.strip_prefix(".."), dir.parent()) {
        (Ok(rest), Some(parent)) if !dir.is_dir() => (parent, rest),
        _ => (dir, relative),
    }
}

fn read_image_in(mods: &[PathBuf], dir: &Path, relative: &Path) -> Option<Image> {
    mods.iter()
        .map(PathBuf::as_path)
        .chain([dir])
        .find_map(|d| {
            let (d, relative) = beside(d, relative);
            read_image(d, relative)
        })
}

fn read_image_at_one_scale_in(mods: &[PathBuf], dir: &Path, relative: &Path) -> Option<Image> {
    mods.iter()
        .map(PathBuf::as_path)
        .chain([dir])
        .find_map(|d| {
            let (d, relative) = beside(d, relative);
            read_image_at_one_scale(d, relative)
        })
}

/// The mask of a picture, from the folder the picture itself comes from: a mask of the player's tree does not
/// fit a picture that a mod draws anew.
fn read_mask_in(mods: &[PathBuf], dir: &Path, picture: &Path, mask: &Path) -> Option<Image> {
    let home = mods
        .iter()
        .map(PathBuf::as_path)
        .chain([dir])
        .find(|d| read_image_in(&[], d, picture).is_some())?;
    read_image_in(&[], home, mask)
}

fn nearest_texture(image: &Image) -> Texture2D {
    let tex = Texture2D::from_image(image);
    tex.set_filter(FilterMode::Nearest);
    tex
}

fn load_texture(mods: &[PathBuf], dir: &Path, relative: &Path) -> Option<Texture2D> {
    Some(nearest_texture(&read_image_in(mods, dir, relative)?))
}

fn picture_path(
    placed: &HashMap<String, HashMap<usize, String>>,
    lbx: &str,
    entry: usize,
    frame: usize,
) -> PathBuf {
    PathBuf::from(format!("{}.png", picture_base(placed, lbx, entry, frame)))
}

pub fn paint_banner(rgba: &mut [u8], mask: &[u8], shades: &[[u8; 3]; 5]) {
    for (px, m) in rgba
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(mask.as_chunks::<4>().0)
    {
        if m[3] == 255 && (1..=5).contains(&m[0]) {
            let c = shades[usize::from(m[0]) - 1];
            px[..3].copy_from_slice(&c);
        }
    }
}

fn default_banner_color(banner: u8) -> Color {
    match banner {
        0 => Color::new(0.33, 0.33, 0.65, 1.0),
        1 => Color::new(0.33, 0.65, 0.33, 1.0),
        2 => Color::new(0.65, 0.33, 0.65, 1.0),
        3 => Color::new(0.68, 0.0, 0.0, 1.0),
        4 => Color::new(1.0, 0.8, 0.14, 1.0),
        5 => Color::new(0.65, 0.33, 0.5, 1.0),
        6 => Color::new(0.5, 0.38, 0.26, 1.0),
        7 => Color::new(0.0, 0.68, 0.68, 1.0),
        8 => Color::new(0.18, 0.25, 0.45, 1.0),
        9 => Color::new(1.0, 0.54, 0.14, 1.0),
        _ => Color::new(0.75, 0.6, 0.46, 1.0),
    }
}

#[cfg(test)]
mod banner_tests {
    use super::*;

    #[test]
    fn every_banner_has_a_name_a_background_and_a_gem() {
        assert_eq!(
            BANNER_NAMES.len(),
            usize::from(f4x_core::player::NEUTRAL_BANNER) + 1
        );
        assert_eq!(
            BANNER_NAMES[usize::from(f4x_core::player::NEUTRAL_BANNER)],
            "neutral"
        );
        let backgrounds: Vec<usize> = (0..=10).map(background_entry).collect();
        assert_eq!(
            backgrounds,
            [14, 15, 16, 17, 18, 100, 101, 102, 103, 104, 19]
        );
    }
}

#[cfg(test)]
mod table_tests {
    use super::*;
    use f4x_def::testdir::{TestDir, TestResult};

    #[test]
    fn a_table_that_is_not_there_is_empty_and_one_that_cannot_be_read_is_an_error() -> TestResult {
        let dir = TestDir::new("art-table");
        assert_eq!(read_table(&dir.join("nothing.tsv"))?, "");
        std::fs::create_dir(dir.join("folder.tsv"))?;
        let why = read_table(&dir.join("folder.tsv"))
            .err()
            .ok_or("read a folder")?;
        assert!(why.contains("folder.tsv"), "{why}");
        Ok(())
    }

    #[test]
    fn the_autotile_lines_that_are_not_understood_are_numbered() {
        let (tables, bad) = parse_autotile("# header\n0\t1\t31\n\n0\tx\t3\n4\t255\t9\n7\t1\t1\n");
        assert_eq!(tables[0][1], 31);
        assert_eq!(tables[4][255], 9);
        assert_eq!(bad, vec![4, 6]);
    }

    #[test]
    fn a_banner_needs_five_shades() {
        let good = "0\tblue\t1,2,3\t1,2,3\t1,2,3\t1,2,3\t1,2,3";
        let (banners, bad) = parse_banners(&format!("# header\n{good}\n1\tgreen\t1,2,3\n"));
        assert_eq!(banners.len(), 1);
        assert_eq!(bad, vec![3]);
    }
}

#[cfg(test)]
mod loose_file_tests {
    use super::*;
    use f4x_def::testdir::{TestDir, TestResult};

    #[test]
    fn a_picture_beside_an_art_folder_that_is_not_there_is_found() -> TestResult {
        let root = TestDir::new("art-beside");
        std::fs::create_dir_all(root.join("ability"))?;
        std::fs::write(root.join("ability/a_00.png"), b"x")?;
        let file = loose_file(&root.join("art"), Path::new("../ability/a_00.png"));
        assert_eq!(std::fs::read(file)?, b"x");
        Ok(())
    }
}

#[cfg(test)]
mod mod_layer_tests {
    use super::*;
    use f4x_extract::pack_build::encode_png;

    fn put(dir: &Path, relative: &str, red: u8) -> std::io::Result<()> {
        let at = dir.join(relative);
        std::fs::create_dir_all(at.parent().unwrap_or(dir))?;
        let png = encode_png(1, 1, &[red, 0, 0, 255], None).expect("a picture encodes");
        std::fs::write(at, png)
    }

    #[test]
    fn a_mods_picture_wins_by_path_and_the_rest_come_from_the_players_tree(
    ) -> f4x_def::testdir::TestResult {
        let root = f4x_def::testdir::TestDir::new("art-mods");
        let (own, low, high) = (root.join("own"), root.join("low"), root.join("high"));
        put(&own, "units/a.png", 1)?;
        put(&own, "units/b.png", 1)?;
        put(&own, "units/c.png", 1)?;
        put(&low, "units/b.png", 2)?;
        put(&low, "units/c.png", 2)?;
        put(&high, "units/c.png", 3)?;
        let mods = [high, low];
        let red = |name: &str| read_image_in(&mods, &own, Path::new(name)).map(|i| i.bytes[0]);
        assert_eq!(red("units/a.png"), Some(1), "no mod has it");
        assert_eq!(red("units/b.png"), Some(2), "the one mod");
        assert_eq!(red("units/c.png"), Some(3), "the last mod wins");
        assert_eq!(red("units/none.png"), None);
        Ok(())
    }

    #[test]
    fn a_mask_comes_only_from_the_folder_of_its_picture() -> f4x_def::testdir::TestResult {
        let root = f4x_def::testdir::TestDir::new("art-mod-masks");
        let (own, changed) = (root.join("own"), root.join("mod"));
        for name in ["plain", "redrawn", "remasked"] {
            put(&own, &format!("units/{name}.png"), 1)?;
            put(&own, &format!("units/{name}_cycle.png"), 1)?;
        }
        put(&changed, "units/redrawn.png", 2)?;
        put(&changed, "units/remasked.png", 2)?;
        put(&changed, "units/remasked_cycle.png", 2)?;
        let mods = [changed];
        let red = |name: &str| {
            let picture = format!("units/{name}.png");
            let mask = format!("units/{name}_cycle.png");
            read_mask_in(&mods, &own, Path::new(&picture), Path::new(&mask)).map(|i| i.bytes[0])
        };
        assert_eq!(red("plain"), Some(1), "the mod leaves the picture alone");
        assert_eq!(red("redrawn"), None, "the mod's picture has no mask");
        assert_eq!(red("remasked"), Some(2), "the mod's picture has its own");
        Ok(())
    }
}

#[cfg(test)]
mod figure_tests {
    use super::*;

    #[test]
    fn a_picture_of_one_screen_is_found_in_that_screens_folder() {
        let placed = parse_placed("main\t8\tscreens/main_screen/button_done\nbad line\n");
        assert_eq!(
            picture_path(&placed, "main", 8, 1),
            PathBuf::from("../screens/main_screen/button_done_01.png")
        );
        assert_eq!(
            picture_path(&placed, "main", 9, 0),
            PathBuf::from("main/009_00.png")
        );
        assert_eq!(
            picture_path(&placed, "backgrnd", 24, 0),
            PathBuf::from("backgrnd/024_00.png")
        );
    }

    #[test]
    fn banner_pixels_take_the_banners_shades() {
        let mut px = [9u8, 9, 9, 255, 7, 7, 7, 255, 1, 2, 3, 255];
        let mask = [0u8, 0, 0, 0, 2, 0, 0, 255, 5, 0, 0, 255];
        let shades = [[10; 3], [20; 3], [30; 3], [40; 3], [50; 3]];
        paint_banner(&mut px, &mask, &shades);
        assert_eq!(px, [9, 9, 9, 255, 20, 20, 20, 255, 50, 50, 50, 255]);
    }

    #[test]
    fn the_symbol_font_has_a_glyph_for_every_symbol_of_the_text() {
        let font = FontData::parse(SYMBOL_FONT.0).expect("parses");
        let made: Vec<char> = f4x_extract::symbol_font::SYMBOL_GLYPHS
            .iter()
            .map(|g| g.ch)
            .collect();
        for &(name, c) in f4x_lang::symbol::SYMBOLS {
            assert!(font.glyph(c).is_some(), "the symbol font lacks {name}");
            assert!(made.contains(&c), "the extractor's table lacks {name}");
        }
        assert_eq!(made.len(), f4x_lang::symbol::SYMBOLS.len());
    }

    #[test]
    fn text_with_symbols_splits_into_runs_and_measures_as_their_sum() {
        let gold = f4x_lang::symbol::symbol("gold").expect("gold");
        let text = format!("+3 {gold}{gold} a turn");
        let runs = symbol_runs(&text);
        let both = format!("{gold}{gold}");
        assert_eq!(
            runs,
            vec![(false, "+3 "), (true, both.as_str()), (false, " a turn")]
        );
        let art = Art::load(
            PathBuf::new(),
            SpellArt::default(),
            Vec::new(),
            Vec::new(),
            IconArt::default(),
            Vec::new(),
        );
        let symbols = FontData::parse(SYMBOL_FONT.0).expect("parses");
        let sum =
            art.text_width(1, "+3 ") + symbols.layout(&both).width() + art.text_width(1, " a turn");
        assert_eq!(art.text_width(1, &text), sum);
        assert!(symbol_runs("").is_empty());
    }

    #[test]
    fn the_embedded_fonts_parse_and_cover_ascii() {
        let art = Art::load(
            PathBuf::new(),
            SpellArt::default(),
            Vec::new(),
            Vec::new(),
            IconArt::default(),
            Vec::new(),
        );
        for (n, font) in art.font_data.iter().enumerate() {
            assert_eq!(font.page, format!("style{n}.png"));
            for ascii in 32u8..=126 {
                assert!(
                    font.glyph(char::from(ascii)).is_some(),
                    "style {n} lacks glyph {ascii}"
                );
            }
            assert!(art.text_height(n) > 0.0, "style {n}");
        }
    }

    /// Regenerate the atlases when this fails (`scripts/font_ramps.py`, `docs/extract-art.md`).
    #[test]
    fn the_atlases_of_the_letter_styles_hold_the_ramps() {
        for (n, (fnt, png)) in FONTS.iter().enumerate() {
            let height = u32::from_be_bytes([png[20], png[21], png[22], png[23]]) as usize;
            let line = fnt
                .lines()
                .find(|l| l.contains("scaleH="))
                .expect("common line");
            let grid: usize = line
                .split("scaleH=")
                .nth(1)
                .and_then(|r| r.split_whitespace().next())
                .and_then(|v| v.parse().ok())
                .expect("scaleH");
            let sets = if n < 6 {
                16 + crate::font_ramp::tests::ramp_names().len()
            } else {
                16
            };
            assert_eq!(height, grid * sets, "style {n}");
        }
    }
}

#[cfg(test)]
mod beside_tests {
    use super::*;

    #[test]
    fn a_picture_beside_the_art_folder_needs_no_art_folder() {
        let (dir, rest) = beside(Path::new("no/assets/art"), Path::new("../neutral/a_00.png"));
        assert_eq!(dir.join(rest), Path::new("no/assets/neutral/a_00.png"));
        let here = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let up = Path::new("../Cargo.toml");
        assert_eq!(beside(&here, up), (here.as_path(), up));
    }
}
