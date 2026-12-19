//! The battle screen: the combat grid in the original's isometric projection, the units on
//! it, and the orders a player can give. The fight itself is the core's (`f4x_core::battle`).
//!
//! The grid uses the original's 32 by 16 pixel cells and its step of (16, 8) per square
//! (`Combat_Grid_Screen_Coordinates`), scaled to fit the window. The core's squares are the
//! original's mirrored (`x = 20 - cgx`), so a square is drawn where the original draws the
//! mirrored one, and the picture comes out as the original's. Like the original this draws only
//! the band of 200 squares it plays on (the field generator shuts the rest).
use f4x_core::spell::unit_effect::UnitEffect;
use f4x_def::rules::Ability;
use std::collections::{HashMap, VecDeque};

use crate::font::{Ink, Style};
use crate::font_ramp;
use crate::gfx::{
    clear_background, clip, draw_circle, draw_line, draw_rectangle, draw_texture_ex, draw_triangle,
    get_frame_time, get_time, screen_dpi_scale, screen_width,
};
use crate::input::Input;
use crate::page::Page;
use crate::spellbook::BookUi;
use crate::text::{Args, Texts};
use f4x_ai::battle::order::next_command;
use f4x_battle::battle::{Battle, BattleCommand, BattleEvent, RangedKind, SpellAim};
use f4x_battle::map::{distance, Pos, Wall, GRID_H, GRID_W};
use f4x_battle::{BattleUnit, Confusion, Fate, Side};
use f4x_core::map::Plane;
use f4x_core::rules::damage_type::DamageType;
use f4x_core::world::{Command, Event};
use f4x_def::rules::defs::SpellTarget;
use f4x_def::rules::SpellId;
use macroquad::prelude::*;

use crate::art::FigureEffect;
use crate::battle_anim::{self, Anim, Visual};
use crate::battle_ground::{self, Piece};
use crate::battle_turn::Turn;
use crate::frame::{Align, Layout};
use crate::ui::{self, bar, GOLD};
use crate::view::{App, Screen, HUMAN, QUICKSAVE};

/// Row height and the most rows of the list of the fallen.
const FALLEN_ROW: f32 = 10.0;
const FALLEN_SHOWN: usize = 10;

/// Native size of a cell and the step between neighbouring squares.
const CELL_W: f32 = 32.0;
const CELL_H: f32 = 16.0;
const STEP_X: f32 = 16.0;
const STEP_Y: f32 = 8.0;
/// Seconds between the opponent's orders.
const AI_DELAY: f32 = 0.3;

/// How fast the arrow keys move the view, in native pixels a second, and how far it may go from the
/// field's middle (the field is 24 by 24 squares, bigger than the window).
const SCROLL_SPEED: f32 = 220.0;
const SCROLL_LIMIT: (f32, f32) = (230.0, 130.0);

/// How near the window's left or right edge the pointer scrolls the view, in window pixels.
const EDGE: f32 = 3.0;

/// The scroll that puts the square `cell` in the middle of the view.
fn scroll_to(cell: Pos, turn: Turn) -> (f32, f32) {
    let (cx, cy) = (
        (f4x_battle::map::layout::W - 1 - f4x_battle::map::layout::EXTRA_X) as f32 / 2.0,
        (GRID_H - 1) as f32 / 2.0,
    );
    let middle = original_origin(cx, cy);
    let at = cell_origin(cell, turn);
    (
        (middle.0 - at.0).clamp(-SCROLL_LIMIT.0, SCROLL_LIMIT.0),
        (middle.1 - at.1).clamp(-SCROLL_LIMIT.1, SCROLL_LIMIT.1),
    )
}

/// Move the view by the arrow keys, the mouse wheel, a drag with the middle button and the
/// pointer at the window's left or right edge.
fn scroll_view(ui: &mut BattleUi, input: &Input, dt: f32) {
    let (mx, my) = input.mouse_position();
    let (scale, ..) = App::battle_view((0.0, 0.0));
    let mut drag = (0.0, 0.0);
    if input.mouse_down(MouseButton::Middle) {
        if let Some((lx, ly)) = ui.last_mouse {
            drag = ((mx - lx) / scale, (my - ly) / scale);
        }
    }
    ui.last_mouse = Some((mx, my));
    let edge = if mx <= EDGE {
        -1.0
    } else if mx >= screen_width() - EDGE {
        1.0
    } else {
        0.0
    };
    let key = |k| input.key_down(k) as i32 as f32;
    let (wheel_x, wheel_y) = input.mouse_wheel();
    let dx = key(KeyCode::Right) - key(KeyCode::Left) + edge;
    let dy = key(KeyCode::Down) - key(KeyCode::Up);
    // Scrolling moves the view over the field, so the field moves the other way on the screen.
    let (x, y) = ui.scroll;
    ui.scroll = (
        (x - dx * SCROLL_SPEED * dt - wheel_x * 8.0 + drag.0)
            .clamp(-SCROLL_LIMIT.0, SCROLL_LIMIT.0),
        (y - dy * SCROLL_SPEED * dt - wheel_y * 8.0 + drag.1)
            .clamp(-SCROLL_LIMIT.1, SCROLL_LIMIT.1),
    );
}

/// What the screen remembers between frames.
#[derive(Default)]
pub(crate) struct BattleUi {
    /// A unit's statistics sheet over the fight (right-click on a unit) until it is closed.
    sheet: Option<crate::unit_screen::SheetUi>,
    /// A recall that waits for the wizard to pick the summoning circle it goes to.
    circle_ask: Option<CircleAsk>,
    /// The combat spell book: its pages are laid out again every frame, the spread and the page
    /// turn stay.
    book: BookUi,
    selected: Option<usize>,
    ai_timer: f32,
    /// Where the box of the selected unit's spells and abilities was drawn.
    box_rect: Option<Rect>,
    /// The square the spell just ordered is aimed at, for its animation.
    cast_target: Option<Pos>,
    /// What Call Chaos did to each unit in the order just given: the unit and the outcome.
    chaos: Vec<(usize, u8)>,
    log: Vec<String>,
    /// The fleeing button was pressed once and waits for a second press.
    confirm_flee: bool,
    /// How far the view is moved from the field's middle, in native pixels (arrow keys, mouse wheel).
    scroll: (f32, f32),
    /// The unit the view last centred on, and where the mouse was last frame (for the drag).
    followed: Option<usize>,
    last_mouse: Option<(f32, f32)>,
    /// Unit names by id, kept while the battle exists so the last events can be told after
    /// the game has dropped the battle.
    names: Vec<f4x_lang::text::Term>,
    /// The battle as it was before the orders now being played; shown while they animate.
    shown: Option<Battle>,
    /// The battle as it was last drawn: the picture under the result scroll once the game has
    /// dropped the battle.
    last_drawn: Option<Battle>,
    queue: VecDeque<Anim>,
    /// The animation under way and how many seconds it has run.
    playing: Option<(Anim, f32)>,
    /// Which way each unit looks (0 north, clockwise), by unit id.
    facing: HashMap<usize, u8>,
    /// The spell list is open: the wizard's, or the unit's when `spell_unit` is set.
    spell_list: bool,
    /// The unit whose own spells the list shows (a hero, a creature caster).
    spell_unit: Option<usize>,
    /// A spell chosen and waiting for its target (and the mana put into it).
    aiming: Option<Aiming>,
    /// Animate Dead or Raise Dead chosen: the list of the fallen to pick from.
    fallen_list: Option<SpellId>,
    /// A cast the game refused because it would do nothing, waiting for the player to confirm it.
    confirm_cast: Option<BattleCommand>,
    /// The fallen unit ticked in that list, until OK casts the spell on it.
    fallen_pick: Option<usize>,
    /// The Auto button is on: the computer plays the human's side too, until the battle ends
    /// or the button is pressed again.
    auto: bool,
    /// The Magic Vortex being steered: click it, then a square next to it.
    steering: Option<usize>,
    /// A merged unit of mine picked to come up: click a free square for it.
    placing: Option<usize>,
    /// The information window (the Info button) is open.
    info_open: bool,
    /// How far the view of the field is turned (the two turn arrows, the R key); kept for the battle.
    turn: Turn,
}

/// A recall waiting for the summoning circle the wizard picks from the list (`city_pick`): the cast
/// goes on when the list has answered (`Some(None)`: the wizard gave up).
struct CircleAsk {
    unit: Option<usize>,
    spell: SpellId,
    mana: u32,
    /// The battle unit that is recalled.
    target: usize,
    answer: std::rc::Rc<std::cell::Cell<Option<Option<f4x_core::map::Position>>>>,
}

/// A spell the player has picked.
#[derive(Debug, Clone)]
struct Aiming {
    /// The unit casting it, if it is not the wizard.
    unit: Option<usize>,
    spell: SpellId,
    /// Mana put into it, between its cost and the most the wizard can afford.
    mana: i32,
    most: i32,
    target: SpellTarget,
    takes_extra_mana: bool,
    /// For a spell aimed at a square: the squares the game accepts.
    tiles: Vec<Pos>,
}

impl BattleUi {
    /// The magic wall being raised by the spell that is playing: its kind (0 fire, 1 darkness)
    /// and the frame it is at.
    pub(crate) fn rising_wall(&self) -> Option<(u8, usize)> {
        match &self.playing {
            Some((Anim::WallRise { wall, .. }, t)) => Some((
                wall.map_or(battle_ground::STONE, u8::from),
                (*t / battle_anim::SPELL_FRAME) as usize,
            )),
            _ => None,
        }
    }
}

/// The order for a spell cast by the wizard (`unit` none) or by a battle unit.
fn cast_order(unit: Option<usize>, spell: SpellId, aim: SpellAim, mana: u32) -> BattleCommand {
    match unit {
        Some(unit) => BattleCommand::UnitCast {
            unit,
            spell,
            aim,
            mana,
        },
        None => BattleCommand::Cast { spell, aim, mana },
    }
}

/// How far the grid's origin lies from where the original puts it, so that the middle of the 24 by
/// 24 field is on the spot where the middle of the original's band was (`(10.5, 10.5)`).
fn field_middle_shift() -> (f32, f32) {
    let (cx, cy) = (
        (f4x_battle::map::layout::W - 1 - f4x_battle::map::layout::EXTRA_X) as f32 / 2.0,
        (GRID_H - 1) as f32 / 2.0,
    );
    (-(cx - cy) * STEP_X, (10.5 + 10.5 - cx - cy) * STEP_Y)
}

fn original_origin(cgx: f32, cgy: f32) -> (f32, f32) {
    ((cgx - cgy) * STEP_X, (cgx + cgy) * STEP_Y)
}

/// Top-left of a square's cell, relative to the grid's origin, in native pixels, in the view
/// `turn`.
pub(crate) fn cell_origin(pos: Pos, turn: Turn) -> (f32, f32) {
    cell_origin_f((pos.0 as f32, pos.1 as f32), turn)
}

/// The same for a position between squares.
pub(crate) fn cell_origin_f(pos: (f32, f32), turn: Turn) -> (f32, f32) {
    let (x, y) = turn.of_core(pos);
    original_origin(x, y)
}

/// The square under a native point (relative to the grid's origin), if any, in the view `turn`.
/// Where cells of tall scenery would overlap the one nearer the viewer (lower on the screen) wins.
pub(crate) fn cell_at(x: f32, y: f32, turn: Turn) -> Option<Pos> {
    let mut found: Option<(Pos, f32)> = None;
    for gy in 0..GRID_H {
        for gx in 0..GRID_W {
            let (ox, oy) = cell_origin((gx, gy), turn);
            let dx = (x - (ox + CELL_W / 2.0)).abs() / (CELL_W / 2.0);
            let dy = (y - (oy + CELL_H / 2.0)).abs() / (CELL_H / 2.0);
            if dx + dy <= 1.0 && found.is_none_or(|(_, low)| oy >= low) {
                found = Some(((gx, gy), oy));
            }
        }
    }
    found.map(|(pos, _)| pos)
}

/// Tell what a battle event did, in one line.
pub(crate) fn describe(
    texts: &Texts,
    names: &[f4x_lang::text::Term],
    spell: &dyn Fn(SpellId) -> f4x_lang::text::Term,
    event: &BattleEvent,
) -> Option<String> {
    let name = |i: usize| {
        names
            .get(i)
            .cloned()
            .unwrap_or_else(|| f4x_lang::text::Term::plain("?"))
    };
    let say = |key: &str, args: Args| Some(texts.get(key, &args));
    let unit = |i: usize| Args::new().term("unit", name(i));
    let spell_of = |s: SpellId| Args::new().term("spell", spell(s));
    match event {
        BattleEvent::Moved { .. }
        | BattleEvent::ChaosCalled { .. }
        | BattleEvent::LightningStruck { .. } => None,
        BattleEvent::Attacked {
            attacker,
            defender,
            dealt,
            dealt_kills,
            taken,
            ..
        } => {
            let taken = if *taken > 0 {
                texts.get("battle.takes_back", &Args::new().count("n", *taken))
            } else {
                String::new()
            };
            let args = Args::new()
                .term("attacker", name(*attacker))
                .term("defender", name(*defender))
                .count("dealt", *dealt)
                .text("kills", kills(texts, *dealt_kills))
                .text("taken", taken);
            say("battle.hits", args)
        }
        BattleEvent::Shot {
            attacker,
            defender,
            dealt,
            kills: k,
        } => {
            let args = Args::new()
                .term("attacker", name(*attacker))
                .term("defender", name(*defender))
                .count("dealt", *dealt)
                .text("kills", kills(texts, *k));
            say("battle.shoots", args)
        }
        BattleEvent::WallAttacked {
            unit: u, destroyed, ..
        } => say(
            if *destroyed {
                "battle.strikes_wall_falls"
            } else {
                "battle.strikes_wall"
            },
            unit(*u),
        ),
        BattleEvent::UnitDied { unit: u } => say("battle.unit_died", unit(*u)),
        BattleEvent::SpellCast { spell: s, .. } => say("battle.spell_cast", spell_of(*s)),
        BattleEvent::UnitSpellCast {
            unit: u, spell: s, ..
        } => {
            let args = unit(*u).term("spell", spell(*s));
            say("battle.unit_casts", args)
        }
        BattleEvent::WallDestroyed { .. } => say("battle.wall_destroyed", Args::new()),
        BattleEvent::MudMade { .. } => say("battle.mud", Args::new()),
        BattleEvent::FissureOpened { .. } => say("battle.fissure", Args::new()),
        BattleEvent::VortexMade { .. } => say("battle.vortex", Args::new()),
        BattleEvent::VortexMoved { .. } => None,
        // The cast says it; the trap itself shows to its owner only.
        BattleEvent::TrapSet { .. } => None,
        BattleEvent::TrapSprung {
            unit: u,
            dealt,
            kills: k,
            held,
            ..
        } => {
            let held = if *held {
                texts.get("battle.trap_holds", &Args::new())
            } else {
                String::new()
            };
            let args = unit(*u)
                .count("dealt", *dealt)
                .text("kills", kills(texts, *k))
                .text("held", held);
            say("battle.trap_sprung", args)
        }
        BattleEvent::LifeDrained { unit: u, points } => {
            say("battle.life_drained", unit(*u).count("points", *points))
        }
        BattleEvent::PowerDrained { unit: u, amount } => {
            say("battle.power_drained", unit(*u).count("amount", *amount))
        }
        BattleEvent::SpellCountered { spell: s, .. } => say("battle.countered", spell_of(*s)),
        BattleEvent::SpellDamaged {
            unit: u,
            dealt,
            kills: k,
        }
        | BattleEvent::FieldStruck {
            unit: u,
            dealt,
            kills: k,
        } => {
            let args = unit(*u)
                .count("dealt", *dealt)
                .text("kills", kills(texts, *k));
            say("battle.takes_damage", args)
        }
        BattleEvent::SpellImmune {
            unit: u,
            by: Some(t),
        } => say(
            "battle.immune_to",
            unit(*u).text("type", damage_type_name(texts, *t)),
        ),
        BattleEvent::SpellImmune { unit: u, by: None } => say("battle.unharmed", unit(*u)),
        BattleEvent::Unharmed {
            attacker,
            defender,
            by,
        } => say(
            "battle.attack_stopped",
            Args::new()
                .term("attacker", name(*attacker))
                .term("defender", name(*defender))
                .text("type", damage_type_name(texts, *by)),
        ),
        BattleEvent::SpellHealed { unit: u, healed } => {
            say("battle.healed", unit(*u).count("healed", *healed))
        }
        BattleEvent::SpellEnchanted { unit: u, spell: s } => {
            say("battle.enchanted", unit(*u).term("spell", spell(*s)))
        }
        BattleEvent::SpellDispelled {
            unit: u, removed, ..
        } => say("battle.dispelled", unit(*u).count("removed", *removed)),
        BattleEvent::Summoned { unit: u } => say("battle.summoned", unit(*u)),
        BattleEvent::Raised { unit: u } => say("battle.raised", unit(*u)),
        BattleEvent::FieldDispelled { spell: s, .. } => say("battle.field_dispelled", spell_of(*s)),
        BattleEvent::FieldRaised { spell: s, .. } => say("battle.field_raised", spell_of(*s)),
        BattleEvent::WallRaised { spell: s, .. } => say("battle.wall_raised", spell_of(*s)),
        BattleEvent::SpellResisted { unit: u } => say("battle.resists", unit(*u)),
        BattleEvent::SpellSlew { unit: u, kills: k } => {
            say("battle.spell_slew", unit(*u).count("kills", *k))
        }
        BattleEvent::Terrified { unit: u } => say("battle.terrified", unit(*u)),
        BattleEvent::WebStruck {
            unit: u,
            dealt,
            broken,
        } => say(
            if *broken {
                "battle.web_broken"
            } else {
                "battle.web_struck"
            },
            unit(*u).count("dealt", *dealt),
        ),
        BattleEvent::Confused { unit: u, act } => say(
            match act {
                Confusion::Idle => "battle.confused_idle",
                Confusion::Wandered => "battle.confused_wandered",
                Confusion::Seized => "battle.confused_seized",
            },
            unit(*u),
        ),
        BattleEvent::ManaLeaked { .. } => say("battle.mana_leaked", Args::new()),
        BattleEvent::CounterMagicRaised { strength, .. } => say(
            "battle.counter_magic",
            Args::new().count("strength", *strength),
        ),
        BattleEvent::TurnStarted { turn, .. } => {
            say("battle.turn", Args::new().count("turn", *turn))
        }
        BattleEvent::Fled { .. } => say("battle.fled", Args::new()),
        BattleEvent::Merged { unit: u } => say("battle.merged", unit(*u)),
        BattleEvent::Surfaced { unit: u, .. } => say("battle.surfaced", unit(*u)),
        BattleEvent::HeroRecalled { unit: u } => say("battle.recalled", unit(*u)),
        BattleEvent::Retreated { unit: u } => say("battle.retreated", unit(*u)),
        BattleEvent::Ended { .. } | BattleEvent::Exhausted => None,
    }
}

/// The key of the text that names a damage type, for the log. No wildcard arm: a new type does
/// not compile until it has its text.
fn damage_type_key(t: DamageType) -> &'static str {
    match t {
        DamageType::MundaneWeapon => "battle.type_mundane_weapon",
        DamageType::Missile => "battle.type_missile",
        DamageType::Magic => "battle.type_magic",
        DamageType::Fire => "battle.type_fire",
        DamageType::Cold => "battle.type_cold",
        DamageType::Lightning => "battle.type_lightning",
        DamageType::Poison => "battle.type_poison",
        DamageType::Stoning => "battle.type_stoning",
        DamageType::Death => "battle.type_death",
        DamageType::Illusion => "battle.type_illusion",
        DamageType::Melee => "battle.type_melee",
        DamageType::Ranged => "battle.type_ranged",
        DamageType::NatureRealm => "battle.type_nature_realm",
        DamageType::SorceryRealm => "battle.type_sorcery_realm",
        DamageType::ChaosRealm => "battle.type_chaos_realm",
        DamageType::LifeRealm => "battle.type_life_realm",
        DamageType::DeathRealm => "battle.type_death_realm",
        DamageType::ArcaneRealm => "battle.type_arcane_realm",
        DamageType::Doom => "battle.type_doom",
        DamageType::Breath => "battle.type_breath",
    }
}

/// The name of a damage type, as it reads in "immune to {type}".
fn damage_type_name(texts: &Texts, t: DamageType) -> String {
    texts.get(damage_type_key(t), &Args::new())
}

/// ", 2 figures lost", or nothing when none was.
fn kills(texts: &Texts, count: u32) -> String {
    if count == 0 {
        return String::new();
    }
    texts.get("battle.figures_lost", &Args::new().count("n", count))
}

/// Can the unit still do something this turn?
/// The missile picture set (`cmbmagic` entries in eights) a unit's ranged attack throws
/// (the icon table's `missiles`; `msl_*`: 0 lightning, 1 arrow, 2 fireball, 3 illusion, 4 rocks, 5 sling, 6 deathbolt,
/// 7 icebolt, 9 priest, 10 drow, 11 shimmer).
pub(crate) fn missile_type(missiles: &[crate::icon_art::Missile], u: &BattleUnit) -> usize {
    missiles
        .iter()
        .find(|m| u.abilities.contains(&Ability::new(m.ability)))
        .map_or(
            if u.ranged_kind == RangedKind::Magic {
                2
            } else {
                1
            },
            |m| m.set,
        )
}

/// The realm of the glow round an enchanted unit (`Combat_Unit_Enchantment_Outline_Set`): the
/// first of its lasting spells in the original's order (0 chaos, 1 death, 2 life, 3 nature,
/// 4 sorcery). Invisible units have none.
fn enchantment_realm(
    glow: &[crate::spell_art::Glow],
    battle: &Battle,
    u: &BattleUnit,
    ids: &[SpellId],
) -> Option<usize> {
    if battle.now_of(u).is_invisible() {
        return None;
    }
    realm_of_spells(glow, ids)
}

pub(crate) fn realm_of_spells(glow: &[crate::spell_art::Glow], ids: &[SpellId]) -> Option<usize> {
    use f4x_core::rules::Realm;
    let spell = glow
        .iter()
        .find(|g| ids.iter().any(|e| e.num() == g.spell))?;
    // The glow pictures are in this order.
    Some(match Realm::from_alias(&spell.realm)? {
        Realm::Chaos => 0,
        Realm::Death => 1,
        Realm::Life => 2,
        Realm::Nature => 3,
        _ => 4,
    })
}

fn unfinished(u: &BattleUnit) -> bool {
    u.is_active() && u.moves_left > 0
}

fn can_shoot(battle: &Battle, u: &BattleUnit) -> bool {
    matches!(u.ranged_kind, RangedKind::Missile | RangedKind::Magic)
        && battle.now_of(u).ranged() > 0
        && u.ammo > 0
}

mod bar;
mod pointer;
mod specials;
mod spell_anim;

impl App {
    /// What the interface calls a unit of the battle: the name of its definition.
    pub(crate) fn battle_unit_name(&self, u: &f4x_battle::BattleUnit) -> String {
        u.unit_id
            .map_or_else(String::new, |id| self.names.unit(id.num()).to_string())
    }

    /// The same as a term, for a message that needs a form of the name.
    pub(crate) fn battle_unit_term(&self, u: &f4x_battle::BattleUnit) -> f4x_lang::text::Term {
        u.unit_id
            .map_or_else(Default::default, |id| self.names.unit_term(id.num()))
    }

    /// Which side the human commands in the current battle, if any.
    fn human_side(battle: &Battle) -> Option<Side> {
        [Side::Attacker, Side::Defender]
            .into_iter()
            .find(|&s| battle.player_of(s) == HUMAN)
    }

    /// The unit on a square, as far as the human's side can make it out: an invisible enemy
    /// that has not given itself away is not there.
    fn seen_unit_at(battle: &Battle, cell: Pos) -> Option<&BattleUnit> {
        let viewer = Self::human_side(battle);
        battle
            .unit_at(cell)
            .filter(|u| viewer.is_none_or(|v| battle.seen_by(v, u.id)))
    }

    /// Whose name a battle command goes under: the player it acts for. The client gives the
    /// orders of the other side too, in the battle the human fights
    /// (`docs/turn-structure.md` 10.4).
    fn battle_sender(&self, command: &Command) -> f4x_core::player::PlayerId {
        self.game.command_actor(command).unwrap_or(HUMAN)
    }

    /// Start a battle for the stack the human just moved, for a site's guards, or in answer to
    /// a rival's attack on the human.
    pub(crate) fn begin_battle(&mut self, command: Command) {
        let sender = self.battle_sender(&command);
        let events = self.game.apply(sender, command);
        self.note(events);
        if self.game.in_battle() {
            self.open_battle_screen();
        }
    }

    /// Fight a battle to the end without the battle screen (strategic combat only, or an
    /// attack the player left to the computer).
    pub(crate) fn auto_battle(&mut self, command: Command) {
        let sender = self.battle_sender(&command);
        let events = self.game.apply(sender, command);
        self.record_combat_results(&events);
        let won = events.iter().find_map(|e| match e {
            Event::BattleEnded { winner, .. } => Some(*winner == HUMAN),
            _ => None,
        });
        if let Some(won) = won {
            let line = self.text(if won {
                "battle.victory"
            } else {
                "battle.defeat"
            });
            self.log.push(line);
        }
        let rest: Vec<Event> = events
            .into_iter()
            .filter(|e| !matches!(e, Event::Battle(_) | Event::BattleEnded { .. }))
            .collect();
        self.note(rest);
    }

    /// The page for the battle in progress (it may have been started by the console).
    fn new_battle_page(&self) -> BattleUi {
        let mut ui = BattleUi::default();
        if let Some(battle) = self.game.battle() {
            ui.names = battle
                .units
                .iter()
                .map(|u| self.battle_unit_term(u))
                .collect();
            ui.selected = battle
                .active_units(battle.active)
                .find(|u| unfinished(u))
                .map(|u| u.id);
            // The attackers look towards low x, the defenders the other way.
            for u in &battle.units {
                let look = if u.side == Side::Attacker { 7 } else { 3 };
                ui.facing.insert(u.id, look);
            }
        }
        ui
    }

    /// For the screenshot check: move the human's units three squares east and put the feature
    /// `id` (a tower, node or encounter site) there, so the battle has its building.
    pub fn set_test_feature(&mut self, id: &str) {
        let Some(pos) = self
            .game
            .units()
            .player_units(HUMAN)
            .first()
            .and_then(|&u| self.game.units().unit_position(u))
        else {
            return;
        };
        let features = &self.game.content().features;
        let Some(feature) = features
            .defs()
            .iter()
            .find(|d| d.id == id)
            .and_then(|d| features.id_numbered(d.num))
        else {
            return;
        };
        // Out of the city, which would have the field to itself.
        let to = f4x_core::map::Position {
            x: pos.x + 3,
            ..pos
        };
        for unit in self.game.units().player_units(HUMAN) {
            self.game.world_mut().cheat_move_unit(unit, to);
        }
        self.game.world_mut().cheat_set_feature(to, Some(feature));
    }

    /// For the screenshot check: the kind of field the test battle is fought on. `river` and
    /// `sea` change the square under it (call this before [`App::open_test_battle`]), `walls` and
    /// `mud` put the city's magic walls and a patch of mud on the field (after it).
    pub fn set_test_field(&mut self, kind: &str) {
        let Some(pos) = self
            .game
            .units()
            .player_units(HUMAN)
            .first()
            .and_then(|&u| self.game.units().unit_position(u))
        else {
            return;
        };
        // `KIND@N` names a view as well (`set_test_effects`).
        let kind = kind.split_once('@').map_or(kind, |(k, _)| k);
        if !matches!(kind, "river" | "river-myrror" | "sea") {
            return;
        }
        let mut to = f4x_core::map::Position {
            x: pos.x + 3,
            ..pos
        };
        if kind == "river-myrror" {
            to.plane = f4x_core::map::Plane::Myrror;
        }
        for unit in self.game.units().player_units(HUMAN) {
            self.game.world_mut().cheat_move_unit(unit, to);
        }
        if kind.starts_with("river") {
            let grass = self.game.content().terrains.id_numbered(4) /* grassland */;
            if let Some(t) = grass {
                self.game.world_mut().cheat_set_terrain(to, t);
            }
            for dx in [-1i32, 0, 1] {
                let at = f4x_core::map::Position {
                    x: (to.x as i32 + dx) as u32,
                    ..to
                };
                self.game.world_mut().cheat_set_river(at, true);
            }
        } else {
            if let Some(t) = self.game.content().terrains.id_numbered(8)
            /* ocean */
            {
                self.game.world_mut().cheat_set_terrain(to, t);
            }
            // The human sails a warship and a galley and brings a Floating Island, and its
            // soldiers go aboard from the shore beside them. Sprites fly and lizardmen swim
            // beside the ships.
            let walkers = self.game.units().player_units(HUMAN);
            let shore = f4x_core::map::Position { x: to.x - 1, ..to };
            if let Some(t) = self.game.content().terrains.id_numbered(4)
            /* grassland */
            {
                self.game.world_mut().cheat_set_terrain(shore, t);
            }
            for &unit in &walkers {
                self.game.world_mut().cheat_move_unit(unit, shore);
            }
            let rules = &self.game.content().rules;
            let ships: Vec<_> = [
                "warship",
                "galley",
                "floating_island",
                "sprites",
                "lizardman_swordsmen",
            ]
            .iter()
            .filter_map(|id| crate::alias::id_of(&rules.units, id))
            .collect();
            for id in ships {
                self.game.world_mut().spawn_unit(HUMAN, to, id);
            }
            let aboard = f4x_core::world::Command::MoveStack { units: walkers, to };
            for event in self.game.apply(HUMAN, aboard) {
                if let f4x_core::world::Event::Rejected(why) = event {
                    eprintln!("the soldiers cannot go aboard: {why:?}");
                }
            }
            self.test_sea = true;
        }
    }

    /// After the test battle has begun: the walls of fire and darkness round the city, and
    /// mud over the middle of the field.
    pub fn set_test_effects(&mut self, kind: &str) {
        // `KIND@N` turns the view N quarter turns as well.
        let (kind, turn) = kind
            .split_once('@')
            .map_or((kind, None), |(k, n)| (k, Some(n)));
        if let Some(n) = turn {
            self.with_page(|page, app| page.test_effect(app, &["turn-", n].concat()));
        }
        if kind.is_empty() {
            return;
        }
        if kind.starts_with("fx-")
            || kind.starts_with("sheet-")
            || matches!(kind, "spell-book" | "shot")
        {
            self.with_page(|page, app| page.test_effect(app, kind));
            return;
        }
        use f4x_battle::battlemagic::field::Field;
        let spells = &self.game.content().rules.spells;
        let raised: Vec<_> = [
            (Side::Attacker, SpellId::new(139) /* prayer */),
            (Side::Attacker, SpellId::new(50) /* blur */),
            (Side::Defender, SpellId::new(181) /* wrack */),
            (Side::Defender, SpellId::new(167) /* terror */),
            (Side::Defender, SpellId::new(32) /* entangle */),
        ]
        .into_iter()
        .filter_map(|(side, spell)| Some((side, Field::of(spells.get(spell))?, spell)))
        .collect();
        let curses: Vec<_> = [
            "confusion",
            "black_sleep",
            "warp_creature",
            "web",
            "vertigo",
        ]
        .into_iter()
        .filter_map(|id| crate::alias::id_of(spells, id))
        .collect();
        let Some(battle) = self.game.battle_mut() else {
            return;
        };
        match kind {
            "walls" => {
                battle.wall_of_fire = true;
                battle.wall_of_darkness = true;
                let walls = battle.content.rules.battle.city_wall;
                battle.map = battle.map.clone().with_city(true, walls);
            }
            "info" => {
                battle.node_site = Some(f4x_def::rules::realm::Realm::Chaos);
                battle.node_aura = Some(f4x_def::rules::realm::Realm::Chaos);
            }
            "enchants" => {
                for (side, field, spell) in raised {
                    battle.raise_field(side, field, spell);
                }
                battle.cast_counter_magic(Side::Attacker, 20);
            }
            "glow" => {
                for (u, spell) in battle.units.iter_mut().zip([
                    SpellId::new(120), /* bless */
                    SpellId::new(93),  /* flame_blade */
                    SpellId::new(30),  /* regeneration */
                    SpellId::new(180), /* wraith_form */
                    SpellId::new(55),  /* flight */
                ]) {
                    u.sheet_mut().enchantments.push(spell);
                }
                for (u, spell) in battle.units.iter_mut().skip(5).zip(curses) {
                    u.lasting_mut().push(f4x_battle::Lasting {
                        spell,
                        caster: f4x_core::player::PlayerId(0),
                        mods: Vec::new(),
                        grants: Vec::new(),
                    });
                }
            }
            "vortex" => {
                if let Some(cell) = (9..13)
                    .flat_map(|y| (8..12).map(move |x| (x, y)))
                    .find(|&cell| !battle.is_occupied(cell))
                {
                    battle
                        .vortices
                        .push(f4x_battle::battlemagic::vortex::Vortex {
                            cell,
                            owner: Side::Attacker,
                            steered: false,
                        });
                }
            }
            "mud" => {
                for y in 8..13 {
                    for x in 8..13 {
                        battle.map.make_mud((x, y));
                    }
                }
            }
            _ => {}
        }
        if kind == "info" {
            self.with_page(|page, app| page.test_effect(app, kind));
        }
    }

    /// For screenshots: the animation of a spell (`--battle-field fx-fireball`) cast on the first
    /// defender, a moment in.
    fn test_spell_fx(&mut self, ui: &mut BattleUi, id: u16) {
        // A Wall of Stone shows the field without walls first and the battle as it stands
        // (walled) after.
        let unwalled = if id == 2
        /* wall_of_stone */
        {
            let Some(battle) = self.game.battle_mut() else {
                return;
            };
            let map = battle.map.clone();
            let walls = battle.content.rules.battle.city_wall;
            battle.map = map.clone().with_city(true, walls);
            let mut before = battle.clone();
            before.map = map.with_city(false, walls);
            Some(before)
        } else {
            None
        };
        // The magic walls too: the flag is set in the battle, not in the one shown first.
        let unwalled = unwalled.or_else(|| {
            let fire = id == 86 /* wall_of_fire */;
            if !fire && id != 177
            /* wall_of_darkness */
            {
                return None;
            }
            let battle = self.game.battle_mut()?;
            let before = battle.clone();
            if fire {
                battle.wall_of_fire = true;
            } else {
                battle.wall_of_darkness = true;
            }
            Some(before)
        });
        let Some(battle) = unwalled.or_else(|| self.game.battle().cloned()) else {
            return;
        };
        let Some(spell) = self.game.content().rules.spells.id_numbered(id) else {
            return;
        };
        ui.cast_target = battle
            .units
            .iter()
            .find(|u| u.side == Side::Defender)
            .map(|u| u.cell);
        // Call Chaos: a different outcome for each of the defenders.
        ui.chaos = battle
            .units
            .iter()
            .filter(|u| u.side == Side::Defender)
            .enumerate()
            .map(|(i, u)| (u.id, (i + 4) as u8 % 8))
            .collect();
        if let Some(anim) = self.spell_animation(ui, &battle, spell, Ok(Side::Attacker)) {
            ui.shown = Some(battle);
            ui.playing = Some((anim, 0.0));
        }
    }

    /// For screenshots: a hero joins the human's first stack, to be in the test battle.
    pub fn add_test_hero(&mut self) {
        self.select_first_stack();
        let Some(&first) = self.selection.first() else {
            return;
        };
        if let Some(at) = self.game.units().unit_position(first) {
            self.spawn_test_hero(at);
        }
    }

    /// For screenshots: the first hero joins the human's army at `at`. A hero that cannot come
    /// (not free) is said on the console, as the other screenshot setups do.
    pub(crate) fn spawn_test_hero(&mut self, at: f4x_core::map::Position) {
        if let Err(e) = self.game.world_mut().spawn_hero(HUMAN, at, 0) {
            eprintln!("cannot bring in a hero: {e:?}");
        }
    }

    /// Pit the human's units against monsters on the same square (for screenshots and tests).
    pub fn open_test_battle(&mut self) {
        let mine = self.game.units().player_units(HUMAN);
        let Some(pos) = mine
            .first()
            .and_then(|&u| self.game.units().unit_position(u))
        else {
            return;
        };
        let rules = &self.game.content().rules;
        let ids: Vec<_> = rules
            .units
            .defs()
            .iter()
            .filter(|d| d.kind == f4x_def::rules::UnitKind::Normal && d.race.is_some())
            .take(6)
            .map(|d| f4x_def::rules::UnitId::new(d.num))
            .collect();
        let mut ids = ids;
        // A fight at sea needs ships on both sides.
        if self.test_sea {
            ids.extend(
                ["warship", "trireme"]
                    .iter()
                    .filter_map(|id| crate::alias::id_of(&rules.units, id)),
            );
        }
        let defenders: Vec<_> = ids
            .into_iter()
            .map(|id| {
                self.game
                    .world_mut()
                    .spawn_unit(f4x_core::player::MONSTERS, pos, id)
            })
            .collect();
        self.begin_battle(Command::BeginBattle {
            attackers: mine
                .into_iter()
                .filter(|&u| self.game.units().unit_position(u) == Some(pos))
                .collect(),
            defenders,
        });
    }

    /// Send one order to the battle and tell what came of it.
    fn battle_order(&mut self, ui: &mut BattleUi, order: BattleCommand) {
        self.battle_order_as(ui, order, false);
    }

    /// `battle_order`, after the player confirmed a cast that would do nothing when `confirmed`.
    fn battle_order_as(&mut self, ui: &mut BattleUi, order: BattleCommand, confirmed: bool) {
        let before = self.game.battle().cloned();
        ui.cast_target = match (&order, &before) {
            (BattleCommand::Cast { aim, .. } | BattleCommand::UnitCast { aim, .. }, Some(b)) => {
                match *aim {
                    SpellAim::Unit(id) | SpellAim::UnitTo(id, _) => b.unit(id).map(|u| u.cell),
                    SpellAim::Tile(cell) => Some(cell),
                    SpellAim::None => None,
                }
            }
            _ => None,
        };
        let command = Command::Battle(order.clone());
        let sender = self.battle_sender(&command);
        let events = self.game.apply(
            sender,
            if confirmed {
                Command::Anyway(Box::new(command))
            } else {
                command
            },
        );
        self.record_combat_results(&events);
        // A summoned creature has a name too.
        if let Some(b) = self.game.battle() {
            if b.units.len() != ui.names.len() {
                ui.names = b.units.iter().map(|u| self.battle_unit_term(u)).collect();
            }
        }
        ui.chaos = events
            .iter()
            .filter_map(|e| match e {
                Event::Battle(BattleEvent::ChaosCalled { unit, outcome }) => {
                    Some((*unit, *outcome))
                }
                _ => None,
            })
            .collect();
        let names = ui.names.clone();
        let mut anims = Vec::new();
        for event in &events {
            match event {
                Event::Battle(e) => {
                    let spell_name = |id: SpellId| {
                        self.names
                            .spell_term(self.game.content().rules.spells.get(id).num)
                    };
                    if let Some(line) = describe(&self.texts, &names, &spell_name, e) {
                        ui.log.push(line);
                    }
                    if let Some(b) = &before {
                        self.animate(ui, b, e, &mut anims);
                    }
                }
                Event::BattleEnded { winner, .. } => {
                    let line = self.text(if *winner == HUMAN {
                        "battle.victory"
                    } else {
                        "battle.defeat"
                    });
                    ui.log.push(line.clone());
                    self.log.push(line);
                }
                Event::Rejected(f4x_core::world::Rejection::Battle(
                    f4x_battle::battle::BattleError::Spell(why),
                )) if why.is_pointless() && !confirmed => {
                    // The player is asked, not told.
                    ui.confirm_cast = Some(order.clone());
                }
                Event::Rejected(why) => {
                    let line = self.text(why.key());
                    ui.log.push(line);
                }
                _ => {}
            }
        }
        if !anims.is_empty() {
            if ui.shown.is_none() {
                ui.shown = before;
            }
            ui.queue.extend(anims);
        }
        // The overland log gets the rest (a cleared site's treasure and so on).
        let rest: Vec<Event> = events
            .into_iter()
            .filter(|e| !matches!(e, Event::Battle(_) | Event::BattleEnded { .. }))
            .collect();
        self.note(rest);
        let n = ui.log.len();
        if n > 30 {
            ui.log.drain(..n - 30);
        }
    }

    /// Turn one battle event into animations and remember which way units now look.
    /// `before` is the battle as it stood when the order was given.
    fn animate(
        &mut self,
        ui: &mut BattleUi,
        before: &Battle,
        event: &BattleEvent,
        out: &mut Vec<Anim>,
    ) {
        let cell_of = |id: usize| before.unit(id).map(|u| u.cell);
        match event {
            BattleEvent::Moved { unit, path } => {
                if let (Some(start), Some(&last)) = (cell_of(*unit), path.last()) {
                    let prev = path
                        .len()
                        .checked_sub(2)
                        .and_then(|i| path.get(i).copied())
                        .unwrap_or(start);
                    ui.facing.insert(*unit, battle_anim::facing(prev, last));
                }
                // A teleporter crosses the field in one jump, with its own sound and picture
                // (`Battle_Unit_Teleport`). A merging unit walks like any other: it goes under
                // with `Merge` instead.
                let teleports = before
                    .unit(*unit)
                    .is_some_and(|u| u.flag(f4x_core::rules::unit_flag::UnitFlag::Teleports));
                match (teleports, path.last()) {
                    (true, Some(&to)) => {
                        out.push(Anim::Sound {
                            cast: crate::audio::fx(11),
                        });
                        out.push(Anim::Teleport { unit: *unit, to });
                    }
                    _ => out.push(Anim::Move {
                        unit: *unit,
                        path: path.clone(),
                    }),
                }
            }
            BattleEvent::Attacked {
                attacker, defender, ..
            }
            | BattleEvent::Shot {
                attacker, defender, ..
            } => {
                let (dealt, taken) = match event {
                    BattleEvent::Attacked { dealt, taken, .. } => (*dealt, *taken),
                    BattleEvent::Shot { dealt, .. } => (*dealt, 0),
                    _ => (0, 0),
                };
                if let (Some(a), Some(d)) = (cell_of(*attacker), cell_of(*defender)) {
                    ui.facing.insert(*attacker, battle_anim::facing(a, d));
                    ui.facing.insert(*defender, battle_anim::facing(d, a));
                }
                out.push(if matches!(event, BattleEvent::Shot { .. }) {
                    Anim::Shot {
                        attacker: *attacker,
                        defender: *defender,
                        dealt,
                    }
                } else {
                    Anim::Attack {
                        attacker: *attacker,
                        defender: *defender,
                        dealt,
                        taken,
                    }
                });
            }
            BattleEvent::UnitDied { unit } => out.push(Anim::Death { unit: *unit }),
            // The ground opens for a merging unit (`Battle_Unit_Tunnel`'s sound and its descent);
            // the unit that comes up simply stands there afterwards.
            BattleEvent::Merged { unit } => {
                out.push(Anim::Sound {
                    cast: crate::audio::fx(12),
                });
                out.push(Anim::Sink { unit: *unit });
            }
            BattleEvent::Surfaced { unit, cell } => {
                out.push(Anim::Sound {
                    cast: crate::audio::fx(12),
                });
                out.push(Anim::Rise {
                    unit: *unit,
                    to: *cell,
                });
            }
            // The vortex's round sounds like a small flyer (`Vortex_Combat_Round`).
            BattleEvent::VortexMoved { .. } => out.push(Anim::Sound {
                cast: crate::audio::fx(7),
            }),
            // Each bolt of Call Lightning is a stroke of its own with its own sound
            // (`Apply_Call_Lightning` plays `Animate_Lightning_Bolt` for each).
            BattleEvent::LightningStruck { unit } => {
                if let Some(cell) = cell_of(*unit) {
                    out.extend(self.lightning_bolt(cell));
                }
            }
            // A fizzled spell is announced with the standard click (`CMB_CounterMessage`).
            BattleEvent::SpellCountered { .. } => out.push(Anim::Warning),
            BattleEvent::SpellCast { side, spell, .. } => {
                out.extend(self.spell_cast_sound(*spell));
                out.extend(self.spell_animation(ui, before, *spell, Ok(*side)));
            }
            BattleEvent::UnitSpellCast { unit, spell, .. } => {
                out.extend(self.spell_cast_sound(*spell));
                out.extend(self.spell_animation(ui, before, *spell, Err(*unit)));
            }
            _ => {}
        }
    }

    /// Run the animation clock; when the last one has played, show the real battle again.
    fn advance_animation(&mut self, ui: &mut BattleUi, dt: f32) {
        let mut started = None;
        let mut stepped = None;
        let mut again = None;
        if let Some((anim, t)) = ui.playing.as_mut() {
            let before = *t;
            *t += dt;
            // A spell on several squares sounds as each square's picture starts.
            if let Anim::Spell {
                fx: crate::spell_fx::SpellFx::Cell { .. } | crate::spell_fx::SpellFx::Chaos,
                cells,
                sound,
                ..
            } = anim
            {
                if battle_anim::a_square_starts(cells, before, *t) {
                    again = sound.clone();
                }
            }
            if let Anim::Move { unit, .. } = anim {
                // A sound for each square after the first, which sounded as the walk began.
                if (*t / battle_anim::STEP_TIME) as usize
                    > (before / battle_anim::STEP_TIME) as usize
                {
                    stepped = Some(*unit);
                }
            }
            if *t >= anim.duration() {
                ui.playing = None;
            }
        }
        if ui.playing.is_none() {
            ui.playing = ui.queue.pop_front().map(|a| (a, 0.0));
            started = ui.playing.as_ref().map(|(a, _)| a.clone());
        }
        if ui.playing.is_none() && ui.queue.is_empty() {
            ui.shown = None;
        }
        if let Some(anim) = started {
            self.hear_animation(ui, &anim);
        }
        if let Some(unit) = stepped {
            self.hear_step(ui, unit);
        }
        if again.is_some() {
            self.audio.effect(again);
        }
    }

    /// The unit of the battle as it is shown now.
    fn shown_unit<'a>(&'a self, ui: &'a BattleUi, id: usize) -> Option<&'a BattleUnit> {
        ui.shown
            .as_ref()
            .or_else(|| self.game.battle())
            .and_then(|b| b.unit(id))
    }

    fn unit_sound(&self, ui: &mut BattleUi, id: usize) -> Option<f4x_extract::sound::UnitSound> {
        let unit = self.shown_unit(ui, id)?;
        let def = self.game.content().rules.units.get(unit.unit_id?);
        self.audio.table.units.get(&def.num).cloned()
    }

    /// The sound that goes with an animation as it starts.
    fn hear_animation(&mut self, ui: &mut BattleUi, anim: &Anim) {
        let key = match anim {
            Anim::Move { unit, .. } => self
                .unit_sound(ui, *unit)
                .and_then(|s| s.step().map(str::to_string)),
            Anim::Attack { attacker, .. } => self
                .unit_sound(ui, *attacker)
                .and_then(|s| s.blow().map(str::to_string)),
            Anim::Shot { attacker, .. } => self.shown_unit(ui, *attacker).and_then(|u| {
                let number = u
                    .unit_id
                    .map(|id| self.game.content().rules.units.get(id).num);
                number.and_then(crate::audio::cannon_sound).or_else(|| {
                    crate::audio::shot_sound(missile_type(&self.art.icons().missiles, u))
                })
            }),
            Anim::Warning => Some(crate::audio::warning()),
            Anim::Sound { cast } => Some(cast.clone()),
            _ => None,
        };
        self.audio.effect(key);
    }

    fn hear_step(&mut self, ui: &mut BattleUi, unit: usize) {
        let key = self
            .unit_sound(ui, unit)
            .and_then(|s| s.step().map(str::to_string));
        self.audio.effect(key);
    }

    /// The animation that plays the cast sound of a spell, if the table has one.
    fn spell_cast_sound(&self, spell: f4x_def::rules::SpellId) -> Option<Anim> {
        let num = self.game.content().rules.spells.get(spell).num;
        self.audio
            .table
            .spells
            .get(&num)
            .map(|cast| Anim::Sound { cast: cast.clone() })
    }

    /// How a unit of the battle being drawn looks right now.
    /// The ids of the lasting spells on a unit: those it came with and those cast in the battle.
    fn unit_spell_ids(&self, u: &BattleUnit) -> Vec<SpellId> {
        u.enchantments
            .iter()
            .copied()
            .chain(u.lasting().iter().map(|l| l.spell))
            .collect()
    }

    /// How the unit bleeds from the blow or shot being played, if it is a party to it.
    fn blood_of(&self, ui: &mut BattleUi, u: &BattleUnit) -> Option<battle_anim::Blood> {
        let (anim, t) = ui.playing.as_ref()?;
        let (damage, landed) = match *anim {
            Anim::Attack {
                attacker,
                defender,
                dealt,
                taken,
            } => {
                let damage = if u.id == defender {
                    dealt
                } else if u.id == attacker {
                    taken
                } else {
                    0
                };
                (damage, *t - anim.duration() * 0.4)
            }
            Anim::Shot {
                defender, dealt, ..
            } if u.id == defender => (dealt, *t - anim.duration() * battle_anim::SHOT_FLIGHT),
            _ => (0, 0.0),
        };
        battle_anim::blood(u.figures, u.per_figure(), damage, landed)
    }

    fn visual_of(&self, ui: &mut BattleUi, battle: &Battle, id: usize) -> Visual {
        let Some(u) = battle.unit(id) else {
            return Visual::still((0, 0), 2);
        };
        let base = ui.facing.get(&id).copied().unwrap_or(2);
        if let Some((anim, t)) = &ui.playing {
            if let Some(v) = battle_anim::visual_in(anim, *t, id, u.cell, base) {
                return v;
            }
            let other = match anim {
                Anim::Attack {
                    attacker, defender, ..
                }
                | Anim::Shot {
                    attacker, defender, ..
                } => {
                    let o = if *attacker == id { defender } else { attacker };
                    battle.unit(*o).map(|o| o.cell)
                }
                _ => None,
            };
            if let Some(other) = other {
                if let Some(v) = battle_anim::visual_between(anim, *t, id, u.cell, other, base) {
                    return v;
                }
            }
        }
        Visual::still(u.cell, base)
    }

    /// Select the next unit of the human's side that can still act.
    /// Pick the next thing to move: my unfinished units in turn, then my vortices that have not
    /// moved, then round to the first unit again.
    fn select_next(&mut self, ui: &mut BattleUi, after: Option<usize>) {
        let Some(battle) = self.game.battle() else {
            return;
        };
        let ids: Vec<usize> = battle
            .active_units(battle.active)
            .filter(|u| unfinished(u))
            .map(|u| u.id)
            .collect();
        let vortices: Vec<usize> = (0..battle.vortices.len())
            .filter(|&i| battle.vortices[i].owner == battle.active && !battle.vortices[i].steered)
            .collect();
        let was_steering = ui.steering.take();
        ui.selected = None;
        match was_steering {
            Some(v) => match vortices.iter().copied().find(|&i| i > v) {
                Some(next) => ui.steering = Some(next),
                None => ui.selected = ids.first().copied(),
            },
            None => match ids.iter().copied().find(|&i| after.is_none_or(|a| i > a)) {
                Some(unit) => ui.selected = Some(unit),
                None => match vortices.first() {
                    Some(&v) => ui.steering = Some(v),
                    None => ui.selected = ids.first().copied(),
                },
            },
        }
    }

    pub(crate) fn open_battle_screen(&mut self) {
        let page = self.new_battle_page();
        self.open_page(Screen::Battle, page);
    }

    pub(crate) fn battle_screen(&mut self, ui: &mut BattleUi, input: &Input) {
        let dt = get_frame_time();
        self.advance_animation(ui, dt);
        scroll_view(ui, input, dt);
        // While orders animate, the battle as it was is drawn; afterwards the real one.
        let animating = ui.animating();
        let over = self.modals.has(crate::modal::kind::COMBAT_RESULT);
        let Some(battle) = ui
            .shown
            .clone()
            .or_else(|| self.game.battle().cloned())
            .or_else(|| over.then(|| ui.last_drawn.clone()).flatten())
        else {
            ui.last_drawn = None;
            self.screen = Screen::Map;
            return;
        };
        if !over {
            ui.last_drawn = Some(battle.clone());
        }
        if ui.names.len() != battle.units.len() {
            ui.names = battle
                .units
                .iter()
                .map(|u| self.battle_unit_term(u))
                .collect();
        }
        // A unit's sheet over the fight: the field stays as it is and takes no clicks.
        if let Some(mut sheet) = ui.sheet.take() {
            self.draw_battle(ui, &battle, false, None, &Input::default());
            crate::page::Page::frame(&mut sheet, self, input);
            if !sheet.closed {
                ui.sheet = Some(sheet);
            }
            return;
        }
        // A box over the fight (a dispel's notices) stops it until it is clicked away.
        if self.under_modal {
            self.draw_battle(ui, &battle, false, None, input);
            return;
        }
        // The map's keys of the game menu and the quick save work here too (task 867).
        if self.battle_game_keys(input) {
            return self.draw_battle(ui, &battle, false, None, &Input::default());
        }
        ui.ai_timer -= dt;

        let mine = Self::human_side(&battle);
        let auto = ui.auto;
        let my_turn = mine == Some(battle.active) && !animating && !auto;
        // The other side plays by itself, once nothing is moving; so does yours under Auto.
        if !animating
            && (auto || mine != Some(battle.active))
            && ui.ai_timer <= 0.0
            && self.game.in_battle()
        {
            ui.ai_timer = AI_DELAY;
            let order = f4x_ai::battle::cast::next_command(&battle)
                .unwrap_or_else(|| next_command(&battle));
            self.battle_order(ui, order);
            self.select_next(ui, None);
            return self.draw_battle(ui, &battle, my_turn, None, input);
        }

        // The view goes to a unit when it is picked.
        if ui.selected != ui.followed {
            ui.followed = ui.selected;
            if let Some(unit) = ui.selected.and_then(|i| battle.unit(i)) {
                ui.scroll = scroll_to(unit.cell, ui.turn);
            }
        }
        // Where the pointer is.
        let (scale, ox, oy) = Self::battle_view(ui.scroll);
        let mouse: Vec2 = input.mouse_position().into();
        let hovered = cell_at((mouse.x - ox) / scale, (mouse.y - oy) / scale, ui.turn)
            .filter(|&p| battle.map.is_playable(p))
            .filter(|_| !Self::on_field_button(mouse));

        if my_turn && !ui.info_open {
            self.battle_input(ui, &battle, hovered, input);
        }
        let battle = ui
            .shown
            .clone()
            .or_else(|| self.game.battle().cloned())
            .unwrap_or(battle);
        self.draw_battle(ui, &battle, my_turn, hovered, input);
        self.draw_battle_pointer(ui, &battle, my_turn && !ui.info_open, hovered, input);
        if ui.info_open {
            if let Some(info) = self.game.battle_info(HUMAN) {
                if self.draw_battle_info(&info, input) {
                    ui.info_open = false;
                }
            } else {
                ui.info_open = false;
            }
        }
    }

    /// The keys of the game that a fight takes from the map: the game menu, quick save and quick
    /// load. True when the battle screen is left (the slots, or a loaded game).
    fn battle_game_keys(&mut self, input: &Input) -> bool {
        if self.hotkeys.pressed("quick_save", input) {
            self.save_to(&self.player_dir.join(QUICKSAVE));
        }
        if self.hotkeys.pressed("quick_load", input) {
            if let Err(e) = self.load_from(&self.player_dir.join(QUICKSAVE)) {
                self.log
                    .push(self.text_with("log.load_failed", &Args::new().text("why", e)));
            }
            return true;
        }
        if self.hotkeys.pressed("game_menu", input) {
            self.open_slots(false);
            return true;
        }
        false
    }

    fn battle_input(
        &mut self,
        ui: &mut BattleUi,
        battle: &Battle,
        hovered: Option<Pos>,
        input: &Input,
    ) {
        if ui.confirm_cast.is_some() {
            return;
        }
        if let Some(ask) = ui.circle_ask.take() {
            match ask.answer.get() {
                Some(Some(at)) => {
                    let aim = SpellAim::UnitTo(ask.target, at);
                    self.battle_order(ui, cast_order(ask.unit, ask.spell, aim, ask.mana));
                    ui.selected = None;
                }
                Some(None) => self.log.push(self.text("log.cast_cancelled")),
                None => ui.circle_ask = Some(ask),
            }
            return;
        }
        if ui.aiming.is_some() || ui.spell_list || ui.fallen_list.is_some() {
            return self.spell_input(ui, battle, hovered, input);
        }
        if let Some(unit) = ui.placing {
            return self.placing_input(ui, battle, unit, hovered, input);
        }
        let selected = ui.selected;
        let sel_unit = selected
            .and_then(|i| battle.unit(i))
            .filter(|u| unfinished(u));

        if input.key_pressed(KeyCode::Tab) {
            self.select_next(ui, selected);
        }
        if input.key_pressed(KeyCode::Enter) || input.key_pressed(KeyCode::E) {
            self.battle_order(ui, BattleCommand::EndTurn);
            ui.selected = None;
            return;
        }
        if input.key_pressed(KeyCode::Space) || input.key_pressed(KeyCode::D) {
            if let Some(u) = sel_unit {
                self.battle_order(ui, BattleCommand::Done { unit: u.id });
                self.select_next(ui, Some(u.id));
            } else if ui.steering.is_some() {
                self.select_next(ui, None);
            }
            return;
        }
        if input.mouse_pressed(MouseButton::Right) {
            // A right-click on a unit opens its statistics sheet.
            if let Some(u) = hovered.and_then(|cell| Self::seen_unit_at(battle, cell)) {
                let id = u.id;
                ui.sheet = self.battle_sheet_over(battle, id);
                return;
            }
        }
        if input.mouse_pressed(MouseButton::Left) {
            // Clicks on the panel are the buttons' business.
            if self.on_map(ui, input.mouse_position().into()) {
                if let Some(cell) = hovered {
                    self.battle_click(ui, battle, cell);
                }
            }
        }
    }

    /// A merged unit is coming up: a click on a free square puts it there, Escape or a
    /// right-click leaves it under the ground for now.
    fn placing_input(
        &mut self,
        ui: &mut BattleUi,
        battle: &Battle,
        unit: usize,
        hovered: Option<Pos>,
        input: &Input,
    ) {
        if input.key_pressed(KeyCode::Escape) || input.mouse_pressed(MouseButton::Right) {
            ui.placing = None;
            return;
        }
        if !input.mouse_pressed(MouseButton::Left)
            || !self.on_map(ui, input.mouse_position().into())
        {
            return;
        }
        if let Some(to) = hovered.filter(|cell| battle.free_squares().contains(cell)) {
            ui.placing = None;
            self.battle_order(ui, BattleCommand::Surface { unit, to });
            ui.selected = Some(unit);
        }
    }

    fn battle_click(&mut self, ui: &mut BattleUi, battle: &Battle, cell: Pos) {
        let selected = ui.selected;
        // A vortex of mine is picked, then steered one square.
        if let Some(i) = battle.vortex_at(cell) {
            if battle.vortices[i].owner == battle.active && !battle.vortices[i].steered {
                ui.steering = Some(i);
                ui.selected = None;
                return;
            }
        }
        if let Some(i) = ui.steering.take() {
            let v = battle.vortices.get(i);
            if v.is_some_and(|v| distance(v.cell, cell) == 1) {
                self.battle_order(ui, BattleCommand::MoveVortex { index: i, to: cell });
                self.select_next(ui, None);
                return;
            }
        }
        let target = Self::seen_unit_at(battle, cell).map(|u| (u.id, u.side));
        let sel = selected
            .and_then(|i| battle.unit(i))
            .filter(|u| unfinished(u));
        match (target, sel) {
            // Pick one of my own units.
            (Some((id, side)), _) if side == battle.active => {
                ui.selected = Some(id);
                ui.steering = None;
            }
            // Hit an enemy: in melee when next to it, otherwise shoot.
            (Some((id, _)), Some(u)) if u.can_attack() => {
                let order = if distance(u.cell, cell) == 1 {
                    BattleCommand::Attack {
                        unit: u.id,
                        target: id,
                    }
                } else if can_shoot(battle, u) {
                    BattleCommand::Shoot {
                        unit: u.id,
                        target: id,
                    }
                } else {
                    return;
                };
                self.battle_order(ui, order);
                self.after_order(ui, u.id);
            }
            // A wall crusher strikes a wall section: with its blows next to it, or by shooting.
            (None, Some(u))
                if battle.map.has_wall(cell)
                    && u.has(Ability::new(69 /* wall_crusher */))
                    && u.side == Side::Attacker
                    && u.can_attack() =>
            {
                let order = if distance(u.cell, cell) == 1 {
                    BattleCommand::AttackWall { unit: u.id, cell }
                } else if can_shoot(battle, u) {
                    BattleCommand::ShootWall { unit: u.id, cell }
                } else {
                    return;
                };
                self.battle_order(ui, order);
                self.after_order(ui, u.id);
            }
            (None, Some(u)) if battle.reachable(u.id).contains_key(&cell) => {
                self.battle_order(
                    ui,
                    BattleCommand::Move {
                        unit: u.id,
                        to: cell,
                    },
                );
                self.after_order(ui, u.id);
            }
            _ => {}
        }
    }

    /// The human wizard's casting in the battle.
    fn my_caster(battle: &Battle) -> Option<f4x_battle::battle::BattleCaster> {
        battle.caster(Self::human_side(battle)?).copied()
    }

    /// Choose a spell from the list: cast it at once if it needs no target and no extra mana,
    /// otherwise wait for the target (and the amount of mana).
    fn pick_spell(&mut self, ui: &mut BattleUi, spell: &f4x_core::battle::spell::BattleSpell) {
        ui.spell_list = false;
        let cost = self.game.content().rules.spells.get(spell.spell).cost as i32;
        let unit = ui.spell_unit.take();
        let aimless = matches!(spell.target, SpellTarget::None | SpellTarget::Battlefield);
        if aimless && !spell.takes_extra_mana {
            self.battle_order(ui, cast_order(unit, spell.spell, SpellAim::None, 0));
            ui.selected = None;
            return;
        }
        // Animate Dead and Raise Dead choose among the fallen, who are not on the field to click.
        if [194, 136].contains(&spell.spell.num())
        /* animate_dead, raise_dead */
        {
            // Only the wizard raises the fallen.
            if unit.is_none() {
                ui.fallen_list = Some(spell.spell);
                ui.fallen_pick = None;
            }
            return;
        }
        let most = match unit {
            Some(u) => self
                .game
                .battle()
                .and_then(|b| b.unit(u))
                .map_or(cost, |u| u.mana.max(cost)),
            None => self
                .game
                .battle_spell_most_mana(HUMAN, spell.spell)
                .max(cost),
        };
        let tiles = if spell.target == SpellTarget::Tile {
            let aims: Vec<SpellAim> = match unit {
                Some(u) => self
                    .game
                    .legal_unit_casts()
                    .into_iter()
                    .filter(|(id, c)| *id == u && c.spell == spell.spell)
                    .flat_map(|(_, c)| c.aims)
                    .collect(),
                None => self
                    .game
                    .legal_battle_casts()
                    .into_iter()
                    .filter(|c| c.spell == spell.spell)
                    .flat_map(|c| c.aims)
                    .collect(),
            };
            aims.into_iter()
                .filter_map(|a| match a {
                    SpellAim::Tile(cell) => Some(cell),
                    _ => None,
                })
                .collect()
        } else {
            Vec::new()
        };
        ui.aiming = Some(Aiming {
            tiles,
            unit,
            spell: spell.spell,
            mana: cost,
            most,
            target: spell.target,
            takes_extra_mana: spell.takes_extra_mana,
        });
    }

    /// Keys and clicks while the spell list is open or a spell waits for its target.
    fn spell_input(
        &mut self,
        ui: &mut BattleUi,
        battle: &Battle,
        hovered: Option<Pos>,
        input: &Input,
    ) {
        if input.key_pressed(KeyCode::Escape) {
            ui.aiming = None;
            ui.spell_list = false;
            ui.spell_unit = None;
            ui.fallen_list = None;
            ui.fallen_pick = None;
            return;
        }
        let Some(mut aim) = ui.aiming.clone() else {
            return;
        };
        // More or less mana: Up/Down by one, Page Up/Down by five.
        let cost = self.game.content().rules.spells.get(aim.spell).cost as i32;
        let step = |up: KeyCode, down: KeyCode, by: i32| {
            i32::from(input.key_pressed(up)) * by - i32::from(input.key_pressed(down)) * by
        };
        if aim.takes_extra_mana {
            let change = step(KeyCode::Up, KeyCode::Down, 1)
                + step(KeyCode::PageUp, KeyCode::PageDown, 5)
                + step(KeyCode::Equal, KeyCode::Minus, 1);
            aim.mana = (aim.mana + change).clamp(cost, aim.most);
            ui.aiming = Some(aim.clone());
        }
        let aimless = matches!(aim.target, SpellTarget::None | SpellTarget::Battlefield);
        let target = if aimless {
            input.key_pressed(KeyCode::Enter).then_some(SpellAim::None)
        } else if input.mouse_pressed(MouseButton::Left) {
            let on_grid = self.on_map(ui, input.mouse_position().into());
            hovered
                .filter(|_| on_grid)
                .and_then(|cell| match aim.target {
                    SpellTarget::Tile => Some(SpellAim::Tile(cell)),
                    _ => Self::seen_unit_at(battle, cell).map(|u| SpellAim::Unit(u.id)),
                })
        } else {
            None
        };
        if let Some(target) = target {
            ui.aiming = None;
            // A recall with several summoning circles asks which one the unit goes to.
            if let SpellAim::Unit(unit) = target {
                if self.ask_recall_circle(ui, battle, &aim, unit) {
                    return;
                }
            }
            self.battle_order(
                ui,
                cast_order(
                    aim.unit,
                    aim.spell,
                    target,
                    if aim.takes_extra_mana {
                        aim.mana as u32
                    } else {
                        0
                    },
                ),
            );
            ui.selected = None;
        }
    }

    /// A recall of the battle unit `target` when the wizard has several summoning circles: open the
    /// list of the circles it may go to (not the one the fight is at). Whether it was opened.
    fn ask_recall_circle(
        &mut self,
        ui: &mut BattleUi,
        battle: &Battle,
        aim: &Aiming,
        target: usize,
    ) -> bool {
        let recall = self
            .game
            .content()
            .rules
            .spells
            .get(aim.spell)
            .has_hook(f4x_core::spell::special::RECALL);
        if !recall || !self.game.has_several_circles(HUMAN) {
            return false;
        }
        let cities: Vec<hecs::Entity> = self
            .circle_cities()
            .into_iter()
            .filter(|&c| self.circle_position(c) != battle.site)
            .collect();
        let answer = std::rc::Rc::new(std::cell::Cell::new(None));
        ui.circle_ask = Some(CircleAsk {
            unit: aim.unit,
            spell: aim.spell,
            mana: if aim.takes_extra_mana {
                aim.mana as u32
            } else {
                0
            },
            target,
            answer: answer.clone(),
        });
        let prompt = self.text("battle.choose_circle");
        self.pick_city(prompt, cities, move |app, city| {
            answer.set(Some(city.and_then(|c| app.circle_position(c))));
        });
        true
    }

    /// Whether the spell may be aimed at the unit or square (for the markers).
    fn spell_aim_ok(&self, battle: &Battle, aim: &Aiming, cell: Pos) -> bool {
        let Some(side) = Self::human_side(battle) else {
            return false;
        };
        match aim.target {
            SpellTarget::Tile => aim.tiles.contains(&cell),
            target => Self::seen_unit_at(battle, cell).is_some_and(|u| match target {
                SpellTarget::OwnUnit => u.side == side,
                SpellTarget::EnemyUnit => u.side != side,
                _ => true,
            }),
        }
    }

    /// The spells the wizard (or the unit whose list is open) can cast, in the small spell book
    /// over the field (`Combat_Spellbook_Screen`): each spell with what it costs now and a
    /// realm symbol for every time it could be paid for this turn; one that cannot be cast is
    /// greyed. A click on a spell picks it, the ribbon or Escape closes the book.
    fn draw_spell_list(&mut self, ui: &mut BattleUi, battle: &Battle, input: &Input) {
        let mut book = std::mem::take(&mut ui.book);
        self.spell_list_in(ui, &mut book, battle, input);
        ui.book = book;
    }

    /// The combat book of `draw_spell_list`, with the book state taken out of the battle's.
    fn spell_list_in(
        &mut self,
        ui: &mut BattleUi,
        book: &mut BookUi,
        battle: &Battle,
        input: &Input,
    ) {
        let unit = ui.spell_unit;
        let charges = unit.map_or_else(Vec::new, |u| self.game.battle_unit_charges(u));
        let mut spells: Vec<f4x_core::battle::spell::BattleSpell> = match unit {
            Some(u) => self
                .game
                .battle_unit_spells(u)
                .into_iter()
                .map(|s| f4x_core::battle::spell::BattleSpell {
                    spell: s.spell,
                    cost: s.cost,
                    takes_extra_mana: s.takes_extra_mana,
                    target: s.target,
                    castable: s.castable,
                })
                .collect(),
            None => self.game.battle_spells(HUMAN),
        };
        // The spells cast by charges that are all spent stay in the list, greyed, with the turns
        // until the next one is back.
        for c in charges.iter().filter(|c| c.left == 0) {
            let def = self.game.content().rules.spells.get(c.spell);
            spells.push(f4x_core::battle::spell::BattleSpell {
                spell: c.spell,
                cost: 0,
                takes_extra_mana: false,
                target: def.battle_target(),
                castable: false,
            });
        }
        // How many times the caster could pay: the skill left and the mana, or the unit's mana.
        let caster = Self::my_caster(battle);
        let limit = match unit.and_then(|u| battle.unit(u)) {
            Some(u) => u.mana,
            None => caster.map_or(0, |c| c.skill_left.min(c.mana.floor())),
        };
        let entries: HashMap<SpellId, crate::spellbook::CombatEntry> = spells
            .iter()
            .map(|s| {
                let charge = charges.iter().find(|c| c.spell == s.spell);
                let icons = if !s.castable {
                    0
                } else if let Some(c) = charge {
                    c.left as usize
                } else if s.cost <= 0 {
                    40
                } else {
                    ((limit / s.cost).max(1) as usize).min(40)
                };
                (
                    s.spell,
                    crate::spellbook::CombatEntry {
                        cost: s.cost,
                        extra: s.takes_extra_mana,
                        icons,
                        charges: charge.map(|c| (c.left, c.max, c.back_in)),
                    },
                )
            })
            .collect();
        let ids: Vec<SpellId> = spells.iter().map(|s| s.spell).collect();
        book.pages = self.book_pages(&ids, crate::spellbook::SMALL_PAGE);
        book.combat = Some(entries);
        let (pages, last) = (book.pages.len(), book.pages.len().max(2) - 2);
        book.left = book.left.min(last) & !1;
        let lay = Layout::new();
        let view = (lay.origin.x, lay.origin.y, lay.scale);
        if book.turn.is_some() && !self.book_turn_frame(book, input) {
            return;
        }
        let left = book.left;
        let (_, wheel) = input.mouse_wheel();
        let forward =
            input.key_pressed(KeyCode::Right) || input.key_pressed(KeyCode::F) || wheel < 0.0;
        let back = input.key_pressed(KeyCode::Left) || input.key_pressed(KeyCode::B) || wheel > 0.0;
        let click_in =
            |x: f32, y: f32, w: f32, h: f32| ui::hit(lay.rect((x, y, w, h)), true, input).clicked();
        if (forward || click_in(274.0, 14.0, 14.0, 13.0)) && left + 2 < pages {
            self.turn_book_page(book, true, input);
            return;
        }
        if (back || click_in(29.0, 14.0, 14.0, 13.0)) && left >= 2 {
            self.turn_book_page(book, false, input);
            return;
        }
        if click_in(175.0, 166.0, 19.0, 30.0) {
            ui.spell_list = false;
            ui.spell_unit = None;
            return;
        }
        book.draw_spellbook(self, &lay, view, input);
        if spells.is_empty() {
            self.draw_styled(
                view,
                &Style::nearest(1, Color::new(0.2, 0.12, 0.05, 1.0)),
                &self.text("battle.no_spell"),
                60.0,
                80.0,
            );
        }
        // Clicking a spell.
        for (side, page_i) in [(0usize, left), (1, left + 1)] {
            let Some(page) = book.pages.get(page_i) else {
                continue;
            };
            let x0 = if side == 0 { 32.0 } else { 164.0 };
            for (i, &id) in page.spells.iter().enumerate() {
                if click_in(x0, 29.0 + 22.0 * i as f32, 121.0, 17.0) {
                    if let Some(spell) = spells.iter().find(|s| s.spell == id && s.castable) {
                        self.pick_spell(ui, spell);
                        return;
                    }
                }
            }
        }
        // A unit with Creature Summoning also calls demons.
        let demons = unit
            .and_then(|u| battle.unit(u))
            .map_or(0, |u| u.casting.demons);
        if let (Some(u), true) = (unit, demons > 0) {
            let label = self.text_with("battle.summon_demon", &Args::new().count("n", demons));
            let can = self.game.can_summon_demon(u);
            if self.red_button_face_sized(&lay, &label, (100.0, 170.0), can, 70.0, input) {
                ui.spell_list = false;
                ui.spell_unit = None;
                self.battle_order(ui, BattleCommand::SummonDemon { unit: u });
                ui.selected = None;
            }
        }
    }

    /// The fallen of the wizard's army that the spell could bring back, to pick one from.
    fn draw_fallen_list(
        &mut self,
        ui: &mut BattleUi,
        battle: &Battle,
        spell: SpellId,
        input: &Input,
    ) {
        let fallen: Vec<usize> = self
            .game
            .legal_battle_casts()
            .into_iter()
            .find(|c| c.spell == spell)
            .map(|c| {
                c.aims
                    .into_iter()
                    .filter_map(|a| match a {
                        SpellAim::Unit(id) => Some(id),
                        _ => None,
                    })
                    .collect()
            })
            .unwrap_or_default();
        let name_term = self
            .names
            .spell_term(self.game.content().rules.spells.get(spell).num);
        let lay = Layout::new();
        let view = (lay.origin.x, lay.origin.y, lay.scale);
        let bw = self
            .art_picture("resource", 0, 0)
            .map_or(186.0, |t| crate::resolution::logical_w(&t));
        let title = self.text_with("battle.raise_which", &Args::new().term("spell", name_term));
        let title = self.bm_wrap(1, &title, bw - 20.0);
        let shown = fallen.len().min(FALLEN_SHOWN);
        let bh =
            16.0 + title.len() as f32 * FALLEN_ROW + 4.0 + shown.max(1) as f32 * FALLEN_ROW + 30.0;
        let (bx, by) = (
            ((crate::resolution::DESIGN_W - bw) / 2.0).floor(),
            ((crate::resolution::DESIGN_H - bh) / 2.0).floor(),
        );
        self.draw_stone_box(&lay, bx, by, bh);
        let gold = Ink::Set(font_ramp::NOTIFY_TEXT);
        let light = Ink::Set(font_ramp::DIALOG_TEXT);
        for (k, line) in title.iter().enumerate() {
            let y = by + 8.0 + k as f32 * FALLEN_ROW;
            self.stone_text(view, 1, gold, line, bx + bw / 2.0, y, Align::Center);
        }
        let first = by + 12.0 + title.len() as f32 * FALLEN_ROW;
        if fallen.is_empty() {
            let none = self.text("battle.no_fallen");
            self.stone_text(view, 1, light, &none, bx + bw / 2.0, first, Align::Center);
        }
        for (i, &id) in fallen.iter().take(shown).enumerate() {
            let Some(u) = battle.unit(id) else {
                continue;
            };
            let how = self.text(match u.fate() {
                Fate::Drained => "battle.fate_drained",
                _ => "battle.fate_slain",
            });
            let args = Args::new()
                .term("unit", self.battle_unit_term(u))
                .count("figures", u.figures_start)
                .text("how", how);
            let mut label = self.text_with("battle.fallen_row", &args);
            while label.chars().count() > 1 && self.art.text_width(1, &label) > bw - 20.0 {
                label.pop();
            }
            let y = first + i as f32 * FALLEN_ROW;
            let rect = lay.rect((bx + 6.0, y - 1.0, bw - 12.0, FALLEN_ROW));
            let state = ui::hit(rect, true, input);
            let picked = ui.fallen_pick == Some(id);
            if picked || state.hovered() {
                let shade = if picked { 0.62 } else { 0.5 };
                draw_rectangle(
                    rect.x,
                    rect.y,
                    rect.w,
                    rect.h,
                    Color::new(shade, shade * 0.76, shade * 0.52, 1.0),
                );
            }
            let ink = if picked { gold } else { light };
            self.stone_text(view, 1, ink, &label, bx + 9.0, y, Align::Left);
            if state.clicked() {
                ui.fallen_pick = Some(id);
            }
        }
        let (ok_label, cancel_label) = (self.text("ui.ok"), self.text("ui.cancel"));
        let at = by + bh - 24.0;
        let can = ui.fallen_pick.is_some();
        let ok =
            self.red_button_face_sized(&lay, &ok_label, (bx + bw - 88.0, at), can, 52.0, input);
        let cancel =
            self.red_button_face_sized(&lay, &cancel_label, (bx + 36.0, at), true, 52.0, input);
        if cancel {
            ui.fallen_list = None;
            ui.fallen_pick = None;
        } else if let (Some(id), true) = (
            ui.fallen_pick,
            ok || (can && input.key_pressed(KeyCode::Enter)),
        ) {
            ui.fallen_list = None;
            ui.fallen_pick = None;
            self.battle_order(
                ui,
                BattleCommand::Cast {
                    spell,
                    aim: SpellAim::Unit(id),
                    mana: 0,
                },
            );
            ui.selected = None;
        }
    }

    /// The prompt for the spell waiting for its target, and the squares it can be aimed at.
    fn draw_aiming(
        &mut self,
        ui: &mut BattleUi,
        battle: &Battle,
        hovered: Option<Pos>,
        origin: (f32, f32, f32),
    ) {
        let Some(aim) = ui.aiming.clone() else {
            return;
        };
        let (ox, oy, scale) = origin;
        for gy in 0..GRID_H {
            for gx in 0..GRID_W {
                let cell = (gx, gy);
                if self.spell_aim_ok(battle, &aim, cell) {
                    let (x, y) = cell_origin(cell, ui.turn);
                    let hot = hovered == Some(cell);
                    let color = if hot {
                        Color::new(0.9, 0.4, 1.0, 1.0)
                    } else {
                        Color::new(0.7, 0.3, 0.9, 0.6)
                    };
                    diamond(ox + x * scale, oy + y * scale, scale, color, hot);
                }
            }
        }
        let name_term = self
            .names
            .spell_term(self.game.content().rules.spells.get(aim.spell).num);
        let aimless = matches!(aim.target, SpellTarget::None | SpellTarget::Battlefield);
        let mut text = self.text_with(
            if aimless {
                "battle.aim_enter"
            } else {
                "battle.aim_click"
            },
            &Args::new().term("spell", name_term),
        );
        if aim.takes_extra_mana {
            let args = Args::new().count("mana", aim.mana).count("most", aim.most);
            text += &self.text_with("battle.aim_mana", &args);
        }
        text += &self.text("battle.aim_cancel");
        // A dark strip behind the line so it reads over any ground.
        let lay = Layout::new();
        let width = self.art.text_width(1, &text) + 8.0;
        let strip = lay.rect((2.0, 2.0, width, 12.0));
        draw_rectangle(
            strip.x,
            strip.y,
            strip.w,
            strip.h,
            Color::new(0.0, 0.0, 0.0, 0.6),
        );
        let view = (lay.origin.x, lay.origin.y, lay.scale);
        let gold = Ink::Set(font_ramp::NOTIFY_TEXT);
        self.stone_text(view, 1, gold, &text, 6.0, 4.0, Align::Left);
    }

    /// Keep the selection on a unit that can still act.
    fn after_order(&mut self, ui: &mut BattleUi, unit: usize) {
        let still = self
            .game
            .battle()
            .and_then(|b| b.unit(unit))
            .is_some_and(unfinished);
        if !still {
            self.select_next(ui, Some(unit));
        }
    }

    fn draw_battle(
        &mut self,
        ui: &mut BattleUi,
        battle: &Battle,
        my_turn: bool,
        hovered: Option<Pos>,
        input: &Input,
    ) {
        clear_background(Color::new(0.03, 0.03, 0.05, 1.0));
        let (scale, ox, oy) = Self::battle_view(ui.scroll);
        let dpi = screen_dpi_scale();
        // The field is drawn over the whole width of the window: a turned field is wider than the
        // original's 320 pixels, and a window wider than that has room for it.
        let mut clip_rect = Layout::new().rect((0.0, 0.0, crate::resolution::DESIGN_W, 164.0));
        (clip_rect.x, clip_rect.w) = (0.0, screen_width());
        clip(Some((
            (clip_rect.x * dpi) as i32,
            (clip_rect.y * dpi) as i32,
            (clip_rect.w * dpi) as i32,
            (clip_rect.h * dpi) as i32,
        )));
        let turn = ui.turn;
        let at = |pos: Pos| -> (f32, f32) {
            let (x, y) = cell_origin(pos, turn);
            (ox + x * scale, oy + y * scale)
        };
        let plane = battle.site.map_or(Plane::Arcanus, |site| site.plane);

        let selected = ui.selected.and_then(|i| battle.unit(i));
        let reach = match (selected, my_turn) {
            (Some(u), true) if unfinished(u) => battle.reachable(u.id),
            _ => Default::default(),
        };

        // The squares a merged unit may come up on.
        let landing = if my_turn && ui.placing.is_some() {
            battle.free_squares()
        } else {
            Vec::new()
        };
        // Ground and roads, then reach markers.
        self.draw_ground(battle, plane, (ox, oy, scale), turn);
        for gy in 0..GRID_H {
            for gx in 0..GRID_W {
                let pos = (gx, gy);
                if reach.contains_key(&pos) || landing.contains(&pos) {
                    let (sx, sy) = at(pos);
                    diamond(sx, sy, scale, Color::new(0.4, 0.7, 1.0, 0.28), true);
                }
            }
        }
        // Grid lines help to judge distance; a square nobody can enter is dimmed (the original's
        // field size setting shuts the outer ones, a structure's square is one too).
        for gy in 0..GRID_H {
            for gx in 0..GRID_W {
                let (sx, sy) = at((gx, gy));
                if battle.map.is_playable((gx, gy)) {
                    diamond(sx, sy, scale, Color::new(0.0, 0.0, 0.0, 0.18), false);
                } else if battle.map.get((gx, gy)).is_some() {
                    diamond(sx, sy, scale, Color::new(0.0, 0.0, 0.0, 0.5), true);
                }
            }
        }
        if let Some(pos) = hovered {
            let (sx, sy) = at(pos);
            diamond(sx, sy, scale, Color::new(1.0, 1.0, 1.0, 0.8), false);
        }

        // Scenery, walls and the figures of the units, in the original's order
        // (`Set_Entity_Draw_Order`): row by row, then column by column, by the anchor of each
        // picture. Every figure is its own picture, so a house can stand between the figures of
        // one stack. Equal values draw the later made first.
        // A Wall of Stone that is rising is not in the battle being shown yet: take its squares
        // from the battle as it stands.
        let rising = ui.rising_wall();
        let after = rising
            .filter(|&(kind, _)| kind == battle_ground::STONE)
            .and_then(|_| self.game.battle().cloned());
        let mut items = self.scenery_pieces(after.as_ref().unwrap_or(battle), rising, turn);
        let mut looks: HashMap<(usize, bool), Visual> = HashMap::new();
        let viewer = Self::human_side(battle);
        // A merged unit that is coming up is not active in the battle shown, but is drawn.
        let rising_unit = match &ui.playing {
            Some((Anim::Rise { unit, .. }, _)) => Some(*unit),
            _ => None,
        };
        for u in battle.units.iter().filter(|u| {
            (u.is_active() || rising_unit == Some(u.id))
                && viewer.is_none_or(|v| battle.seen_by(v, u.id))
        }) {
            let vis = self.visual_of(ui, battle, u.id);
            looks.insert((u.id, false), vis);
            // A teleporter is on two squares while it fades out and in.
            let mut shown = vec![(false, vis.at)];
            if let Some((at, alpha)) = vis.twin {
                looks.insert(
                    (u.id, true),
                    Visual {
                        at,
                        alpha,
                        twin: None,
                        ..vis
                    },
                );
                shown.push((true, at));
            }
            // The ship whose deck this is has no figure: the deck is its picture. Its base and
            // health bar show on the square it is struck on.
            if u.sails && battle.map.is_ship_deck(u.cell) {
                continue;
            }
            let count = u.figures_start as usize;
            for (twin, at) in shown {
                let (x, y) = cell_origin_f(at, turn);
                for i in 0..(u.figures as usize).max(1) {
                    let (fx, fy) = battle_anim::figure_offset(count, i);
                    let anchor = (x + 14.0 + fx as f32, y + fy as f32);
                    items.push((
                        battle_ground::order_of(anchor),
                        Piece::Figure(u.id, i, twin),
                    ));
                }
            }
        }
        let mut order: Vec<usize> = (0..items.len()).collect();
        order.sort_by_key(|&i| (items[i].0, std::cmp::Reverse(i)));
        let mut keys: Vec<(usize, bool)> = looks.keys().copied().collect();
        keys.sort();
        for &key in &keys {
            self.draw_unit_base(battle, key.0, looks[&key], (ox, oy, scale), turn);
        }
        for i in order {
            match items[i].1 {
                Piece::Figure(id, index, twin) => {
                    let idle = ui.selected == Some(id) && my_turn;
                    let look = looks[&(id, twin)];
                    self.draw_unit_figure(
                        ui,
                        battle,
                        (id, index),
                        look,
                        idle,
                        (ox, oy, scale),
                        my_turn,
                    );
                }
                Piece::Wall(pos) if self.wall_picture_missing(battle, plane, pos, turn) => {
                    draw_wall(battle.map.wall(pos), at(pos), scale);
                }
                piece => self.draw_piece(battle, plane, piece, (ox, oy, scale), turn),
            }
        }
        for &key in &keys {
            self.draw_unit_overlay(battle, key.0, looks[&key], (ox, oy, scale), turn);
        }
        self.draw_missile(ui, battle, (ox, oy, scale));
        self.draw_spell_fx(ui, (ox, oy, scale));
        let vortex_art =
            crate::spell_of::spell_of(&self.game.content().rules, "battle_effect", Some("vortex"))
                .and_then(|num| self.art.spell_picture(num, &crate::spell_art::Role::Vortex));
        // The traps the human's side set: the other side does not see them.
        if let Some(side) = viewer {
            for t in battle.traps_seen_by(side) {
                let (sx, sy) = at(t.cell);
                let (cx, cy) = (sx + CELL_W * scale / 2.0, sy + CELL_H * scale / 2.0);
                let (w, h) = (CELL_W * scale / 4.0, CELL_H * scale / 4.0);
                let ink = Color::new(0.75, 0.15, 0.1, 0.9);
                draw_line(cx - w, cy - h, cx + w, cy + h, 2.0 * scale.max(1.0), ink);
                draw_line(cx - w, cy + h, cx + w, cy - h, 2.0 * scale.max(1.0), ink);
            }
        }
        for (i, v) in battle.vortices.iter().enumerate() {
            let (sx, sy) = at(v.cell);
            let (cx, cy) = (sx + CELL_W * scale / 2.0, sy + CELL_H * scale / 2.0);
            let spin = get_time() as f32 * 3.0;
            let figure = vortex_art.as_ref().and_then(|(lbx, entry)| {
                let frames = self.art.frames(lbx, *entry).max(1);
                let frame = (get_time() / 0.1) as usize % frames;
                self.art.picture(lbx, *entry, frame)
            });
            if let Some(tex) = figure {
                // Where a small spell picture stands on its square (`spell_point`).
                draw_texture_ex(
                    tex,
                    sx,
                    sy - 17.0 * scale,
                    WHITE,
                    DrawTextureParams {
                        dest_size: Some(crate::resolution::logical_size(tex) * scale),
                        ..Default::default()
                    },
                );
            }
            for k in 0..if figure.is_some() { 0 } else { 4 } {
                let r = (CELL_H * 0.9 - 3.0 * k as f32) * scale / 1.5;
                let a = spin + k as f32 * 1.1;
                draw_circle_lines(
                    cx + a.cos() * 3.0 * scale,
                    cy + a.sin() * 2.0 * scale,
                    r,
                    2.0,
                    Color::new(0.6 - 0.1 * k as f32, 0.3, 0.9, 0.9),
                );
            }
            if ui.steering == Some(i) {
                diamond(sx, sy, scale, GOLD, false);
            }
        }

        // Markers over everything: the selected unit and the blow just struck.
        if let Some(u) = selected {
            let (sx, sy) = at(u.cell);
            let blink = (get_time() * 3.0) as i64 % 2 == 0;
            diamond(sx, sy, scale, if blink { GOLD } else { WHITE }, false);
            if my_turn {
                if u.has(Ability::new(69 /* wall_crusher */))
                    && u.side == Side::Attacker
                    && u.can_attack()
                {
                    for wall in battle.map.standing_walls() {
                        if distance(u.cell, wall) == 1 || can_shoot(battle, u) {
                            let (wx, wy) = at(wall);
                            diamond(wx, wy, scale, Color::new(1.0, 0.6, 0.1, 0.9), false);
                        }
                    }
                }
                for e in battle
                    .active_units(u.side.other())
                    .filter(|e| battle.seen_by(u.side, e.id))
                {
                    let hit = if distance(u.cell, e.cell) == 1 {
                        u.can_attack()
                    } else {
                        can_shoot(battle, u) && u.can_attack()
                    };
                    if hit {
                        let (ex, ey) = at(e.cell);
                        diamond(ex, ey, scale, Color::new(1.0, 0.2, 0.2, 0.9), false);
                    }
                }
            }
        }
        self.draw_aiming(ui, battle, hovered, (ox, oy, scale));
        clip(None);
        self.draw_battle_panel(ui, battle, my_turn, hovered, input);
        self.draw_spell_overlay(ui);
        if my_turn && ui.spell_list {
            self.draw_spell_list(ui, battle, input);
        }
        if let Some(spell) = ui.fallen_list.filter(|_| my_turn) {
            self.draw_fallen_list(ui, battle, spell, input);
        }
        if let Some(order) = ui.confirm_cast.clone().filter(|_| my_turn) {
            self.draw_cast_anyway(ui, order, input);
        }
    }

    /// The question before a cast that would do nothing: Yes sends it again, confirmed.
    fn draw_cast_anyway(&mut self, ui: &mut BattleUi, order: BattleCommand, input: &Input) {
        let (BattleCommand::Cast { spell, .. } | BattleCommand::UnitCast { spell, .. }) = order
        else {
            ui.confirm_cast = None;
            return;
        };
        let name_term = self
            .names
            .spell_term(self.game.content().rules.spells.get(spell).num);
        let text = self.text_with("spell.cast_anyway", &Args::new().term("spell", name_term));
        match self.confirmation_box(&Layout::new(), &text, input) {
            Some(true) => {
                ui.confirm_cast = None;
                self.battle_order_as(ui, order, true);
            }
            Some(false) => ui.confirm_cast = None,
            None => {}
        }
    }

    #[allow(clippy::too_many_arguments)]
    /// The coloured base in the owner's banner, flat on the ground under a unit's figures.
    fn draw_unit_base(
        &mut self,
        battle: &Battle,
        id: usize,
        vis: Visual,
        (ox, oy, scale): (f32, f32, f32),
        turn: Turn,
    ) {
        let Some(u) = battle.unit(id) else {
            return;
        };
        let (x, y) = cell_origin_f(vis.at, turn);
        let (sx, sy) = (ox + x * scale, oy + y * scale);
        let banner = self.banner_color(battle.player_of(u.side).0);
        let fade = vis.alpha;
        diamond(
            sx,
            sy,
            scale,
            Color {
                a: 0.55 * fade,
                ..banner
            },
            true,
        );
        diamond(sx, sy, scale, Color { a: fade, ..banner }, false);
    }

    /// One figure of a unit (`(unit, figure)`), standing where the formation puts it. A unit
    /// whose figures are not extracted is drawn as its overland picture, with its first figure.
    #[allow(clippy::too_many_arguments)]
    fn draw_unit_figure(
        &mut self,
        ui: &mut BattleUi,
        battle: &Battle,
        (id, index): (usize, usize),
        vis: Visual,
        idle: bool,
        (ox, oy, scale): (f32, f32, f32),
        my_turn: bool,
    ) {
        let Some(u) = battle.unit(id) else {
            return;
        };
        let (x, y) = cell_origin_f(vis.at, ui.turn);
        let (sx, sy) = (ox + x * scale, oy + y * scale);
        let owner = battle.player_of(u.side).0;
        let banner = self.banner_color(owner);
        let banner_index = self.banner_index(owner);
        let units = &self.game.content().rules.units;
        let unit_type = u
            .unit_id
            .and_then(|id| self.art.unit_row(units.get(id).num));
        let frame = if idle && vis.frame == 1 {
            (get_time() * 3.0) as u8 % 3
        } else {
            vis.frame
        };
        let spent = my_turn && u.side == battle.active && !unfinished(u);
        let shade = if spent { 0.65 } else { 1.0 };
        // A unit held by a trap is drawn dull yellow.
        let held = if u.trapped > 0 { 0.6 } else { 1.0 };
        let tint = Color::new(
            shade,
            shade * (1.0 - 0.6 * vis.hurt),
            shade * (1.0 - 0.6 * vis.hurt) * held,
            vis.alpha,
        );
        let ids = self.unit_spell_ids(u);
        let mut has_art = false;
        if let Some(ty) = unit_type {
            let count = u.figures_start as usize;
            let (fx, fy) = battle_anim::figure_offset(count, index);
            let blood = self.blood_of(ui, u);
            let bleeding = blood
                .filter(|b| index < b.lost)
                .and_then(|b| battle_anim::blood_frame(u.id, index, b).map(|f| (b.gibs, f)));
            // The fourth frame of the blood: the figure is gone.
            let gone = bleeding.is_some_and(|(_, f)| f == 3);
            let glow = enchantment_realm(&self.art.spells().glow, battle, u, &ids);
            let step = (get_time() * 8.0) as usize;
            let figure = (ty, ui.turn.facing(vis.facing), frame, banner_index);
            // Black Sleep greys a figure, Warp Creature turns it red and inside out.
            let effects = u.effects(&self.game.content().rules);
            let effect = if battle.now_of(u).is_invisible() {
                Some(FigureEffect::Revealed)
            } else if effects.contains(UnitEffect::WarpCreature) {
                Some(FigureEffect::Warped)
            } else if effects.contains(UnitEffect::BlackSleep) {
                Some(FigureEffect::Asleep)
            } else {
                None
            };
            let tex = match (effect, glow) {
                (Some(effect), _) => self.art.affected_figure(figure, effect),
                (None, Some(realm)) => self.art.glowing_figure(figure, realm, step),
                (None, None) => {
                    self.art
                        .figure(ty, ui.turn.facing(vis.facing), frame, banner_index)
                }
            };
            has_art = tex.is_some() && index < u.figures as usize;
            if let Some(tex) = tex.filter(|_| !gone && index < u.figures as usize) {
                let native = crate::resolution::logical_size(tex);
                // A unit sinking into the ground is drawn lower and cut off at the line
                // its feet stood on.
                let sunk = vis.sink.clamp(0.0, native.y);
                let size = vec2(native.x, native.y - sunk) * scale;
                // Standing on the bottom corner of the square, the figure rising from
                // there; the formation's offsets only move the figures about it (a lone
                // figure's offset is (1, 8)).
                draw_texture_ex(
                    tex,
                    sx + (CELL_W / 2.0 - native.x / 2.0 + (fx - 1) as f32) * scale,
                    sy + (CELL_H - native.y + sunk + (fy - 8) as f32) * scale,
                    tint,
                    DrawTextureParams {
                        dest_size: Some(size),
                        source: Some(crate::resolution::pixel_rect(Rect::new(
                            0.0,
                            0.0,
                            native.x,
                            native.y - sunk,
                        ))),
                        ..Default::default()
                    },
                );
                if let Some((gibs, f)) = bleeding {
                    let top = (
                        sx + (CELL_W / 2.0 - native.x / 2.0 + (fx - 1) as f32 + 10.0) * scale,
                        sy + (CELL_H - native.y + (fy - 8) as f32 + 12.0) * scale,
                    );
                    if let Some(blood) = self.art.picture("cmbtcity", 23 + gibs, f) {
                        draw_texture_ex(
                            blood,
                            top.0,
                            top.1,
                            WHITE,
                            DrawTextureParams {
                                dest_size: Some(crate::resolution::logical_size(blood) * scale),
                                ..Default::default()
                            },
                        );
                    }
                }
            }
        }
        if !has_art && index == 0 {
            // No figures extracted: the overland picture stands in.
            let cx = sx + CELL_W * scale / 2.0;
            let file = unit_type
                .and_then(|row| self.art.unit_file(row))
                .map(str::to_string);
            let icon = file.and_then(|f| self.art.file_picture(&f, 0));
            let base = sy + CELL_H * scale;
            match icon {
                Some(tex) => {
                    let size = crate::resolution::logical_size(tex) * scale * 1.3;
                    draw_texture_ex(
                        tex,
                        cx - size.x / 2.0,
                        base - size.y,
                        tint,
                        DrawTextureParams {
                            dest_size: Some(size),
                            ..Default::default()
                        },
                    );
                }
                None => draw_circle(cx, base - 6.0 * scale, 6.0 * scale, banner),
            }
        }
    }

    /// What goes over everything on the field: a curse's picture over the square, and the health
    /// bar and figure count under the feet.
    fn draw_unit_overlay(
        &mut self,
        battle: &Battle,
        id: usize,
        vis: Visual,
        (ox, oy, scale): (f32, f32, f32),
        turn: Turn,
    ) {
        let Some(u) = battle.unit(id) else {
            return;
        };
        let (x, y) = cell_origin_f(vis.at, turn);
        let (sx, sy) = (ox + x * scale, oy + y * scale);
        let fade = vis.alpha;
        let cx = sx + CELL_W * scale / 2.0;
        // A unit held by a trap: a red bar under it, one tick for each turn it has left.
        if u.trapped > 0 {
            let tick = CELL_W * scale / 8.0;
            for i in 0..u.trapped {
                let x = sx + tick * (i as f32 * 1.5 + 1.0);
                draw_rectangle(
                    x,
                    sy + CELL_H * scale - 3.0 * scale,
                    tick,
                    2.0 * scale,
                    Color::new(0.8, 0.15, 0.1, fade),
                );
            }
        }
        let ids = self.unit_spell_ids(u);
        let curse =
            crate::unit_sheet::curse_spell(&self.art.spells().curses, &ids).and_then(|spell| {
                let id = &self.game.content().rules.spells.get(spell).num;
                self.art.spell_picture(*id, &crate::spell_art::Role::Curse)
            });
        if let Some((file, entry)) = curse {
            let frame = (get_time() * 8.0) as usize % 8;
            if let Some(tex) = self.art.picture(&file, entry, frame) {
                draw_texture_ex(
                    tex,
                    sx + (14.0 - 13.0) * scale,
                    sy - 15.0 * scale,
                    Color::new(1.0, 1.0, 1.0, vis.alpha),
                    DrawTextureParams {
                        dest_size: Some(crate::resolution::logical_size(tex) * scale),
                        ..Default::default()
                    },
                );
            }
        }
        if fade < 1.0 {
            return;
        }
        // Health bar and figure count under the feet.
        let (bw, bh) = (CELL_W * scale * 0.6, (2.0 * scale).max(2.0));
        let bar_rect = Rect::new(cx - bw / 2.0, sy + (CELL_H + 1.0) * scale, bw, bh);
        let frac = u.health();
        let color = if frac > 0.5 {
            Color::new(0.2, 0.8, 0.2, 1.0)
        } else if frac > 0.25 {
            Color::new(0.9, 0.8, 0.2, 1.0)
        } else {
            Color::new(0.9, 0.2, 0.2, 1.0)
        };
        bar(bar_rect, frac, color);
        let ts = scale.floor().max(1.0);
        self.draw_styled(
            (0.0, 0.0, ts),
            &Style::outlined(1),
            &u.figures.to_string(),
            (bar_rect.x + bar_rect.w + 2.0) / ts,
            (bar_rect.y - 3.0 * scale) / ts,
        );
    }

    /// The arrow or bolt in flight during a shot.
    fn draw_missile(
        &mut self,
        ui: &mut BattleUi,
        battle: &Battle,
        (ox, oy, scale): (f32, f32, f32),
    ) {
        let Some((
            Anim::Shot {
                attacker, defender, ..
            },
            t,
        )) = ui.playing.clone()
        else {
            return;
        };
        let Some(progress) = battle_anim::missile_progress(t) else {
            return;
        };
        let (Some(a), Some(d)) = (battle.unit(attacker), battle.unit(defender)) else {
            return;
        };
        // One missile for each figure of the shooter (`Make_Missiles`), each from its figure to
        // one of the target's, travelling from 10 to 100 percent of the way.
        let kind = missile_type(&self.art.icons().missiles, a);
        let count = a.figures.max(1) as usize;
        let targets = d.figures.max(1) as usize;
        let percent = 10.0 + 90.0 * progress;
        let frame = (get_time() * 12.0) as usize % 3;
        let spot = |cell: Pos, (fx, fy): (i32, i32)| {
            let (x, y) = cell_origin(cell, ui.turn);
            (x + 14.0 + fx as f32, y + fy as f32)
        };
        for i in 0..count {
            let (sfx, sfy) = battle_anim::figure_offset(count, i);
            let (dfx, dfy) = battle_anim::figure_offset(count, i % targets);
            let from = spot(a.cell, (sfx, sfy - 8));
            let to = spot(d.cell, (dfx, dfy - 8));
            // The direction is aimed from the shooter's cell, 8 pixels down.
            let aim = spot(a.cell, (0, 8));
            let angle = (to.1 - aim.1)
                .atan2(to.0 - aim.0)
                .to_degrees()
                .rem_euclid(360.0);
            let direction = match angle {
                a if !(22.0..=337.0).contains(&a) => 2,
                a if a < 69.0 => 3,
                a if a < 112.0 => 4,
                a if a < 158.0 => 5,
                a if a < 202.0 => 6,
                a if a < 248.0 => 7,
                a if a < 292.0 => 0,
                _ => 1,
            };
            let x = from.0 + (to.0 - from.0) * percent / 100.0;
            let mut y = from.1 + (to.1 - from.1) * percent / 100.0;
            // Arrows and thrown rocks fly in an arc.
            if matches!(kind, 1 | 4 | 5) {
                y += ((percent - 50.0) / 4.0).abs();
            }
            match self.art.picture("cmbmagic", kind * 8 + direction, frame) {
                Some(tex) => draw_texture_ex(
                    tex,
                    ox + (x - 14.0) * scale,
                    oy + (y - 22.0) * scale,
                    WHITE,
                    DrawTextureParams {
                        dest_size: Some(crate::resolution::logical_size(tex) * scale),
                        ..Default::default()
                    },
                ),
                None => draw_circle(
                    ox + x * scale,
                    oy + y * scale,
                    2.0 * scale,
                    Color::new(1.0, 0.9, 0.5, 1.0),
                ),
            }
        }
    }

    fn player_label(&self, player: f4x_core::player::PlayerId) -> String {
        if player == f4x_core::player::MONSTERS {
            return self.text("battle.monsters");
        }
        self.player_name(player).unwrap_or_else(|| "?".to_string())
    }
}

/// Scale and origin (screen position of the native origin) for a grid fitted into
/// `width` by `height`.
/// A section of the city's wall: a block of grey stone, or a heap of rubble where it fell.
fn draw_wall(wall: Wall, (sx, sy): (f32, f32), scale: f32) {
    let (w, h) = (CELL_W * scale, CELL_H * scale);
    let (top, left, right) = match wall {
        Wall::Standing => (
            Color::new(0.62, 0.6, 0.56, 1.0),
            Color::new(0.4, 0.38, 0.35, 1.0),
            Color::new(0.5, 0.48, 0.44, 1.0),
        ),
        _ => (
            Color::new(0.35, 0.3, 0.26, 0.9),
            Color::new(0.25, 0.22, 0.19, 0.9),
            Color::new(0.3, 0.26, 0.22, 0.9),
        ),
    };
    let rise = if wall == Wall::Standing {
        h * 1.1
    } else {
        h * 0.25
    };
    let (cx, mid_y) = (sx + w / 2.0, sy + h / 2.0);
    let (bottom, west, east, north) = (
        vec2(cx, sy + h),
        vec2(sx, mid_y),
        vec2(sx + w, mid_y),
        vec2(cx, sy),
    );
    let up = vec2(0.0, -rise);
    draw_triangle(west, bottom, west + up, left);
    draw_triangle(bottom, bottom + up, west + up, left);
    draw_triangle(bottom, east, east + up, right);
    draw_triangle(bottom, bottom + up, east + up, right);
    draw_triangle(north + up, east + up, west + up, top);
    draw_triangle(bottom + up, east + up, west + up, top);
}

pub(crate) fn diamond(sx: f32, sy: f32, scale: f32, color: Color, fill: bool) {
    let (w, h) = (CELL_W * scale, CELL_H * scale);
    let top = vec2(sx + w / 2.0, sy);
    let right = vec2(sx + w, sy + h / 2.0);
    let bottom = vec2(sx + w / 2.0, sy + h);
    let left = vec2(sx, sy + h / 2.0);
    if fill {
        draw_triangle(top, right, bottom, color);
        draw_triangle(top, bottom, left, color);
    } else {
        let t = (scale * 0.8).max(1.0);
        draw_line(top.x, top.y, right.x, right.y, t, color);
        draw_line(right.x, right.y, bottom.x, bottom.y, t, color);
        draw_line(bottom.x, bottom.y, left.x, left.y, t, color);
        draw_line(left.x, left.y, top.x, top.y, t, color);
    }
}

/// The battle is its own page, over whatever the screen was.
impl Page for BattleUi {
    fn spell_at(&self, _app: &App, x: f32, y: f32) -> Option<crate::spell_help::SpellHit> {
        // Only while the combat book lies open.
        self.spell_list.then(|| self.book.book_spell_at(x, y))?
    }

    fn animating(&self) -> bool {
        self.shown.is_some()
    }

    fn test_effect(&mut self, app: &mut App, kind: &str) {
        if let Some(alias) = kind.strip_prefix("fx-") {
            let num = {
                let spells = &app.game.content().rules.spells;
                spells
                    .iter()
                    .find(|(_, d)| d.id == alias)
                    .map(|(_, d)| d.num)
            };
            if let Some(num) = num {
                app.test_spell_fx(self, num);
            }
            return;
        }
        if let Some(id) = kind.strip_prefix("sheet-").and_then(|n| n.parse().ok()) {
            if let Some(battle) = app.game.battle().cloned() {
                self.sheet = app.battle_sheet_over(&battle, id);
            }
            return;
        }
        // `turn-N`: the view turned N quarter turns.
        if let Some(n) = kind
            .strip_prefix("turn-")
            .and_then(|n| n.parse::<u8>().ok())
        {
            self.turn = (0..n % 4).fold(Turn::NONE, |t, _| t.step(false));
            return;
        }
        match kind {
            "spell-book" => self.spell_list = true,
            "info" => self.info_open = true,
            "shot" => {
                let Some(battle) = app.game.battle() else {
                    return;
                };
                let sides = |side| battle.units.iter().find(|u| u.side == side).map(|u| u.id);
                if let (Some(attacker), Some(defender)) =
                    (sides(Side::Attacker), sides(Side::Defender))
                {
                    self.shown = Some(battle.clone());
                    self.playing = Some((
                        Anim::Shot {
                            attacker,
                            defender,
                            dealt: 6,
                        },
                        0.7,
                    ));
                }
            }
            _ => {}
        }
    }

    fn frame(&mut self, app: &mut App, input: &Input) {
        app.battle_screen(self, input);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_open_combat_book_gives_a_spells_help_with_its_price_here() {
        let app = App::for_test();
        let spell = SpellId::new(82 /* fire_bolt */);
        let mut ui = BattleUi::default();
        ui.book.pages = app.book_pages(&[spell], crate::spellbook::SMALL_PAGE);
        let entry = crate::spellbook::CombatEntry {
            cost: 7,
            extra: false,
            icons: 1,
            charges: None,
        };
        ui.book.combat = Some(HashMap::from([(spell, entry)]));
        // The first entry of the left page.
        let (x, y) = (40.0, 35.0);
        assert_eq!(ui.spell_at(&app, x, y), None, "the book is shut");
        ui.spell_list = true;
        let hit = ui.spell_at(&app, x, y).expect("the first spell");
        assert_eq!((hit.spell, hit.cost_here), (spell, Some(7)));
        assert_eq!(ui.spell_at(&app, 200.0, 35.0), None, "an empty page");
    }

    #[test]
    fn a_square_is_found_by_its_centre() {
        for pos in [(0, 0), (10, 11), (20, 21), (3, 18)] {
            let (x, y) = cell_origin(pos, Turn::NONE);
            assert_eq!(
                cell_at(x + CELL_W / 2.0, y + CELL_H / 2.0, Turn::NONE),
                Some(pos)
            );
        }
    }

    /// A real battle (a fight with a monster outside any city) and a unit of the human's in it.
    fn real_battle() -> Result<(App, Battle), Box<dyn std::error::Error>> {
        let mut app = App::for_test();
        let attackers = app.game.units().player_units(crate::view::HUMAN);
        let pos = attackers
            .first()
            .and_then(|&u| app.game.units().unit_position(u))
            .ok_or("the human has no unit")?;
        let kind = app
            .game
            .content()
            .rules
            .units
            .id_numbered(39)
            .ok_or("barbarian_spearmen is not in the content")?;
        let defenders = vec![app.game.spawn_unit(f4x_core::player::MONSTERS, pos, kind)];
        app.game.apply(
            HUMAN,
            Command::BeginBattle {
                attackers,
                defenders,
            },
        );
        let battle = app.game.battle().ok_or("no battle began")?.clone();
        Ok((app, battle))
    }

    #[test]
    fn in_every_turn_a_click_on_a_squares_centre_picks_that_square_and_no_two_share_a_place(
    ) -> f4x_def::testdir::TestResult {
        let (_app, battle) = real_battle()?;
        for quarters in 0..4 {
            let turn = (0..quarters).fold(Turn::NONE, |t, _| t.step(false));
            let mut places = std::collections::HashSet::new();
            for y in 0..GRID_H {
                for x in 0..GRID_W {
                    let pos = (x, y);
                    if !battle.map.is_playable(pos) {
                        continue;
                    }
                    let (ox, oy) = cell_origin(pos, turn);
                    assert_eq!(
                        cell_at(ox + CELL_W / 2.0, oy + CELL_H / 2.0, turn),
                        Some(pos),
                        "turn {quarters}"
                    );
                    assert!(places.insert((ox as i32, oy as i32)), "turn {quarters}");
                    // A unit standing there is drawn where the square is.
                    assert_eq!(cell_origin_f((x as f32, y as f32), turn), (ox, oy));
                }
            }
        }
        Ok(())
    }

    #[test]
    fn picking_a_unit_scrolls_the_view_so_its_square_is_where_the_fields_middle_is() {
        let middle = original_origin(
            (f4x_battle::map::layout::W - 1 - f4x_battle::map::layout::EXTRA_X) as f32 / 2.0,
            (GRID_H - 1) as f32 / 2.0,
        );
        for quarters in 0..4 {
            let turn = (0..quarters).fold(Turn::NONE, |t, _| t.step(false));
            // A square near the middle is not held back by the limits of the scroll.
            let cell = (f4x_battle::map::layout::W - 1 - 8, 11);
            let scroll = scroll_to(cell, turn);
            let at = cell_origin(cell, turn);
            assert_eq!(
                (at.0 + scroll.0, at.1 + scroll.1),
                middle,
                "turn {quarters}"
            );
        }
        // Far squares stay inside the limits.
        let scroll = scroll_to((0, 0), Turn::NONE);
        assert!(scroll.0.abs() <= SCROLL_LIMIT.0 && scroll.1.abs() <= SCROLL_LIMIT.1);
    }

    #[test]
    fn a_unit_between_squares_is_drawn_between_their_places_in_every_turn() {
        for quarters in 0..4 {
            let turn = (0..quarters).fold(Turn::NONE, |t, _| t.step(false));
            let (a, b) = (cell_origin((5, 5), turn), cell_origin((6, 5), turn));
            let middle = cell_origin_f((5.5, 5.0), turn);
            assert_eq!(
                middle,
                ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0),
                "turn {quarters}"
            );
        }
    }

    #[test]
    fn nothing_is_found_off_the_grid() {
        assert_eq!(cell_at(-1000.0, 10.0, Turn::NONE), None);
        assert_eq!(cell_at(0.0, -50.0, Turn::NONE), None);
    }

    #[test]
    fn neighbours_step_by_the_original_amounts() {
        let origin = |p: Pos| cell_origin(p, Turn::NONE);
        let (x0, y0) = origin((5, 5));
        assert_eq!(origin((6, 5)), (x0 - 16.0, y0 - 8.0));
        assert_eq!(origin((5, 6)), (x0 - 16.0, y0 + 8.0));
        assert_eq!(origin((4, 5)), (x0 + 16.0, y0 + 8.0));
    }

    #[test]
    fn the_ground_set_follows_terrain_and_plane() {
        use crate::battle_ground::ground_file;
        use f4x_battle::map::set_of;
        use f4x_core::map::terrain::TerrainClass;
        let terrain_set = |c: Option<TerrainClass>, p: Plane| ground_file(set_of(c), p);
        assert_eq!(
            terrain_set(Some(TerrainClass::Desert), Plane::Arcanus),
            "cmbdesrt"
        );
        assert_eq!(
            terrain_set(Some(TerrainClass::Desert), Plane::Myrror),
            "cmbdesrc"
        );
        assert_eq!(
            terrain_set(Some(TerrainClass::Forest), Plane::Arcanus),
            "cmbgrass"
        );
        assert_eq!(terrain_set(None, Plane::Myrror), "cmbgrasc");
    }

    #[test]
    fn events_are_told_with_unit_names() {
        let names = vec![
            f4x_lang::text::Term::plain("Spearmen"),
            f4x_lang::text::Term::plain("Orc"),
        ];
        let spell = |_: SpellId| f4x_lang::text::Term::plain("Fire Bolt");
        let texts = crate::test_app::shipped::texts();
        let line = describe(
            texts,
            &names,
            &spell,
            &BattleEvent::Attacked {
                attacker: 0,
                defender: 1,
                dealt: 4,
                dealt_kills: 1,
                taken: 0,
                taken_kills: 0,
            },
        )
        .expect("an attack is told");
        assert_eq!(line, "Spearmen hits Orc: 4 damage, 1 figure lost");
        assert!(describe(
            texts,
            &names,
            &spell,
            &BattleEvent::Moved {
                unit: 0,
                path: vec![]
            }
        )
        .is_none());
    }
}
