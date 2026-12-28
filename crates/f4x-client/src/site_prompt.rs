//! The boxes of a guarded site (ReMoM `Lair.c`).

use crate::font::{rgb, Ink, Style};
use crate::font_ramp;
use crate::gfx::{draw_texture_ex, get_time};
use crate::input::Input;
use crate::text::{Args, Term, Texts};
use f4x_core::feature::lair::Loot;
use f4x_core::map::Position;
use f4x_core::world::Command;
use f4x_def::rules::Realm;
use macroquad::prelude::*;

use crate::audio::{music, Track};
use crate::frame::Layout;
use crate::modal::{keep, kind, Modal};
use crate::view::{App, Screen};

const SLIDE_PER_SECOND: f64 = 8.0;

#[derive(Debug, Clone)]
pub enum SiteNotice {
    Ask {
        units: Vec<hecs::Entity>,
        to: Position,
        text: String,
        site: u16,
    },
    Found {
        text: String,
        site: u16,
    },
    Treasure {
        text: String,
    },
}

impl Modal for SiteNotice {
    fn kind(&self) -> &'static str {
        kind::SITE
    }
    fn music(&self) -> Option<Track> {
        Some(Track::piece(music::SITE_DISCOVERY))
    }
    fn frame(self: Box<Self>, app: &mut App, input: &Input) -> Option<Box<dyn Modal>> {
        keep(app.site_notice_frame(*self, input))
    }
}

pub(crate) fn found_text(
    texts: &Texts,
    site: u16,
    guards: Option<(Term, u32)>,
    wording: u32,
) -> String {
    let found = texts.get(&format!("site.found.{site}"), &Args::new());
    let Some((unit, figures)) = guards else {
        return found;
    };
    let args = Args::new()
        .text("found", found)
        .term("unit", unit)
        .text(
            "site",
            texts.get(&format!("site.name.{site}"), &Args::new()),
        )
        .count("figures", figures)
        .count("wording", wording);
    texts.get("site.ask", &args)
}

fn kind_key(kind: f4x_def::rules::ItemKind) -> &'static str {
    use f4x_def::rules::ItemKind as K;
    match kind {
        K::Sword => "site.item.sword",
        K::Mace => "site.item.mace",
        K::Axe => "site.item.axe",
        K::Bow => "site.item.bow",
        K::Staff => "site.item.staff",
        K::Wand => "site.item.wand",
        K::Misc => "site.item.jewelry",
        K::Vial => "site.item.vial",
        K::Shield => "site.item.shield",
        K::Chainmail => "site.item.chainmail",
        K::Platemail => "site.item.platemail",
    }
}

pub(crate) fn treasure_text(
    texts: &Texts,
    loot: &Loot,
    spell: Option<Term>,
    books: &[Term],
    retorts: &[Term],
    item_kinds: &[f4x_def::rules::ItemKind],
) -> String {
    let none = Args::new();
    let mut parts: Vec<String> = Vec::new();
    if loot.gold > 1 {
        parts.push(texts.get("site.gold", &Args::new().count("n", loot.gold)));
    }
    if loot.mana > 1 {
        parts.push(texts.get("site.mana", &Args::new().count("n", loot.mana)));
    }
    if loot.prisoner {
        parts.push(texts.get("site.prisoner", &none));
    }
    if let Some(spell) = spell {
        parts.push(texts.get("site.spell", &Args::new().term("spell", spell)));
    }
    let mut realms: Vec<&Term> = Vec::new();
    for realm in books {
        if !realms.contains(&realm) {
            realms.push(realm);
        }
    }
    for realm in realms {
        let n = books.iter().filter(|r| *r == realm).count();
        let args = Args::new().count("n", n).term("realm", realm.clone());
        parts.push(texts.get("site.books", &args));
    }
    for retort in retorts {
        parts.push(texts.get("site.retort", &Args::new().term("retort", retort.clone())));
    }
    for &kind in item_kinds {
        parts.push(texts.get(kind_key(kind), &none));
    }
    if parts.is_empty() {
        return texts.get("site.nothing", &none);
    }
    texts.get("site.treasure", &Args::new().list("things", parts))
}

const BOX_X: f32 = 68.0;
const TEXT_WIDTH: f32 = 166.0;
const PICTURE_CLEAR: (f32, f32) = (49.0, 45.0);

impl App {
    fn lair_wording(&self, guards: &Option<(Term, u32)>) -> u32 {
        guards.as_ref().map_or(0, |(_, figures)| {
            self.game.content().rules.lairs.wording(*figures)
        })
    }

    pub(crate) fn site_encounter(&mut self, units: Vec<hecs::Entity>, to: Position) {
        let Some(lair) = self.game.economy().lair_at(to) else {
            return;
        };
        let site = lair.site.num();
        let first = lair.guards.first().map(|&(id, _)| {
            let unit = self.game.content().rules.units.get(id);
            let figures = unit
                .stats
                .get(&f4x_def::rules::Stat::Figures)
                .map(|v| v.floor());
            (self.names.unit_term(unit.num), figures.unwrap_or(1) as u32)
        });
        let wording = self.lair_wording(&first);
        let text = found_text(&self.texts, site, first, wording);
        self.modals.enqueue(SiteNotice::Ask {
            units,
            to,
            text,
            site,
        });
    }

    pub(crate) fn site_cleared(
        &mut self,
        site: f4x_core::map::FeatureId,
        guarded: bool,
        loot: &Loot,
    ) {
        let kind = site.num();
        if !guarded {
            self.modals.enqueue(SiteNotice::Found {
                text: found_text(&self.texts, kind, None, 0),
                site: kind,
            });
        }
        let spell = loot.spell.map(|s| {
            self.names
                .spell_term(self.game.content().rules.spells.get(s).num)
        });
        let retorts: Vec<Term> = loot.retorts.iter().map(|&r| self.retort_term(r)).collect();
        let books: Vec<Term> = loot
            .books
            .iter()
            .map(|&r| self.names.realm_term(r))
            .collect();
        let kinds: Vec<_> = loot.items.iter().map(|i| i.kind).collect();
        let text = treasure_text(&self.texts, loot, spell, &books, &retorts, &kinds);
        self.modals.enqueue(SiteNotice::Treasure { text });
        if !loot.items.is_empty() {
            self.item_pool_pending = true;
        }
    }

    pub fn open_test_site(&mut self, kind: &str) {
        let features = &self.game.content().features;
        let is_tower = |site| {
            features
                .try_get(site)
                .is_some_and(|f| f.kind == f4x_def::feature::FeatureKind::Tower)
        };
        let Some(lair) = self
            .game
            .economy()
            .lairs()
            .into_iter()
            .find(|l| l.intact && !l.guards.is_empty() && !is_tower(l.site))
        else {
            return;
        };
        let to = lair.pos;
        self.center_on(to);
        let site = lair.site.num();
        match kind {
            "ask" => {
                let first = lair.guards.first().map(|&(id, _)| {
                    (
                        self.names
                            .unit_term(self.game.content().rules.units.get(id).num),
                        1,
                    )
                });
                let wording = self.lair_wording(&first);
                let text = found_text(&self.texts, site, first, wording);
                self.modals.enqueue(SiteNotice::Ask {
                    units: Vec::new(),
                    to,
                    text,
                    site,
                });
            }
            "found" => self.modals.enqueue(SiteNotice::Found {
                text: found_text(&self.texts, site, None, 0),
                site,
            }),
            _ => {
                let loot = Loot {
                    gold: 120,
                    mana: 30,
                    prisoner: true,
                    books: vec![Realm::Nature],
                    ..Loot::default()
                };
                self.site_cleared(lair.site, true, &loot);
            }
        }
    }

    pub(crate) fn open_test_warning(&mut self) {
        self.item_pool_pending = true;
        self.item_pool_warning = true;
    }

    pub(crate) fn item_pool_frame(&mut self, input: &Input) -> bool {
        if self.game.in_battle()
            || !matches!(self.screen, Screen::Map)
            || !self.item_pool_pending
            || self.modals.has(crate::modal::kind::EVENT)
            || !self.game.offers(crate::view::HUMAN).is_empty()
        {
            return false;
        }
        if self.item_pool_warning {
            if self.hero_died_warning(input) {
                self.item_pool_warning = false;
            }
            return true;
        }
        self.item_pool_pending = false;
        self.open_item_screen();
        true
    }

    pub(crate) fn site_notice_frame(
        &mut self,
        notice: SiteNotice,
        input: &Input,
    ) -> Option<SiteNotice> {
        let lay = Layout::new();
        let answer = match &notice {
            SiteNotice::Ask { text, site, .. } => {
                self.confirm_site_box(&lay, text, *site, true, input)
            }
            SiteNotice::Found { text, site } => {
                self.confirm_site_box(&lay, text, *site, false, input)
            }
            SiteNotice::Treasure { text } => self.treasure_box(&lay, text, input),
        };
        let Some(yes) = answer else {
            return Some(notice);
        };
        if let SiteNotice::Ask { units, to, .. } = notice {
            if yes && units.len() > self.game.max_battle_side() {
                let pick = self.new_fighter_pick(&units, true, false);
                self.modals.open(crate::fighter_pick::SitePick { pick, to });
            } else if yes {
                self.begin_battle(Command::EnterSite { units, to });
            }
        }
        None
    }

    fn confirm_site_box(
        &mut self,
        lay: &Layout,
        text: &str,
        site: u16,
        buttons: bool,
        input: &Input,
    ) -> Option<bool> {
        let view = (lay.origin.x, lay.origin.y, lay.scale);
        let line = self.art.text_height(4) + 2.0;
        let lines = self.wrap_round_picture(text, line);
        let paragraph = line * lines.len() as f32;
        let top_y = ((crate::resolution::DESIGN_H - (34.0 + paragraph)) / 2.0).floor();
        let bottom = paragraph.max(75.0) + top_y + 6.0 + 6.0;
        self.draw_pic_rows(lay, "backgrnd", 25, BOX_X, top_y, top_y, bottom);
        let art = self.art.icons().sites.get(&site).copied();
        if let Some(art) = art {
            self.draw_pic(lay, "reload", art.picture, 0, BOX_X + 7.0, top_y + 7.0);
        }
        if let Some(art) = art.filter(|a| a.slides) {
            let step = (get_time() * SLIDE_PER_SECOND) as usize;
            if let Some(slide) = self
                .art
                .slide_frame("reload", art.picture, 0, step)
                .cloned()
            {
                let at = lay.point(BOX_X + 7.0, top_y + 7.0);
                let size = crate::resolution::logical_size(&slide) * lay.scale;
                draw_texture_ex(
                    &slide,
                    at.x,
                    at.y,
                    WHITE,
                    DrawTextureParams {
                        dest_size: Some(size),
                        ..Default::default()
                    },
                );
            }
        }
        self.draw_pic(
            lay,
            "backgrnd",
            if buttons { 26 } else { 27 },
            0,
            BOX_X,
            bottom,
        );
        self.draw_box_text(view, &lines, BOX_X + 9.0, top_y + 10.0, line);
        if buttons {
            let yes_at = (BOX_X + 100.0, bottom + 5.0);
            let no_at = (BOX_X + 17.0, bottom + 5.0);
            let yes = self.pic_button_on(lay, ("resource", 3), yes_at, input);
            let no = self.pic_button_on(lay, ("resource", 4), no_at, input);
            if yes || input.key_pressed(KeyCode::Y) {
                return Some(true);
            }
            if no || input.key_pressed(KeyCode::N) || input.key_pressed(KeyCode::Escape) {
                return Some(false);
            }
            None
        } else if input.mouse_pressed(MouseButton::Left)
            || input.key_pressed(KeyCode::Escape)
            || input.key_pressed(KeyCode::Enter)
            || input.key_pressed(KeyCode::Space)
        {
            Some(true)
        } else {
            None
        }
    }

    fn treasure_box(&mut self, lay: &Layout, text: &str, input: &Input) -> Option<bool> {
        let view = (lay.origin.x, lay.origin.y, lay.scale);
        let line = self.art.text_height(4) + 2.0;
        let lines = self.bm_wrap(4, text, 175.0);
        let widest = lines
            .iter()
            .map(|l| self.art.text_width(4, l))
            .fold(0.0f32, f32::max)
            .ceil();
        let x = (190.0 - ((96.0 + widest) / 2.0)).floor();
        let y = 60.0;
        self.clipped(
            (0.0, 0.0, widest + x + 12.0, crate::resolution::DESIGN_H),
            |app| {
                app.draw_pic(lay, "resource", 56, 0, x, y);
            },
        );
        let right = x + widest + 12.0;
        self.draw_pic(lay, "resource", 57, 0, right, y);
        self.draw_pic(lay, "reload", 20, 0, right + 2.0 + 4.0, y + 8.0);
        let lines: Vec<(f32, String)> = lines.into_iter().map(|l| (0.0, l)).collect();
        self.draw_box_text(view, &lines, x + 10.0, y + 8.0, line);
        (input.mouse_pressed(MouseButton::Left)
            || input.key_pressed(KeyCode::Enter)
            || input.key_pressed(KeyCode::Escape)
            || input.key_pressed(KeyCode::Space))
        .then_some(true)
    }

    pub(crate) fn draw_box_text(
        &mut self,
        view: (f32, f32, f32),
        lines: &[(f32, String)],
        x: f32,
        y: f32,
        line: f32,
    ) {
        self.draw_box_text_in(4, view, lines, x, y, line);
    }

    pub(crate) fn draw_box_text_in(
        &mut self,
        font: usize,
        view: (f32, f32, f32),
        lines: &[(f32, String)],
        x: f32,
        y: f32,
        line: f32,
    ) {
        let style = Style::inked(font, Ink::Set(font_ramp::NOTIFY_TEXT))
            .shadow()
            .edge(rgb(0, 0, 0));
        for (i, (indent, text)) in lines.iter().enumerate() {
            let at = y + line * i as f32;
            self.draw_styled(view, &style, text, x + indent, at);
        }
    }

    fn wrap_round_picture(&self, text: &str, line: f32) -> Vec<(f32, String)> {
        let mut lines: Vec<(f32, String)> = Vec::new();
        let mut current = String::new();
        let geometry = |row: usize| {
            if line * row as f32 + 1.0 < PICTURE_CLEAR.1 + 10.0 {
                (PICTURE_CLEAR.0, TEXT_WIDTH - PICTURE_CLEAR.0)
            } else {
                (0.0, TEXT_WIDTH)
            }
        };
        for word in text.split_whitespace() {
            let attempt = if current.is_empty() {
                word.to_string()
            } else {
                format!("{current} {word}")
            };
            let (_, width) = geometry(lines.len());
            if !current.is_empty() && self.art.text_width(4, &attempt) > width {
                let (indent, _) = geometry(lines.len());
                lines.push((indent, std::mem::take(&mut current)));
                current = word.to_string();
            } else {
                current = attempt;
            }
        }
        if !current.is_empty() {
            let (indent, _) = geometry(lines.len());
            lines.push((indent, current));
        }
        lines
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use f4x_def::rules::ItemKind;

    fn loot() -> Loot {
        Loot::default()
    }

    fn texts() -> &'static Texts {
        crate::test_app::shipped::texts()
    }

    #[test]
    fn the_question_has_a_wording_for_each_count_the_rules_name() {
        let t = texts();
        let rules = &crate::test_app::shipped::content().rules.lairs;
        let ask = |figures| {
            let wording = rules.wording(figures);
            found_text(t, 7, Some((Term::plain("Skeletons"), figures)), wording)
        };
        let words = rules.wording_from.len() as u32;
        let most = rules.wording_from.iter().copied().max().unwrap_or(1);
        let all: std::collections::BTreeSet<String> = (1..=most + 1).map(ask).collect();
        assert!(all.len() as u32 > words, "{all:?}");
    }

    #[test]
    fn the_question_names_the_site_and_the_scouts_report() {
        let t = texts();
        assert_eq!(
            found_text(t, 14 /* mysterious_cave */, Some((Term::plain("Efreet"), 1)), 0),
            "You have found a mysterious cave.  Scouts have spotted a single Efreet within the mysterious cave.  Do you wish to enter?"
        );
        assert_eq!(
            found_text(t, 7 /* dungeon */, Some((Term::plain("Skeletons"), 6)), 0),
            "You have found a dungeon.  Scouts have spotted Skeletons within the dungeon.  Do you wish to enter?"
        );
        assert_eq!(
            found_text(t, 18 /* ruins */, None, 0),
            "You have found some ruins."
        );
        assert_eq!(
            found_text(t, 3 /* ancient_temple */, None, 0),
            "You have found an ancient temple."
        );
    }

    #[test]
    fn the_treasure_lists_what_was_found() {
        let t = texts();
        let mut l = loot();
        assert_eq!(
            treasure_text(t, &l, None, &[], &[], &[]),
            "Inside you find absolutely nothing."
        );
        l.gold = 120;
        assert_eq!(
            treasure_text(t, &l, None, &[], &[], &[]),
            "Inside you find 120 gold."
        );
        l.mana = 30;
        l.prisoner = true;
        assert_eq!(
            treasure_text(t, &l, Some(Term::plain("Earth Lore")), &[], &[], &[ItemKind::Sword]),
            "Inside you find 120 gold, 30 mana crystals, a prisoner, the spell Earth Lore and a Sword."
        );
        l.gold = 1;
        l.mana = 0;
        l.prisoner = false;
        let books = [Term::plain("Nature"), Term::plain("Nature")];
        assert_eq!(
            treasure_text(t, &l, None, &books, &[Term::plain("Sage Master")], &[]),
            "Inside you find 2 Nature spell books and a retort of Sage Master."
        );
    }
}
