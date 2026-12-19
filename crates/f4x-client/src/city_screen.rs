//! The city screen: economy, buildings, worked area and the production list.

use crate::font::{rgb, Effect, Style};
use crate::frame::Disabled;
use crate::gfx::{
    clear_background, clip, draw_rectangle, draw_rectangle_lines, draw_texture_ex, draw_triangle,
    get_time, screen_dpi_scale, screen_height, screen_width, Texture2D,
};
use crate::input::Input;
use crate::page::Page;
use crate::spell_art::Role;
use crate::spell_art::Show;
use crate::text::Args;
use crate::ui;
use f4x_core::city::production::ProductionItem;
use f4x_core::map::Position;
use f4x_core::player::view::PlayerView;
use f4x_core::rules::{BuildingId, RaceId, SpellId};
use f4x_core::world::Command;
use f4x_def::half_int::HalfInt;
use f4x_def::rules::Resource;
use macroquad::prelude::*;

use crate::art::{TILE_H, TILE_W};
use crate::sell_prompt::{CityPanel, SellPrompt};
use crate::ui::GOLD;
use crate::view::{App, Screen, HUMAN};
use crate::wood_button_art::Wood;

/// The pictures of the city screen, the enemy city screen and the outpost window without their
/// headings (`scripts/city_headings_text_free.py`).
#[derive(Clone, Copy)]
pub(crate) enum Plain {
    City,
    Enemy,
    Outpost,
}

fn plain_texture(which: Plain) -> Texture2D {
    thread_local! {
        static TEX: std::cell::RefCell<[Option<Texture2D>; 3]> =
            const { std::cell::RefCell::new([None, None, None]) };
    }
    TEX.with(|t| {
        t.borrow_mut()[which as usize]
            .get_or_insert_with(|| {
                let bytes: &[u8] = match which {
                    Plain::City => include_bytes!("../assets/city/background.png"),
                    Plain::Enemy => include_bytes!("../assets/city/enemy_background.png"),
                    Plain::Outpost => include_bytes!("../assets/city/outpost_background.png"),
                };
                let tex = Texture2D::from_file_with_format(bytes, Some(ImageFormat::Png));
                tex.set_filter(FilterMode::Nearest);
                tex
            })
            .clone()
    })
}

/// Draw one of the plain pictures with its top left corner at `at` (window pixels) and the
/// layout's `scale`.
pub(crate) fn draw_plain(which: Plain, at: Vec2, scale: f32) {
    let tex = plain_texture(which);
    draw_texture_ex(
        &tex,
        at.x,
        at.y,
        WHITE,
        DrawTextureParams {
            dest_size: Some(vec2(tex.width(), tex.height()) * scale),
            ..Default::default()
        },
    );
}

/// The style of the headings over the panels: the race line's (the same font and gold, measured
/// from the pictures) with the shadow the pictures have.
pub(crate) fn heading_style() -> Style {
    Style::city_figures().edge(rgb(0x59, 0x41, 0x34))
}

/// Virtual-to-screen mapping for the 320x200 layout.
#[derive(Clone, Copy)]
pub(crate) struct Layout {
    pub(crate) ox: f32,
    pub(crate) oy: f32,
    pub(crate) scale: f32,
}

impl Layout {
    pub(crate) fn new() -> Self {
        use crate::resolution::{DESIGN_H, DESIGN_W};
        let scale = (screen_height() / DESIGN_H)
            .min(screen_width() / DESIGN_W)
            .floor()
            .max(1.0);
        Self {
            ox: (screen_width() - DESIGN_W * scale) / 2.0,
            oy: (screen_height() - DESIGN_H * scale) / 2.0,
            scale,
        }
    }

    pub(crate) fn rect(self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::new(
            self.ox + x * self.scale,
            self.oy + y * self.scale,
            w * self.scale,
            h * self.scale,
        )
    }
}

/// The top left of the first unit in the garrison window.
/// The shadow of the enchantment names (`Set_Outline_Color(6)` in `City_Screen_Draw_City_Enchantments`).
const EDGE_ENCHANTMENT: Color = rgb(0x69, 0x61, 0x5D);
/// The shadow of the product name and description (`Set_Outline_Color(4)`).
const EDGE_PRODUCT: Color = rgb(0x49, 0x41, 0x3C);

const GARRISON: (f32, f32) = (215.0, 102.0);

/// What the cityscape of a city is drawn from (`App::city_data`).
#[derive(Default)]
struct CityData {
    population: u32,
    buildings: Vec<BuildingId>,
    sold: Option<BuildingId>,
    enchantments: Vec<SpellId>,
    race: Option<RaceId>,
    fortress: bool,
    summoning_circle: bool,
}

/// The city screen of one city.
pub(crate) struct CityPage {
    pub(crate) city: hecs::Entity,
    /// The new name being typed in the rename box.
    pub(crate) naming: Option<String>,
    /// The auto-builder dialog while it is open.
    pub(crate) autobuild: Option<crate::autobuild_dialog::AutoDialog>,
    /// Whether the worked-area map shows each square's food and production.
    pub(crate) area_figures: bool,
    /// The question box and the enchantment list, as the outpost screen has them.
    pub(crate) panel: CityPanel,
    /// The production menu while it is open.
    pub(crate) prod: crate::production_screen::ProductionUi,
}

impl CityPage {
    pub(crate) fn new(city: hecs::Entity) -> CityPage {
        CityPage {
            city,
            naming: None,
            autobuild: None,
            area_figures: false,
            panel: CityPanel::default(),
            prod: Default::default(),
        }
    }
}

impl Page for CityPage {
    fn frame(&mut self, app: &mut App, input: &Input) {
        app.city_screen(self, input);
    }
}

impl App {
    /// Open the screen of `city`.
    pub(crate) fn open_city_screen(&mut self, city: hecs::Entity) {
        self.open_page(Screen::City(city), CityPage::new(city));
    }

    pub(crate) fn city_screen(&mut self, page: &mut CityPage, input: &Input) {
        let city = page.city;
        if self
            .game
            .economy()
            .city_at(self.city_position(city))
            .is_none()
        {
            self.screen = Screen::Map;
            return;
        }
        let lay = Layout::new();
        let dialog = page.autobuild.is_some();
        if dialog && input.key_pressed(KeyCode::Escape) {
            page.autobuild = None;
            return;
        }
        let selling = page.panel.sell.is_some();
        let renaming = page.naming.is_some();
        if renaming && input.key_pressed(KeyCode::Escape) {
            page.naming = None;
            return;
        }
        let choosing = self.choosing || dialog || selling || renaming;
        if !choosing {
            self.scroll_garrison(city, lay, input);
        }
        // A right-click on a unit of the garrison opens its statistics sheet.
        if input.mouse_pressed(MouseButton::Right) && !choosing {
            let over = self
                .garrison_cells(city, lay)
                .into_iter()
                .find(|(r, _)| ui::hit(*r, true, input).hovered());
            if let Some((_, unit)) = over {
                self.open_unit_sheet(unit);
                return;
            }
        }
        // A left-click on a unit of the garrison picks it, or lets it go.
        if input.mouse_pressed(MouseButton::Left) && !choosing {
            let over = self
                .garrison_cells(city, lay)
                .into_iter()
                .find(|(r, _)| ui::hit(*r, true, input).hovered());
            if let Some((_, unit)) = over {
                let here = self.city_position(city);
                let elsewhere = self
                    .selection
                    .iter()
                    .any(|&u| self.game.units().unit_position(u) != Some(here));
                if elsewhere {
                    self.selection.clear();
                }
                match self.selection.iter().position(|&u| u == unit) {
                    Some(i) => {
                        self.selection.remove(i);
                    }
                    None => self.selection.push(unit),
                }
            }
        }
        // A left-click on a row of the resources opens the window that says what makes it up.
        if input.mouse_pressed(MouseButton::Left) && !choosing {
            let over = Resource::CITY_ROWS.into_iter().enumerate().find(|(i, _)| {
                ui::hit(
                    lay.rect(6.0, 53.5 + *i as f32 * 8.6, 130.0, 8.6),
                    true,
                    input,
                )
                .hovered()
            });
            if let Some((_, resource)) = over {
                self.modals
                    .open(crate::resource_breakdown::ResourceWindow::new(
                        city, resource,
                    ));
                return;
            }
        }
        // A box of the production screen answers Esc itself.
        let asking = self.choosing && page.prod.asking();
        if !selling
            && !renaming
            && !asking
            && (input.key_pressed(KeyCode::Escape)
                || (input.mouse_pressed(MouseButton::Right) && !choosing))
        {
            if choosing {
                self.choosing = false;
            } else {
                self.screen = Screen::Map;
            }
            return;
        }
        clear_background(Color::new(0.03, 0.03, 0.05, 1.0));
        let full = lay.rect(
            0.0,
            0.0,
            crate::resolution::DESIGN_W,
            crate::resolution::DESIGN_H,
        );
        draw_rectangle(full.x, full.y, full.w, full.h, WHITE);
        // The picture without its headings (`scripts/city_headings_text_free.py`): they are
        // drawn from the text keys below.
        draw_plain(Plain::City, vec2(full.x, full.y), lay.scale);
        // While the auto-builder dialog is open the screen behind it takes no input.
        let was_choosing = self.choosing;
        if dialog || selling || renaming {
            self.choosing = true;
        }
        self.draw_city_header(page, lay, input);
        self.draw_city_resources(&mut page.panel, city, lay, input);
        self.draw_city_buildings(&mut page.panel, city, lay, input);
        self.draw_city_area(page, lay, input);
        self.draw_city_garrison(city, lay);
        self.draw_city_production(page, lay, input);
        // After the town view, so that nothing covers the tail of the g of Buildings.
        self.draw_city_headings(lay);
        if renaming {
            self.choosing = was_choosing;
            self.draw_rename_box(page, input);
        } else if dialog {
            self.choosing = was_choosing;
            self.draw_autobuild_dialog(page, input);
        } else if selling {
            self.choosing = was_choosing;
            self.draw_sell_prompt(&mut page.panel, input);
        } else if self.choosing {
            self.draw_production_screen(page, input);
        }
    }

    pub(crate) fn city_position(&self, city: hecs::Entity) -> Position {
        self.game.city_position(city).unwrap_or(Position {
            plane: f4x_core::map::Plane::Arcanus,
            x: 0,
            y: 0,
        })
    }

    pub(crate) fn view(lay: Layout) -> (f32, f32, f32) {
        (lay.ox, lay.oy, lay.scale)
    }

    /// The `(source, entry)` of the picture of building `num`, when the art table has one.
    pub(crate) fn building_picture(&self, num: u16) -> Option<(String, usize)> {
        Some((self.art.building_file(num)?.to_string(), 0))
    }

    /// What draws a cell of the cityscape and how far above it.
    fn city_sprite(&self, cell: crate::cityscape::Cell) -> Option<(String, usize, f32)> {
        use crate::cityscape::Cell;
        let magic = |entry| ("cityscap".to_string(), entry);
        let ((source, entry), up) = match cell {
            Cell::Building(num) => (self.building_picture(num)?, 32.0),
            Cell::Circle(entry) | Cell::Magic(entry) => (magic(entry), 32.0),
            Cell::Fortress(entry) => (magic(entry), 47.0),
            _ => return None,
        };
        Some((source, entry, up))
    }

    /// What the spells on a city change in its picture, in the spell table's order.
    fn city_shows(&self, data: &CityData) -> Vec<(u16, Show)> {
        self.art
            .spells()
            .city
            .iter()
            .filter(|c| data.enchantments.iter().any(|s| s.num() == c.spell))
            .map(|c| (c.spell, c.show))
            .collect()
    }

    /// A townsfolk of a race at a place: the race's own picture of the job (0 farmer, 1 worker, 2
    /// rebel) if its row names one, else the picture of its set in `backgrnd.lbx` (`base` is the
    /// job's first entry there). False if there is none.
    pub(crate) fn townsfolk_pic(
        &mut self,
        lay: Layout,
        race: Option<u16>,
        (job, base): (usize, usize),
        x: f32,
        y: f32,
    ) -> bool {
        let Some(art) = race.and_then(|r| self.art.race(r)) else {
            return false;
        };
        let (set, own) = (art.townsfolk, art.citizens.clone());
        let Some(own) = own else {
            return self.city_pic(lay, "backgrnd", base + usize::from(set), 0, x, y);
        };
        let file = format!("{own}_{}", ["farmer", "worker", "rebel"][job.min(2)]);
        let Some(tex) = self.art.file_picture(&file, 0).cloned() else {
            // Not in the player's tree: the borrowed set.
            return self.city_pic(lay, "backgrnd", base + usize::from(set), 0, x, y);
        };
        let at = lay.rect(x, y, 0.0, 0.0);
        draw_texture_ex(
            &tex,
            at.x,
            at.y,
            WHITE,
            DrawTextureParams {
                dest_size: Some(crate::resolution::logical_size(&tex) * lay.scale),
                ..Default::default()
            },
        );
        true
    }

    pub(crate) fn city_pic(
        &mut self,
        lay: Layout,
        lbx: &str,
        entry: usize,
        frame: usize,
        x: f32,
        y: f32,
    ) -> bool {
        let Some(tex) = self.art.picture(lbx, entry, frame).cloned() else {
            return false;
        };
        let at = lay.rect(x, y, 0.0, 0.0);
        draw_texture_ex(
            &tex,
            at.x,
            at.y,
            WHITE,
            DrawTextureParams {
                dest_size: Some(crate::resolution::logical_size(&tex) * lay.scale),
                ..Default::default()
            },
        );
        true
    }

    /// [`App::city_pic`] with some of its pixels hidden, as the original fades in a building
    /// that was just finished (`Vanish_Bitmap`): `percent` of them show.
    fn city_pic_fading(
        &mut self,
        lay: Layout,
        (source, entry, frame): (&str, usize, usize),
        (x, y): (f32, f32),
        percent: u32,
        draw: u64,
    ) {
        let Some(mut img) = self.art.pixels(source, entry, frame).cloned() else {
            return;
        };
        let width = usize::from(img.width);
        for i in 0..img.bytes.len() / 4 {
            if crate::cityscape::vanished((i % width) as u32, (i / width) as u32, draw, percent) {
                img.bytes[i * 4 + 3] = 0;
            }
        }
        let faded = Texture2D::from_image(&img);
        faded.set_filter(FilterMode::Nearest);
        let at = lay.rect(x, y, 0.0, 0.0);
        draw_texture_ex(
            &faded,
            at.x,
            at.y,
            WHITE,
            DrawTextureParams {
                dest_size: Some(crate::resolution::logical_size(&faded) * lay.scale),
                ..Default::default()
            },
        );
    }

    /// For screenshots: dress the first city with these, separated by commas: a spell's id
    /// (a lasting spell on the city), `ward:REALM` (a Spell Ward), `sold` (sell its first
    /// building, which leaves rubble) or `built:ID` (the building fades in).
    pub fn open_test_city_fx(&mut self, list: &str) {
        use f4x_core::rules::exec::Target;
        let Some(city) = self.game.economy().cities().first().map(|c| c.0) else {
            return;
        };
        let rules = &self.game.content().rules;
        let spell_ward = rules
            .spells
            .defs()
            .iter()
            .find(|d| f4x_core::spell::city::CityEffect::SpellWard.is_in(d))
            .and_then(|d| rules.spells.id_numbered(d.num));
        let mut spells = Vec::new();
        let mut wards = Vec::new();
        let (mut sell, mut built) = (false, None);
        for token in list.split(',').filter(|t| !t.is_empty()) {
            if token == "sold" {
                sell = true;
            } else if let Some(id) = token.strip_prefix("built:") {
                built = crate::alias::id_of(&rules.buildings, id);
            } else if let Some(realm) = token.strip_prefix("ward:") {
                match f4x_core::rules::Realm::from_alias(realm) {
                    Some(r) => wards.push(r),
                    None => eprintln!("unknown realm {realm}"),
                }
            } else {
                match crate::alias::id_of(&rules.spells, token) {
                    Some(s) => spells.push(s),
                    None => eprintln!("unknown spell {token}"),
                }
            }
        }
        for spell in spells {
            self.game
                .world_mut()
                .attach_enchantment(Target::City(city), spell, HUMAN);
        }
        if let (Some(spell), false) = (spell_ward, wards.is_empty()) {
            self.game
                .world_mut()
                .attach_enchantment(Target::City(city), spell, HUMAN);
            for realm in wards {
                self.game.world_mut().add_spell_ward(city, realm);
            }
        }
        if sell {
            let first = self.game.city_buildings(city).first().copied();
            if let Some(b) = first {
                if let Err(e) = self.game.world_mut().sell_building(city, b) {
                    eprintln!("cannot sell: {e:?}");
                }
            }
        }
        if let Some(building) = built {
            self.build_in = Some(crate::built_popup::BuildIn {
                city,
                idx: crate::cityscape::Cell::Building(building.num()),
                started: None,
            });
        }
    }

    /// The box for a new name for the city; Enter keeps what is typed, an empty name keeps the old
    /// one.
    fn draw_rename_box(&mut self, page: &mut CityPage, input: &Input) {
        let city = page.city;
        let Some(mut name) = page.naming.take() else {
            return;
        };
        let lay = crate::frame::Layout::new();
        if self.name_box(
            &lay,
            (60.0, 60.0),
            &self.text("city.name_prompt"),
            &mut name,
            input,
        ) {
            let events = self.game.apply(HUMAN, Command::RenameCity { city, name });
            self.note(events);
        } else {
            page.naming = Some(name);
        }
    }

    /// The headings of the screen's panels, from the keys `city.heading_*`, in the style of the
    /// race line (the same font and gold, measured from the picture).
    fn draw_city_headings(&mut self, lay: Layout) {
        let view = Self::view(lay);
        let style = heading_style();
        for (key, x, y) in [
            ("city.heading_resources", 6.0, 43.0),
            ("city.heading_enchantments", 140.0, 43.0),
            ("city.heading_buildings", 6.0, 95.0),
            ("city.heading_units", 216.0, 95.0),
            ("city.heading_producing", 216.0, 140.0),
        ] {
            let text = self.text(key);
            self.draw_styled(view, &style, &text, x, y);
        }
    }

    fn draw_city_header(&mut self, page: &mut CityPage, lay: Layout, input: &Input) {
        let city = page.city;
        let name = self.city_name(city);
        let race = self.game.city_race(city);
        let race_name = race.map_or_else(String::new, |r| self.names.race(r.num()).to_string());
        let race_num = race.map(|r| r.num());
        let Some(eco) = self.game.economy().city_economy(city) else {
            return;
        };
        let pop = self.game.city_population(city);
        // The title names the size: Outpost, Hamlet, Village, Town, City, Capital.
        let title = self.text_with(
            "city.title",
            &Args::new()
                .term("size", self.city_size_term(city))
                .text("city", &name),
        );
        let view = Self::view(lay);
        self.draw_styled(view, &Style::sh_set(5, 5).center(), &title, 105.0, 3.0);
        // A click on the name asks for a new one.
        if ui::hit(lay.rect(0.0, 0.0, 210.0, 17.0), !self.choosing, input).clicked() {
            page.naming = Some(name);
        }
        let mut race_name = race_name;
        let serial = self.game.units().serial_of(city);
        for (kind, mark) in [
            (f4x_core::world_event::EventKind::Plague, "city.plague"),
            (
                f4x_core::world_event::EventKind::PopulationBoom,
                "city.pop_boom",
            ),
        ] {
            if self.game.events().on_city(kind, serial) {
                race_name += &self.text(mark);
            }
        }
        self.draw_styled(view, &Style::city_figures(), &race_name, 6.0, 19.0);
        let people = pop.figures * 1000 + pop.tens * 10;
        let grow = eco.growth_tens * 10;
        self.draw_styled(
            view,
            &Style::city_figures().right(),
            &self.text_with(
                "city.population",
                &Args::new()
                    .text("people", thousands(people))
                    .text("growth", format!("{grow:+}")),
            ),
            207.0,
            19.0,
        );
        // The citizens: farmers, then workers, then rebels. Clicking one changes its job.
        let farmers = self.game.city_farmers(city);
        let total = (eco.farmers + eco.workers + eco.rebels).max(1) as f32;
        let step = (11.0f32).min(196.0 / total);
        let mut x = 7.0;
        let clicked = input.mouse_pressed(MouseButton::Left) && !self.choosing;
        let jobs = [(eco.farmers, 45usize), (eco.workers, 59), (eco.rebels, 74)];
        for (job, (count, base)) in jobs.into_iter().enumerate() {
            for _ in 0..count {
                let drawn = self.townsfolk_pic(lay, race_num, (job, base), x, 26.0);
                if !drawn {
                    let r = lay.rect(x, 27.0, 8.0, 12.0);
                    draw_rectangle(r.x, r.y, r.w, r.h, [GREEN, ORANGE, RED][job]);
                }
                let hit = lay.rect(x, 26.0, step, 15.0);
                if clicked && ui::hit(hit, true, input).hovered() && eco.figures > 0 {
                    match job {
                        0 => {
                            self.game.apply(
                                HUMAN,
                                Command::SetFarmers {
                                    city,
                                    farmers: farmers.saturating_sub(1),
                                },
                            );
                        }
                        1 => {
                            self.game.apply(
                                HUMAN,
                                Command::SetFarmers {
                                    city,
                                    farmers: farmers + 1,
                                },
                            );
                        }
                        _ => {}
                    }
                }
                x += step;
            }
        }
    }

    /// `count` small icons of `entry` from `backgrnd.lbx` (tens as bigger ones), starting at
    /// `(x, y)`; returns the x after the last icon.
    /// A food amount with its sign: `+2`, `-1½`, `+0`.
    fn signed_amount(&self, amount: f4x_def::half_int::HalfInt) -> String {
        let shown = self.texts.half_amount(amount);
        if shown.starts_with('-') {
            shown
        } else {
            format!("+{shown}")
        }
    }

    /// A row of a resource's symbols (`f4x_lang::symbol`): one worth ten for each ten of
    /// `count`, then one for each unit left and half a small one (`backgrnd` picture `half_pic`)
    /// for a half. A long row is squeezed: the tens into 79 pixels, the rest into what is left of
    /// 125 (`Draw_Resource_Icons`). Returns the x after the row.
    fn icon_row(
        &mut self,
        lay: Layout,
        (one, ten, half_pic): (char, char, usize),
        count: i32,
        half: bool,
        x: f32,
        y: f32,
    ) -> f32 {
        let view = Self::view(lay);
        let (tens, ones) = (count.max(0) / 10, count.max(0) % 10);
        let mut at = x;
        if tens > 0 {
            let mut space = 14;
            while tens * space > 79 && space >= 4 {
                space -= 1;
            }
            let glyph = ten.to_string();
            for i in 0..tens {
                self.draw_symbols(view, &glyph, (at + (i * space) as f32, y), None);
            }
            at += (tens * space + 1) as f32;
        }
        let used = at - x;
        if ones > 0 {
            let mut space = 8;
            while ones as f32 * space as f32 >= 125.0 - used && space >= 3 {
                space -= 1;
            }
            let glyph = one.to_string();
            for i in 0..ones {
                self.draw_symbols(view, &glyph, (at + (i * space) as f32, y), None);
            }
            at += (ones * space + 8 - space) as f32;
        }
        if half {
            let screen = lay.rect(at, y, 0.0, 0.0);
            self.draw_half_icon(half_pic, (screen.x, screen.y), lay.scale);
            at += 8.0;
        }
        at
    }

    fn draw_city_resources(
        &mut self,
        panel: &mut CityPanel,
        city: hecs::Entity,
        lay: Layout,
        input: &Input,
    ) {
        let Some(eco) = self.game.economy().city_economy(city) else {
            return;
        };
        let view = Self::view(lay);
        let figures = eco.figures as i32;
        let net_gold = eco.gold - eco.gold_upkeep;
        // Food, production, gold (income, then upkeep), magic power, research: `Resource::CITY_ROWS`,
        // each with its `backgrnd` picture, which a half is cut from.
        let symbols = |r: Resource, picture: usize| (r.symbol(), r.symbol_ten(), picture);
        let rows = [
            (
                symbols(Resource::Food, 40),
                eco.food.floor(),
                !eco.food.is_whole(),
                self.signed_amount(eco.food - f4x_def::half_int::HalfInt::from_int(figures)),
            ),
            (
                symbols(Resource::Production, 41),
                eco.production.floor(),
                !eco.production.is_whole(),
                String::new(),
            ),
            (
                symbols(Resource::Gold, 42),
                eco.gold.floor(),
                false,
                self.signed_amount(net_gold),
            ),
            (
                symbols(Resource::Power, 43),
                eco.mana.floor(),
                !eco.mana.is_whole(),
                String::new(),
            ),
            (
                symbols(Resource::Research, 44),
                eco.research,
                false,
                String::new(),
            ),
        ];
        let ink = Color::new(0.12, 0.1, 0.08, 1.0);
        for (i, (symbols, count, half, note)) in rows.into_iter().enumerate() {
            let y = 54.0 + i as f32 * 8.6;
            let mut end = self.icon_row(lay, symbols, count, half, 8.0, y);
            if i == 2 && eco.gold_upkeep > f4x_def::half_int::HalfInt::ZERO {
                let upkeep = (
                    Resource::GOLD_UPKEEP_SYMBOL,
                    Resource::GOLD_UPKEEP_SYMBOL_TEN,
                    73,
                );
                end = self.icon_row(lay, upkeep, eco.gold_upkeep.ceil(), false, end + 6.0, y);
            }
            let _ = end;
            if !note.is_empty() {
                let color = if note.starts_with('-') {
                    Color::new(0.7, 0.1, 0.05, 1.0)
                } else {
                    ink
                };
                self.draw_styled(view, &Style::nearest(1, color).right(), &note, 134.0, y);
            }
        }
        self.draw_city_enchantments(panel, city, lay, input);
    }

    /// The enchantments on the city, six to a page in the colour of whoever cast them, with the
    /// arrows that turn the page; a click on the player's own asks to turn it off
    /// (`City_Screen_Draw_City_Enchantments`, `City_Add_Fields_City_Enchantments`).
    fn draw_city_enchantments(
        &mut self,
        panel: &mut CityPanel,
        city: hecs::Entity,
        lay: Layout,
        input: &Input,
    ) {
        let enabled = !self.choosing;
        self.city_enchantment_list(panel, city, lay, (139.0, 51.0, 3.0), enabled, input);
    }

    /// The list with its first row at `(x, y, shift)` (the original's `xstart`, `ystart`), shared by
    /// the city and outpost screens. Returns whether a click this frame landed on a row or an
    /// arrow, so the caller does not take it for something else. The names are drawn `shift`
    /// pixels right of and below the clickable rows, the third number (the city screen's panel has a margin).
    pub(crate) fn city_enchantment_list(
        &mut self,
        panel: &mut CityPanel,
        city: hecs::Entity,
        lay: Layout,
        (first_x, first_y, shift): (f32, f32, f32),
        enabled: bool,
        input: &Input,
    ) -> bool {
        const PAGE: usize = 6;
        let mut hit = false;
        let view = Self::view(lay);
        let list = self.game.spells().city_enchantments(city);
        // The temporary effects follow the spells, in plain text and not clickable.
        let effects = self.temp_effect_lines(city);
        let total = list.len() + effects.len();
        if total > PAGE {
            let last = total - 1;
            let up = lay.rect(first_x + 62.0, first_y - 1.0, 12.0, 12.0);
            hit |= ui::hit(up, true, input).clicked();
            if self.backgrnd_button(lay, 15, first_x + 62.0, first_y - 1.0, enabled, input) {
                panel.spell_first = match panel.spell_first {
                    0 => last / PAGE * PAGE,
                    n => n.saturating_sub(PAGE),
                };
            }
            let down = lay.rect(first_x + 62.0, first_y + 34.0, 12.0, 12.0);
            hit |= ui::hit(down, true, input).clicked();
            if self.backgrnd_button(lay, 16, first_x + 62.0, first_y + 34.0, enabled, input) {
                panel.spell_first += PAGE;
                if panel.spell_first > last {
                    panel.spell_first = 0;
                }
            }
        } else {
            panel.spell_first = 0;
        }
        let click = input.mouse_pressed(MouseButton::Left) && enabled;
        for (row, line) in effects.iter().enumerate() {
            let row = list.len() + row;
            if row < panel.spell_first || row >= panel.spell_first + PAGE {
                continue;
            }
            let i = (row - panel.spell_first) as f32;
            self.draw_styled(
                view,
                &Style::nearest(1, Color::new(0.85, 0.85, 0.8, 1.0)),
                line,
                first_x + shift,
                first_y + shift + i * 7.0,
            );
        }
        for (row, &(spell, caster)) in list.iter().enumerate().skip(panel.spell_first).take(PAGE) {
            let i = (row - panel.spell_first) as f32;
            let def = self.game.content().rules.spells.get(spell).clone();
            let mut row_label = self.names.spell(def.num).to_string();
            let name_term = self.names.spell_term(def.num);
            if f4x_core::spell::city::CityEffect::SpellWard.is_in(&def) {
                row_label = self.text_with(
                    "city.spell_ward",
                    &Args::new().term("spell", name_term.clone()).text(
                        "wards",
                        self.game
                            .economy()
                            .city_wards(city)
                            .into_iter()
                            .map(|r| self.realm_alias(r))
                            .collect::<Vec<_>>()
                            .join(", "),
                    ),
                );
            }
            let ink = self.banner_ink(caster.0, &[222, 79, 127, 201, 211, 50]);
            self.draw_styled(
                view,
                &Style::inked(1, ink)
                    .effect(Effect::ShadowUp)
                    .edge(EDGE_ENCHANTMENT),
                &row_label,
                first_x + shift,
                first_y + shift + i * 7.0,
            );
            let rect = lay.rect(first_x, first_y + i * 7.0, 60.0, 7.0);
            let on_row = ui::hit(rect, true, input).hovered();
            hit |= click && on_row;
            if click && caster == HUMAN && on_row {
                panel.sell = Some(SellPrompt::TurnOff {
                    city,
                    spell,
                    name: self.names.spell_term(def.num),
                });
            }
        }
        hit
    }

    /// The title's size word: Outpost, Hamlet, Village, Town, City, or Capital for the
    /// wizard's fortress, as a term for a message that needs a form of the word.
    pub(crate) fn city_size_term(&self, city: hecs::Entity) -> f4x_lang::text::Term {
        let figures = self
            .game
            .economy()
            .city_economy(city)
            .map_or(0, |e| e.figures);
        self.size_term(figures, self.game.economy().is_fortress_city(city))
    }

    /// The name of a city's size: outpost, hamlet up to city, and capital for a fortress city.
    pub(crate) fn size_term(&self, figures: u32, fortress: bool) -> f4x_lang::text::Term {
        let words = crate::event_message::CITY_SIZE_WORDS;
        let class = f4x_core::city::conquest::city_size_class(&self.game.content().rules, figures);
        let key = if figures == 0 {
            words[0]
        } else if fortress {
            words[words.len() - 1]
        } else {
            words[(class as usize).min(words.len() - 1)]
        };
        self.names.word(key)
    }

    /// What the cityscape draws a city from. The player's own city is read from the game. Of
    /// another wizard's city it is only what the human may know: the report of the view
    /// (`PlayerView::city_report`, the same the AI reads), and nothing for a city not explored.
    fn city_data(&self, city: hecs::Entity) -> CityData {
        if self.game.economy().city_owner(city) == Some(HUMAN) {
            let at = self.city_position(city);
            return CityData {
                population: self.game.city_population(city).figures,
                buildings: self.game.city_buildings(city),
                // A building sold this turn keeps its place as rubble.
                sold: self.game.economy().sold_building(city),
                enchantments: self
                    .game
                    .spells()
                    .city_enchantments(city)
                    .into_iter()
                    .map(|(s, _)| s)
                    .collect(),
                race: self.game.city_race(city),
                fortress: self.game.economy().is_fortress_city(city),
                summoning_circle: self.game.wizard(HUMAN).and_then(|w| w.summon_at()) == Some(at),
            };
        }
        let Some(report) = PlayerView::new(&self.game, HUMAN).city_report(city) else {
            return CityData::default();
        };
        CityData {
            population: report.figures,
            buildings: report.buildings,
            sold: None,
            enchantments: report.enchantments.into_iter().map(|(s, _)| s).collect(),
            race: report.race,
            fortress: report.fortress,
            summoning_circle: report.summoning_circle,
        }
    }

    /// What the cityscape layout needs from a city.
    fn cityscape_info(&self, city: hecs::Entity, data: &CityData) -> crate::cityscape::CityInfo {
        use crate::cityscape as cs;
        let rules = &self.game.content().rules;
        let at = self.city_position(city);
        let icons = self.art.icons();
        let owned = || data.buildings.iter().copied().chain(data.sold);
        let buildings = owned()
            .filter(|id| {
                !icons.walls.contains_key(&id.num()) && !icons.waterfront.contains(&id.num())
            })
            .map(|id| (id.num(), rules.buildings.get(id).shape))
            .collect();
        let port = icons
            .waterfront
            .iter()
            .copied()
            .rfind(|&num| owned().any(|id| id.num() == num));
        // The circle and the fortress are facts of the city, the rest spells on it.
        let enchanted = |spell: u16| data.enchantments.iter().any(|s| s.num() == spell);
        let mut magic = Vec::new();
        let mut fortress = None;
        for c in &self.art.spells().city {
            match c.show {
                Show::SummoningCircle(entry) if data.summoning_circle => {
                    magic.push((cs::Cell::Circle(entry), 1));
                }
                Show::Fortress(entry) if data.fortress => fortress = Some(entry),
                Show::Building { entry, shape } if enchanted(c.spell) => {
                    magic.push((cs::Cell::Magic(entry), shape));
                }
                _ => {}
            }
        }
        let class = self.game.economy().terrain_class_at(at);
        let tree_houses = data
            .race
            .is_some_and(|r| rules.races.get(r).house_type == 1);
        cs::CityInfo {
            population: data.population,
            buildings,
            port,
            magic,
            fortress,
            many_trees: class == Some(f4x_core::map::terrain::TerrainClass::Forest) || tree_houses,
            many_rocks: matches!(
                class,
                Some(
                    f4x_core::map::terrain::TerrainClass::Mountains
                        | f4x_core::map::terrain::TerrainClass::Hills
                )
            ),
            seed: 0x2895 + u64::from(at.x) * u64::from(at.y),
        }
    }

    /// The city's picture: ground, water, hills, roads, then every cell from the back to the
    /// front (houses, trees, rocks, buildings), and the walls along the bottom.
    fn draw_city_buildings(
        &mut self,
        panel: &mut CityPanel,
        city: hecs::Entity,
        lay: Layout,
        input: &Input,
    ) {
        let over = self.draw_city_buildings_at(city, lay, 4.0, 100.0, input);
        if let Some(crate::cityscape::Cell::Building(i)) = over {
            if input.mouse_pressed(MouseButton::Left) && !self.choosing {
                self.start_sale(panel, city, i);
            }
        }
    }

    /// The same picture with its top-left corner at `(x0, y0)` (the enemy city screen's).
    pub(crate) fn draw_city_buildings_at(
        &mut self,
        city: hecs::Entity,
        lay: Layout,
        x0: f32,
        y0: f32,
        input: &Input,
    ) -> Option<crate::cityscape::Cell> {
        use crate::cityscape as cs;
        let view = Self::view(lay);
        let at = self.city_position(city);
        let myrror = at.plane == f4x_core::map::Plane::Myrror;
        let data = self.city_data(city);
        let shows = self.city_shows(&data);
        let draws = (get_time() * cs::DRAWS_PER_SECOND) as u64;
        let building_counter = cs::anim_counter(draws, 60);
        let water_counter = cs::anim_counter(draws, 84);
        let wall_counter = cs::anim_counter(draws, 60);
        // A building just finished fades in (ten steps), and one sold this turn is rubble.
        let mut fading: Option<(cs::Cell, u32)> = None;
        if let Some(mut b) = self.build_in {
            if b.city == city {
                let now = get_time();
                let steps = ((now - *b.started.get_or_insert(now)) * cs::DRAWS_PER_SECOND) as u32;
                if steps < 10 {
                    fading = Some((b.idx, steps * 10));
                    self.build_in = Some(b);
                } else {
                    self.build_in = None;
                }
            } else {
                self.build_in = None;
            }
        }
        let fades = |idx: cs::Cell| {
            fading
                .filter(|&(shown, _)| shown == idx)
                .map(|(_, percent)| percent)
        };
        // The ground is that of the first spell that changes it; the plain one is frame 4.
        let (frame, flies) = shows
            .iter()
            .find_map(|&(_, show)| match show {
                Show::Ground { frame, flies } => Some((frame, flies)),
                _ => None,
            })
            .unwrap_or((4, false));
        // Clip to the window.
        let r = lay.rect(x0, y0, 205.0, 96.0);
        let dpi = screen_dpi_scale();
        let _ = dpi;
        if !self.city_pic(lay, "cityscap", if myrror { 8 } else { 0 }, frame, x0, y0) {
            draw_rectangle(r.x, r.y, r.w, r.h, Color::new(0.35, 0.5, 0.3, 1.0));
        }
        // Water and high ground around the city.
        let (mut river, mut ocean, mut mountain, mut hills) = (false, false, false, false);
        if let Some(map) = self.game.map() {
            let grid = map.plane(at.plane);
            for dy in -1i32..=1 {
                for dx in -1i32..=1 {
                    let (x, y) = (at.x as i32 + dx, at.y as i32 + dy);
                    river |= grid.has_river(x, y);
                    let class = grid
                        .get(x, y)
                        .and_then(|t| self.game.content().terrains.get(t))
                        .map(|d| d.class);
                    ocean |= class == Some(f4x_core::map::terrain::TerrainClass::Ocean);
                    if dy <= 0 && !(dy == 0 && dx != 0) {
                        mountain |= class == Some(f4x_core::map::terrain::TerrainClass::Mountains);
                        hills |= class == Some(f4x_core::map::terrain::TerrainClass::Hills);
                    }
                }
            }
        }
        // The water is drawn over the ground more and more often, each time with the next
        // frame of its picture, so it seems to flow.
        let water = if river {
            Some(if myrror { 115 } else { 3 })
        } else if ocean {
            Some(if myrror { 116 } else { 4 })
        } else {
            None
        };
        if let Some(entry) = water {
            let frames = self.art.frames("cityscap", entry);
            for layer in 0..cs::water_layers(water_counter) {
                self.city_pic(
                    lay,
                    "cityscap",
                    entry,
                    cs::looped_frame(layer, frames),
                    x0,
                    y0,
                );
            }
        }
        // The sky or the land behind the city, unless it flies.
        if !flies {
            let spell_sky = shows.iter().find_map(|&(_, show)| match show {
                Show::Sky { arcanus, myrror: m } => Some(if myrror { m } else { arcanus }),
                _ => None,
            });
            let sky = if spell_sky.is_some() {
                spell_sky
            } else if mountain {
                Some(if myrror { 9 } else { 2 })
            } else if hills {
                Some(if myrror { 10 } else { 1 })
            } else {
                None
            };
            if let Some(entry) = sky {
                self.city_pic(lay, "cityscap", entry, 0, x0, y0);
            }
        }
        self.city_pic(lay, "cityscap", 5, 0, x0 + 2.0, y0 + 16.0);

        let info = self.cityscape_info(city, &data);
        let grid = cs::make_layout(&info);
        let house_type = data
            .race
            .map(|r| self.game.content().rules.races.get(r).house_type as usize)
            .unwrap_or(0);
        // Variants of houses, trees and rocks are drawn from the layout's own seed so they
        // stay put from frame to frame.
        let mut mouse_over: Option<cs::Cell> = None;
        let mut over_rubble = false;
        let rubble_of = data.sold.map(|b| {
            (
                cs::Cell::Building(b.num()),
                self.game.content().rules.buildings.get(b).shape,
            )
        });
        let silenced = shows.iter().find_map(|&(_, show)| match show {
            Show::OverReligious(entry) => Some(entry),
            _ => None,
        });
        for (row, cells) in grid.iter().enumerate().skip(1) {
            for (col, &cell) in cells.iter().enumerate() {
                let (cx, cy) = cs::cell_position(row, col);
                let (sx, sy) = (x0 + cx, y0 + cy);
                let pick = |n: usize, salt: usize| (row * 31 + col * 17 + salt) % n;
                match cell {
                    cs::Cell::House if sx < x0 + 195.0 => {
                        self.city_pic(
                            lay,
                            "cityscap",
                            25 + house_type * 5 + pick(5, 1),
                            0,
                            sx,
                            sy - 19.0,
                        );
                    }
                    cs::Cell::Tree => {
                        let shift = pick(3, 2) as f32 - 1.0;
                        self.city_pic(
                            lay,
                            "cityscap",
                            19 + pick(3, 3),
                            0,
                            sx + shift,
                            sy - 6.0 - shift,
                        );
                    }
                    cs::Cell::Rock => {
                        let shift = pick(3, 4) as f32 - 1.0;
                        self.city_pic(lay, "cityscap", 22 + pick(3, 5), 0, sx + shift, sy - 6.0);
                    }
                    idx => {
                        let Some((source, entry, up)) = self.city_sprite(idx) else {
                            continue;
                        };
                        let rect = lay.rect(sx, sy - up, 40.0, up + 1.0);
                        // A building sold this turn stays as rubble of its size.
                        if let Some((_, shape)) = rubble_of.filter(|&(i, _)| i == idx) {
                            let rubble = cs::rubble_picture(shape);
                            let frames = self.art.frames("cityscap", rubble);
                            let frame = cs::looped_frame(building_counter, frames);
                            self.city_pic(lay, "cityscap", rubble, frame, sx, sy - up);
                            over_rubble |= ui::hit(rect, true, input).hovered();
                            continue;
                        }
                        let frames = self.art.frames(&source, entry);
                        let frame = cs::looped_frame(building_counter, frames);
                        let fade = fades(idx);
                        match fade {
                            Some(percent) => self.city_pic_fading(
                                lay,
                                (&source, entry, frame),
                                (sx, sy - up),
                                percent,
                                draws,
                            ),
                            None => {
                                self.city_pic(lay, &source, entry, frame, sx, sy - up);
                            }
                        }
                        // Evil Presence darkens the religious buildings.
                        let rules = &self.game.content().rules;
                        let darkened = matches!(idx, cs::Cell::Building(n) if rules.buildings.iter().any(|(b, d)| b.num() == n && d.tags.contains(&f4x_def::rules::BuildingTag::Religious)));
                        if let Some(pic) = silenced.filter(|_| darkened) {
                            let frames = self.art.frames("cityscap", pic);
                            let frame = cs::looped_frame(building_counter, frames);
                            match fade {
                                Some(percent) => self.city_pic_fading(
                                    lay,
                                    ("cityscap", pic, frame),
                                    (sx, sy - up),
                                    percent,
                                    draws,
                                ),
                                None => {
                                    self.city_pic(lay, "cityscap", pic, frame, sx, sy - up);
                                }
                            }
                        }
                        if ui::hit(rect, true, input).hovered() {
                            mouse_over = Some(idx);
                        }
                    }
                }
            }
        }
        // Walls along the front.
        let walls = self.game.city_buildings(city).iter().find_map(|&id| {
            let entry = *self.art.icons().walls.get(&id.num())?;
            Some((id.num(), entry))
        });
        if let Some((num, entry)) = walls {
            match fades(cs::Cell::Building(num)) {
                Some(percent) => self.city_pic_fading(
                    lay,
                    ("cityscap", entry, 0),
                    (x0, y0 + 82.0),
                    percent,
                    draws,
                ),
                None => {
                    self.city_pic(lay, "cityscap", entry, 0, x0, y0 + 82.0);
                }
            }
        }
        // The wards and spells that guard the city, along the bottom, and its magic walls.
        let wards = self.game.economy().city_wards(city);
        for &(realm, left) in cs::REALM_WARDS {
            let role = Role::Ward(realm.to_string());
            if wards.iter().any(|&w| self.realm_alias(w) == realm) {
                if let Some((file, entry)) = self.art.shared_picture(&role) {
                    self.city_pic(lay, &file, entry, 0, x0 + left, y0 + cs::WARD_ROW);
                }
            }
        }
        for &(spell, show) in &shows {
            if let Show::Row(left) = show {
                if let Some((file, entry)) = self.art.spell_picture(spell, &Role::CityIcon) {
                    let left = f32::from(left);
                    self.city_pic(lay, &file, entry, 0, x0 + left, y0 + cs::WARD_ROW);
                }
            }
        }
        // Wall of Stone is not drawn (it makes the city walls).
        for &(_, show) in &shows {
            if let Show::Wall(entry) = show {
                let frames = self.art.frames("cityscap", entry);
                let frame = cs::looped_frame(wall_counter, frames);
                self.city_pic(lay, "cityscap", entry, frame, x0, y0 + 84.0);
            }
        }
        clip(None);

        // The name of the building under the mouse.
        self.help_ui.building = None;
        let name = match mouse_over {
            Some(cs::Cell::Fortress(_)) => Some(self.text("city.fortress")),
            Some(cs::Cell::Circle(_)) => Some(self.text("city.summoning_circle")),
            None if over_rubble => Some(self.text("city.destroyed")),
            Some(cs::Cell::Building(i)) => self.game.content().rules.buildings.by_num(i).map(|b| {
                // A right-click on it opens its help topic.
                self.help_ui.building = b.help;
                self.names.building(b.num).to_string()
            }),
            _ => None,
        };
        if let Some(n) = name {
            self.draw_styled(
                view,
                &Style::set(
                    1,
                    if mouse_over.is_none() && over_rubble {
                        2
                    } else {
                        0
                    },
                )
                .effect(Effect::Outline)
                .center(),
                &n,
                x0 + 102.0,
                y0 + 84.0,
            );
        }
        mouse_over
    }

    /// The 5x5 worked area at original tile size, drawn as the map is (`City_Screen_Draw_Map`):
    /// terrain, resources and roads, the corners shaded, the cities on it, and a mark on the squares another city
    /// of the player also works.
    fn draw_city_area(&mut self, page: &mut CityPage, lay: Layout, input: &Input) {
        let city = page.city;
        let at = self.city_position(city);
        let Some(map) = self.game.map() else {
            return;
        };
        let (width, height) = (map.width() as i32, map.height() as i32);
        let area: Vec<_> = self.game.economy().city_area(at);
        let tile = vec2(TILE_W * lay.scale, TILE_H * lay.scale);
        let anim = (get_time() * 4.0) as usize;
        // A click on the map shows or hides each square's food and production.
        let map = lay.rect(215.0, 4.0, 5.0 * TILE_W, 5.0 * TILE_H);
        if ui::hit(map, !self.choosing, input).clicked() {
            page.area_figures = !page.area_figures;
        }
        for dy in -2i32..=2 {
            for dx in -2i32..=2 {
                let corner = !f4x_core::city::economy::in_area(dx, dy);
                let (x, y) = ((at.x as i32 + dx).rem_euclid(width), at.y as i32 + dy);
                let (cx, cy) = (
                    215.0 + (dx + 2) as f32 * TILE_W,
                    4.0 + (dy + 2) as f32 * TILE_H,
                );
                let r = lay.rect(cx, cy, TILE_W, TILE_H);
                if !(0..height).contains(&y) {
                    draw_rectangle(r.x, r.y, r.w, r.h, BLACK);
                    continue;
                }
                crate::map_draw::draw_square(
                    &self.game,
                    &mut self.art,
                    at.plane,
                    x as u32,
                    y as u32,
                    r.x,
                    r.y,
                    tile,
                    anim,
                );
                if corner {
                    // The corners are shaded (`Gradient_Fill` with a remap block).
                    draw_rectangle(r.x, r.y, r.w, r.h, Color::new(0.0, 0.0, 0.0, 0.5));
                    continue;
                }
                let square = Position {
                    plane: at.plane,
                    x: x as u32,
                    y: y as u32,
                };
                if let Some(here) = self.game.economy().city_at(square) {
                    crate::map_draw::draw_city(&self.game, &mut self.art, here, r.x, r.y, tile);
                }
                let shared = area
                    .iter()
                    .any(|(p, shared)| *shared && p.x == x as u32 && p.y == y as u32);
                if shared {
                    self.city_pic(lay, "backgrnd", 0, 0, cx + 7.0, cy + 4.0);
                }
                if page.area_figures {
                    // Everything comes from the economy's own per-square yield, so the map
                    // shows what the city counts: shared squares halved, corruption, minerals.
                    let sq = self.game.map().and_then(|m| {
                        let eco = self.game.economy();
                        let ctx = eco.square_ctx(city)?;
                        Some(eco.square_yield(m.plane(at.plane), x, y, shared, ctx))
                    });
                    let Some(sq) = sq else {
                        continue;
                    };
                    if sq.spoiled {
                        // Corrupted land gives nothing: tint it and show no figures.
                        draw_rectangle(r.x, r.y, r.w, r.h, Color::new(0.5, 0.0, 0.1, 0.35));
                        continue;
                    }
                    // Food as stacked bread, a part of a loaf in quarters like a clock face; production
                    // as one hammer for each percent; a mine's gold or mana (never both) as
                    // a third row, which squeezes the rows closer.
                    let special = if sq.gold > HalfInt::ZERO {
                        Some((42, sq.gold))
                    } else if sq.mana > HalfInt::ZERO {
                        Some((43, sq.mana))
                    } else {
                        None
                    };
                    let (food_y, prod_y, special_y) = if special.is_some() {
                        (0.0, 5.0, 10.0)
                    } else {
                        (1.0, 9.0, 0.0)
                    };
                    let food = sq.terrain_food + sq.wild_food;
                    self.draw_icon_stack(
                        lay,
                        40,
                        food.floor(),
                        food.raw().rem_euclid(4),
                        cx + 1.0,
                        cy + food_y,
                    );
                    self.draw_icon_stack(lay, 41, sq.production, 0, cx + 1.0, cy + prod_y);
                    if let Some((entry, amount)) = special {
                        self.draw_icon_stack(
                            lay,
                            entry,
                            amount.floor(),
                            if amount.is_whole() { 0 } else { 2 },
                            cx + 1.0,
                            cy + special_y,
                        );
                    }
                }
            }
        }
    }

    /// The garrison list's rows (five units each) that fit: the list scrolls by a row.
    const GARRISON_ROWS: usize = 2;

    /// The most rows the garrison list can be scrolled down by.
    fn garrison_last_row(&self, city: hecs::Entity) -> usize {
        let units = self.game.units().units_at(self.city_position(city)).len();
        units.div_ceil(5).saturating_sub(Self::GARRISON_ROWS)
    }

    /// The two arrows in the list's heading row: where they are, up first.
    fn garrison_arrows(lay: Layout) -> [Rect; 2] {
        [
            lay.rect(GARRISON.0 + 80.0, GARRISON.1 - 9.0, 8.0, 7.0),
            lay.rect(GARRISON.0 + 92.0, GARRISON.1 - 9.0, 8.0, 7.0),
        ]
    }

    /// The mouse wheel over the list, or a click on one of its arrows, scrolls it by a row.
    fn scroll_garrison(&mut self, city: hecs::Entity, lay: Layout, input: &Input) {
        let last = self.garrison_last_row(city);
        self.garrison_row = self.garrison_row.min(last);
        let area = lay.rect(GARRISON.0, GARRISON.1, 110.0, 36.0);
        let [up, down] = Self::garrison_arrows(lay);
        let wheel = input.mouse_wheel().1;
        let over = ui::hit(area, true, input).hovered();
        if (over && wheel > 0.0) || ui::hit(up, true, input).clicked() {
            self.garrison_row = self.garrison_row.saturating_sub(1);
        }
        if (over && wheel < 0.0) || ui::hit(down, true, input).clicked() {
            self.garrison_row = (self.garrison_row + 1).min(last);
        }
    }

    /// For the screenshot check (`--city --crowd`): fourteen units in the first city, and the
    /// garrison list scrolled down a row.
    pub fn crowd_first_city(&mut self) {
        let Some((_, at)) = self
            .game
            .economy()
            .cities()
            .into_iter()
            .find(|(c, ..)| self.game.economy().city_owner(*c) == Some(HUMAN))
            .map(|(c, _, p)| (c, p))
        else {
            return;
        };
        let kind = self
            .game
            .content()
            .rules
            .units
            .defs()
            .iter()
            .find(|d| d.kind == f4x_def::rules::UnitKind::Normal && d.race.is_some())
            .map(|d| f4x_def::rules::UnitId::new(d.num));
        if let Some(kind) = kind {
            for _ in 0..14 {
                self.game.world_mut().spawn_unit(HUMAN, at, kind);
            }
        }
        self.garrison_row = 1;
    }

    /// The garrison's unit squares and the unit on each (the rows that are shown).
    fn garrison_cells(&self, city: hecs::Entity, lay: Layout) -> Vec<(Rect, hecs::Entity)> {
        let at = self.city_position(city);
        self.game
            .units()
            .units_at(at)
            .into_iter()
            .skip(self.garrison_row * 5)
            .take(Self::GARRISON_ROWS * 5)
            .enumerate()
            .map(|(i, u)| {
                let (col, row) = ((i % 5) as f32, (i / 5) as f32);
                let (x, y) = (GARRISON.0 + col * 20.0, GARRISON.1 + row * 17.0);
                (lay.rect(x, y, 20.0, 18.0), u)
            })
            .collect()
    }

    /// The units in the city on their banner backgrounds (`City_Screen_Draw_Garrison_Window`),
    /// five to a row; the ones picked (by a click) have a gold frame.
    fn draw_city_garrison(&mut self, city: hecs::Entity, city_lay: Layout) {
        let at = self.city_position(city);
        let lay = crate::frame::Layout::new();
        let all = self.game.units().units_at(at);
        if all.len() > Self::GARRISON_ROWS * 5 {
            let [up, down] = Self::garrison_arrows(city_lay);
            let last = self.garrison_last_row(city);
            for (r, pointing_up) in [(up, true), (down, false)] {
                let live = if pointing_up {
                    self.garrison_row > 0
                } else {
                    self.garrison_row < last
                };
                let shade = if live {
                    GOLD
                } else {
                    Color::new(0.4, 0.35, 0.3, 1.0)
                };
                let (l, m, t) = (r.x, r.x + r.w / 2.0, r.x + r.w);
                if pointing_up {
                    draw_triangle(vec2(l, r.y + r.h), vec2(t, r.y + r.h), vec2(m, r.y), shade);
                } else {
                    draw_triangle(vec2(l, r.y), vec2(t, r.y), vec2(m, r.y + r.h), shade);
                }
            }
        }
        for (i, u) in all
            .into_iter()
            .skip(self.garrison_row * 5)
            .take(Self::GARRISON_ROWS * 5)
            .enumerate()
        {
            let spot = (
                GARRISON.0 + (i % 5) as f32 * 20.0,
                GARRISON.1 + (i / 5) as f32 * 17.0,
            );
            self.draw_unit_picture(&lay, u, spot, true, WHITE);
            if self.selection.contains(&u) {
                let frame = lay.rect((spot.0, spot.1, 20.0, 18.0));
                draw_rectangle_lines(frame.x, frame.y, frame.w, frame.h, 2.0, GOLD);
            }
        }
    }

    /// The progress as coins, ten production points to a coin and ten coins to a row: the full
    /// coin (`backgrnd` 12) for each ten made, the empty one (11) for the rest, and half a coin
    /// cut off for a partial one (`City_Screen_Draw_Production_Coins`).
    fn draw_production_coins(
        &mut self,
        lay: Layout,
        progress: f4x_def::half_int::HalfInt,
        cost: u32,
    ) {
        let progress = progress.floor().max(0) as u32;
        let (mut per_row, mut space) = (10u32, 5.0f32);
        let coins = (cost / 10).max(1);
        if coins > 50 {
            (per_row, space) = (20, 2.0);
        }
        let (whole, part) = (progress / 10, progress % 10);
        for k in 0..coins {
            let x = 262.0 + (k % per_row) as f32 * space;
            let y = 151.0 + (k / per_row) as f32 * 6.0;
            if k < whole {
                self.city_pic(lay, "backgrnd", 12, 0, x, y);
            } else {
                self.city_pic(lay, "backgrnd", 11, 0, x, y);
                if k == whole && part > 0 {
                    // The left part of the full coin over the empty one.
                    if let Some(tex) = self.art.picture("backgrnd", 12, 0).cloned() {
                        let width = (part / 2) as f32;
                        let at = lay.rect(x, y, width, crate::resolution::logical_h(&tex));
                        draw_texture_ex(
                            &tex,
                            at.x,
                            at.y,
                            WHITE,
                            DrawTextureParams {
                                dest_size: Some(vec2(
                                    at.w,
                                    crate::resolution::logical_h(&tex) * lay.scale,
                                )),
                                source: Some(crate::resolution::pixel_rect(Rect::new(
                                    0.0,
                                    0.0,
                                    width,
                                    crate::resolution::logical_h(&tex),
                                ))),
                                ..Default::default()
                            },
                        );
                    }
                }
            }
        }
    }

    /// Half of a `backgrnd` icon: its right half (half a food, half a loaf).
    pub(crate) fn draw_half_icon(&mut self, entry: usize, screen: (f32, f32), scale: f32) {
        self.draw_part_icon(entry, screen, scale, 2);
    }

    /// A part of a `backgrnd` icon, cut like a clock face and never along a diagonal, so that the
    /// pixels stay square: 1 quarter is the top right quarter, 2 the right half, 3 all but the
    /// top left quarter. The cuts fall on whole pixels.
    pub(crate) fn draw_part_icon(
        &mut self,
        entry: usize,
        screen: (f32, f32),
        scale: f32,
        quarters: i32,
    ) {
        let Some(tex) = self.art.picture("backgrnd", entry, 0).cloned() else {
            return;
        };
        let (w, h) = (
            crate::resolution::logical_w(&tex) * scale,
            crate::resolution::logical_h(&tex) * scale,
        );
        let (tw, th) = (tex.width(), tex.height());
        let (mid_x, mid_y) = ((tw / 2.0).round(), (th / 2.0).round());
        let (dest_mid_x, dest_mid_y) = ((w * mid_x / tw).round(), (h * mid_y / th).round());
        // The quadrants in the order they fill: top right, bottom right, bottom left.
        let quadrants = [(true, false), (true, true), (false, true)];
        for &(right, bottom) in quadrants.iter().take(quarters.clamp(0, 3) as usize) {
            let (sx, sw) = if right {
                (mid_x, tw - mid_x)
            } else {
                (0.0, mid_x)
            };
            let (sy, sh) = if bottom {
                (mid_y, th - mid_y)
            } else {
                (0.0, mid_y)
            };
            let (dx, dw) = if right {
                (dest_mid_x, w - dest_mid_x)
            } else {
                (0.0, dest_mid_x)
            };
            let (dy, dh) = if bottom {
                (dest_mid_y, h - dest_mid_y)
            } else {
                (0.0, dest_mid_y)
            };
            draw_texture_ex(
                &tex,
                screen.0 + dx,
                screen.1 + dy,
                WHITE,
                DrawTextureParams {
                    dest_size: Some(vec2(dw, dh)),
                    source: Some(Rect::new(sx, sy, sw, sh)),
                    ..Default::default()
                },
            );
        }
    }

    /// `whole` icons of `backgrnd` entry `entry` in a row that overlaps as far as it must to fit
    /// the 18 pixels of a square, and a part icon (`quarters` of 0 to 3 quarters, `draw_part_icon`) after them.
    fn draw_icon_stack(
        &mut self,
        lay: Layout,
        entry: usize,
        whole: i32,
        quarters: i32,
        x: f32,
        y: f32,
    ) {
        let Some(tex) = self.art.picture("backgrnd", entry, 0).cloned() else {
            return;
        };
        let slots = whole.max(0) + i32::from(quarters > 0);
        if slots == 0 {
            return;
        }
        let step = if slots > 1 {
            ((18.0 - crate::resolution::logical_w(&tex)) / (slots - 1) as f32)
                .clamp(0.5, crate::resolution::logical_w(&tex))
        } else {
            0.0
        };
        for k in 0..slots {
            let at = lay.rect(x + k as f32 * step, y, 0.0, 0.0);
            let (w, h) = (
                crate::resolution::logical_w(&tex) * lay.scale,
                crate::resolution::logical_h(&tex) * lay.scale,
            );
            if quarters > 0 && k == slots - 1 {
                let screen = lay.rect(x + k as f32 * step, y, 0.0, 0.0);
                self.draw_part_icon(entry, (screen.x, screen.y), lay.scale, quarters);
            } else {
                draw_texture_ex(
                    &tex,
                    at.x,
                    at.y,
                    WHITE,
                    DrawTextureParams {
                        dest_size: Some(vec2(w, h)),
                        ..Default::default()
                    },
                );
            }
        }
    }

    /// A `cityscap` picture centred in the 44 by 31 pixels at (215, 147).
    fn draw_centred_building(&mut self, lay: Layout, source: &str, entry: usize) {
        let Some(size) = self
            .art
            .picture(source, entry, 0)
            .map(crate::resolution::logical_size)
        else {
            return;
        };
        let x = 215.0 + ((44.0 - size.x) / 2.0).floor();
        let y = 147.0 + ((31.0 - size.y) / 2.0).floor();
        self.city_pic(lay, source, entry, 0, x, y);
    }

    /// What is being made, in the window's corner (`City_Screen_Draw2__WIP`): a unit's figures on
    /// a diamond, a building's picture from the cityscape centred in 44 by 31 pixels.
    fn draw_product_picture(&mut self, lay: Layout, city: hecs::Entity, item: ProductionItem) {
        match item {
            ProductionItem::Unit(id) => {
                let def = self.game.content().rules.units.get(id).clone();
                let Some(ty) = self.art.unit_row(def.num) else {
                    return;
                };
                let ships = def
                    .stats
                    .get(&f4x_def::rules::Stat::Transport)
                    .is_some_and(|&t| t > 0);
                if ships {
                    self.city_pic(lay, "unitview", 34, 0, 219.0, 157.0);
                } else {
                    self.city_pic(lay, "cityscap", 103, 0, 218.0, 144.0);
                }
                let figures = def
                    .stats
                    .get(&f4x_def::rules::Stat::Figures)
                    .map_or(1, |v| v.floor());
                let banner = self.banner_index(HUMAN.0);
                self.draw_figures(
                    &crate::frame::Layout::new(),
                    ty,
                    figures.max(1) as usize,
                    banner,
                    224.0,
                    136.0,
                );
            }
            ProductionItem::Building(id) => {
                if let Some((source, entry)) = self.building_picture(id.num()) {
                    self.draw_centred_building(lay, &source, entry);
                }
            }
            ProductionItem::TradeGoods => self.draw_centred_building(lay, "cityscap", 41),
            ProductionItem::Housing => {
                let house_type = self.game.city_race(city).map_or(0, |r| {
                    self.game.content().rules.races.get(r).house_type as usize
                });
                self.draw_centred_building(lay, "cityscap", 42 + house_type.min(2));
            }
        }
    }

    fn draw_city_production(&mut self, page: &mut CityPage, lay: Layout, input: &Input) {
        let city = page.city;
        let prod = self.game.economy().city_production(city);
        let eco = self.game.economy().city_economy(city).unwrap_or_default();
        let view = Self::view(lay);
        match prod.item {
            Some(item) => {
                let name = self.item_name(item);
                // The name wraps in 44 pixels and its last line is at y 179.
                let lines = self.bm_wrap(1, &name, 44.0);
                let top = 179.0 - 6.0 * lines.len().saturating_sub(1) as f32;
                for (i, line) in lines.iter().enumerate() {
                    self.draw_styled(
                        view,
                        &Style::set(1, 0).effect(Effect::ShadowUp).edge(EDGE_PRODUCT),
                        line,
                        216.0,
                        top + 6.0 * i as f32,
                    );
                }
                let cost = self.game.economy().item_cost(city, item);
                if cost > 0 {
                    let remaining = (f4x_def::half_int::HalfInt::from_int(cost as i32)
                        - prod.progress)
                        .max(f4x_def::half_int::HalfInt::ZERO);
                    if eco.production > f4x_def::half_int::HalfInt::ZERO {
                        // A turn at least: a surplus may cover the whole cost already.
                        let turns = (remaining.raw() as u32)
                            .div_ceil(eco.production.raw() as u32)
                            .max(1);
                        self.draw_styled(
                            view,
                            &Style::city_figures().right(),
                            &turns.to_string(),
                            286.0,
                            140.0,
                        );
                        let word = self.text_with("city.turns", &Args::new().count("n", turns));
                        self.draw_styled(view, &Style::city_figures(), &word, 291.0, 140.0);
                    }
                    self.draw_production_coins(lay, prod.progress, cost);
                } else {
                    // Trade goods and housing cover the coins with their description
                    // (`proddescr_tradegoods`, `proddescr_housing`).
                    self.city_pic(lay, "backgrnd", 13, 0, 260.0, 149.0);
                    let text = if item == ProductionItem::TradeGoods {
                        self.text("city.converts_to_gold")
                    } else {
                        self.text("city.increases_growth")
                    };
                    for (i, line) in self.bm_wrap(0, &text, 50.0).iter().enumerate() {
                        self.draw_styled(
                            view,
                            &Style::set(0, 0).effect(Effect::ShadowUp).edge(EDGE_PRODUCT),
                            line,
                            262.0,
                            159.0 + 6.0 * i as f32,
                        );
                    }
                }
                self.draw_product_picture(lay, city, item);
            }
            None => {
                self.draw_styled(
                    view,
                    &Style::nearest(3, GRAY).center(),
                    &self.text("city.nothing"),
                    246.0,
                    177.0,
                );
            }
        }
        let gold = self
            .game
            .player(crate::view::HUMAN)
            .map_or(f4x_def::half_int::HalfInt::ZERO, |p| p.treasury().gold);
        let price = self.game.economy().buy_cost(city);
        // Clickable whenever the item can be bought; too little gold is answered with a box.
        if self.city_wood_button(
            lay,
            Wood::Buy,
            214.0,
            188.0,
            price.is_some() && !self.choosing,
            input,
        ) {
            if let (Some(price), Some(item)) = (price, prod.item) {
                page.panel.sell = Some(if price <= gold {
                    let name = self.item_term(item);
                    SellPrompt::Buy { city, name, price }
                } else {
                    SellPrompt::Refused(self.text("sell.not_enough_gold"))
                });
            }
        }
        if self.city_wood_button(lay, Wood::Change, 247.0, 188.0, !self.choosing, input) {
            self.open_production(page);
        }
        if self.city_wood_button(lay, Wood::Ok, 286.0, 188.0, !self.choosing, input) {
            self.screen = Screen::Map;
        }
    }

    /// One of the wooden buttons (Buy, Change, OK); true when clicked.
    fn city_wood_button(
        &mut self,
        lay: Layout,
        which: Wood,
        x: f32,
        y: f32,
        enabled: bool,
        input: &Input,
    ) -> bool {
        let lay = crate::frame::Layout {
            scale: lay.scale,
            origin: vec2(lay.ox, lay.oy),
        };
        self.draw_wood_button(&lay, which, (x, y), enabled, input)
    }

    /// One of the original's two-frame buttons from `backgrnd.lbx`; true when clicked.
    fn backgrnd_button(
        &mut self,
        lay: Layout,
        entry: usize,
        x: f32,
        y: f32,
        enabled: bool,
        input: &Input,
    ) -> bool {
        let lay = crate::frame::Layout {
            scale: lay.scale,
            origin: vec2(lay.ox, lay.oy),
        };
        let look = (enabled, Disabled::Fade(0.45));
        self.pic_button(&lay, ("backgrnd", entry), (x, y), look, input)
    }
}

/// 17930 as "17,930".
fn thousands(n: u32) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use f4x_def::testdir::TestResult;

    #[test]
    fn a_city_is_named_by_the_size_row_its_citizens_reach_and_a_fortress_by_the_last_word(
    ) -> TestResult {
        let mut app = App::for_test();
        let words = crate::event_message::CITY_SIZE_WORDS;
        let from = app.game.content().rules.config.city_size_from.clone();
        // The rows of `rules.ron` and the words of the text files stay in step: one word for an
        // outpost and one for each row.
        assert_eq!(words.len(), from.len() + 1);
        let word = |app: &App, class: usize| app.names.word(words[class]).text;
        let capital = app
            .game
            .economy()
            .cities()
            .first()
            .map(|c| c.0)
            .ok_or("the new game has no city")?;
        assert_eq!(
            app.city_size_term(capital).text,
            word(&app, words.len() - 1)
        );
        let at = app.city_position(capital);
        let at = Position { x: at.x + 3, ..at };
        let city = app
            .game
            .scenario_found_city(HUMAN, at, "Testville", None, 0);
        app.game.scenario_set_citizens(city, 0);
        assert_eq!(app.city_size_term(city).text, word(&app, 0), "an outpost");
        for (row, &figures) in from.iter().enumerate() {
            app.game.scenario_set_citizens(city, figures);
            assert_eq!(
                app.city_size_term(city).text,
                word(&app, row + 1),
                "{figures} figures"
            );
            app.game.scenario_set_citizens(city, figures - 1);
            assert_eq!(
                app.city_size_term(city).text,
                word(&app, row),
                "{figures} figures less one"
            );
        }
        let last = from.last().copied().ok_or("no size rows")?;
        app.game.scenario_set_citizens(city, last + 20);
        assert_eq!(app.city_size_term(city).text, word(&app, words.len() - 1));
        Ok(())
    }
}
