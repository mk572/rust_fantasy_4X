//! Several humans at one screen (`docs/turn-structure.md` 11): each has a chair with what the screen shows them, and
//! between two of them stands a page that hides the map until the next one is there.

use std::collections::VecDeque;

use crate::frame::Layout;
use crate::gfx::clear_background;
use crate::input::Input;
use crate::modal::{keep, Modal};
use crate::newgame_flow::ng_title;
use crate::text::Args;
use crate::view::{App, Screen};
use f4x_battle::battle::Battle;
use f4x_battle::side::Side;
use f4x_core::diplomacy::DiplomacyEvent;
use f4x_core::map::{Plane, Position};
use f4x_core::player::PlayerId;
use f4x_core::world::Event;
use macroquad::prelude::*;

/// What is one human's own of the state of the screen. The app holds that of the one at it, the chairs the others'.
pub(crate) struct Chair {
    /// They have not seen the game yet.
    new: bool,
    hero_levels: std::collections::HashMap<hecs::Entity, usize>,
    levels_turn: u32,
    last_news: Vec<crate::chancellor::Section>,
    plane: Plane,
    cam: Vec2,
    selection: Vec<hecs::Entity>,
    stack_page: usize,
    garrison_row: usize,
    log: Vec<String>,
    choosing: bool,
    greetings: VecDeque<PlayerId>,
    greetings_due: Vec<PlayerId>,
    hero_summon_due: Option<(PlayerId, f4x_def::rules::SpellId)>,
    offer_ui: crate::offer_prompt::OfferUi,
    book_prefs: crate::spellbook::BookPrefs,
    queued_research: Option<f4x_def::rules::SpellId>,
    item_pool_warning: bool,
    item_pool_pending: bool,
    end_scenes: VecDeque<crate::end_scene::Scene>,
    build_in: Option<crate::built_popup::BuildIn>,
    targeting: Option<crate::spellbook::Targeting>,
    cast_extra: i32,
    units_waited: bool,
    road_plan: Option<crate::road_plan::RoadPlan>,
    order_target: Option<crate::order_menu::OrderTarget>,
    city_select: Option<crate::city_select::CitySelect>,
    surveyor: bool,
    survey_probe: Option<Position>,
    slides: Vec<crate::map_slide::Slide>,
    finished_cities: VecDeque<(hecs::Entity, f4x_core::city::production::ProductionItem)>,
    console: crate::console_screen::ConsoleUi,
    modals: crate::modal::ModalStack,
}

impl Chair {
    fn new(player: PlayerId) -> Self {
        Self {
            new: true,
            hero_levels: Default::default(),
            levels_turn: u32::MAX,
            last_news: Vec::new(),
            plane: Plane::Arcanus,
            cam: Vec2::ZERO,
            selection: Vec::new(),
            stack_page: 0,
            garrison_row: 0,
            log: Vec::new(),
            choosing: false,
            greetings: Default::default(),
            greetings_due: Vec::new(),
            hero_summon_due: None,
            offer_ui: Default::default(),
            book_prefs: Default::default(),
            queued_research: None,
            item_pool_warning: false,
            item_pool_pending: false,
            end_scenes: Default::default(),
            build_in: None,
            targeting: None,
            cast_extra: 0,
            units_waited: false,
            road_plan: None,
            order_target: None,
            city_select: None,
            surveyor: false,
            survey_probe: None,
            slides: Vec::new(),
            finished_cities: Default::default(),
            console: crate::console_screen::ConsoleUi::new(player),
            modals: Default::default(),
        }
    }

    fn swap(&mut self, app: &mut App) {
        macro_rules! swap {
            ($($field:ident),* $(,)?) => {
                $(std::mem::swap(&mut self.$field, &mut app.$field);)*
            };
        }
        swap!(
            hero_levels,
            levels_turn,
            last_news,
            plane,
            cam,
            selection,
            stack_page,
            garrison_row,
            log,
            choosing,
            greetings,
            greetings_due,
            hero_summon_due,
            offer_ui,
            book_prefs,
            queued_research,
            item_pool_warning,
            item_pool_pending,
            end_scenes,
            build_in,
            targeting,
            cast_extra,
            units_waited,
            road_plan,
            order_target,
            city_select,
            surveyor,
            survey_probe,
            slides,
            finished_cities,
            console,
            modals,
        );
    }
}

/// A line of news over the map, closed by a click or a key.
pub(crate) struct Notice(String);

impl Modal for Notice {
    fn kind(&self) -> &'static str {
        "hotseat_notice"
    }
    fn frame(self: Box<Self>, app: &mut App, input: &Input) -> Option<Box<dyn Modal>> {
        let color = crate::event_popup::GREEN;
        let closed = app.notify2_box(&Layout::new(), 60.0, color, &self.0, |_, _, _| {}, input);
        keep((!closed).then_some(*self))
    }
}

impl App {
    pub(crate) fn is_hotseat(&self) -> bool {
        self.game.keeps_mail()
    }

    /// Chairs for the humans of a game just begun or loaded. With several of them the first is asked to sit down.
    pub(crate) fn place_chairs(&mut self) {
        self.chairs.clear();
        self.hand_over = None;
        self.game.keep_mail();
        if !self.is_hotseat() {
            return;
        }
        // The news that wait for the others name units and cities, which an undo makes anew.
        self.game.set_undo(false);
        self.hand_over = Some(self.me);
    }

    /// The screen goes to another human, who is asked to come before anything of theirs is shown.
    pub(crate) fn hand_over(&mut self, to: PlayerId) {
        if self.seating.absent.get() {
            self.sit_down(to);
        } else {
            self.hand_over = Some(to);
        }
    }

    pub(crate) fn sit_down(&mut self, player: PlayerId) {
        if player == self.me {
            return;
        }
        let mut chair = (self.chairs.remove(&player)).unwrap_or_else(|| Chair::new(player));
        chair.swap(self);
        let new = std::mem::replace(&mut chair.new, false);
        self.chairs.insert(self.me, chair);
        self.me = player;
        if !new {
            return;
        }
        if let Some((_, at)) = self.first_own_city() {
            self.center_on(at);
        }
        if self.names_capitals {
            self.offer_capital_naming();
        }
    }

    pub(crate) fn hand_over_frame(&mut self, to: PlayerId, input: &Input) {
        clear_background(BLACK);
        let lay = Layout::new();
        let own_turn = self.master.state().phase == f4x_master::Phase::Acting(to);
        let key = if own_turn {
            "hotseat.your_turn"
        } else {
            "hotseat.answer"
        };
        let args = Args::new()
            .text("wizard", self.diplo_name(to))
            .count("turn", self.game.round());
        let text = self.text_with(key, &args);
        let view = (lay.origin.x, lay.origin.y, lay.scale);
        let style = ng_title().center();
        for (i, line) in self.bm_wrap(5, &text, 260.0).iter().enumerate() {
            self.draw_styled(view, &style, line, 160.0, 70.0 + 18.0 * i as f32);
        }
        let ok = self.board_button(&lay, "ui.ok", (128.0, 130.0), input);
        if ok || input.key_pressed(KeyCode::Enter) {
            self.hand_over = None;
            self.sit_down(to);
            self.screen = Screen::Map;
        }
    }

    /// The other human of a battle between two, when it is their side that moves.
    pub(crate) fn other_fighter_to_move(&self, battle: &Battle) -> Option<PlayerId> {
        let mover = battle.player_of(battle.active);
        let duel = [Side::Attacker, Side::Defender].map(|s| battle.player_of(s));
        (self.is_hotseat()
            && mover != self.me
            && duel.contains(&self.me)
            && self.game.is_human(mover))
        .then_some(mover)
    }

    /// A duel of two humans is over: the winner sees what it brought, and the screen is theirs from now on.
    pub(crate) fn end_duel(&mut self, events: &[Event]) {
        let winner = events.iter().find_map(|e| match e {
            Event::BattleEnded { winner, loser } if *loser == self.me => Some(*winner),
            _ => None,
        });
        if let Some(winner) = winner.filter(|&w| self.is_hotseat() && self.game.is_human(w)) {
            self.sit_down(winner);
            self.hand_over(winner);
        }
    }

    /// Has the human attacked come and answer an attack just sent. The turn goes on after the fight.
    pub(crate) fn call_defender(&mut self) {
        let attack = self.game.waiting_attack();
        if let Some(attack) = attack.filter(|a| a.defender != self.me && self.is_hotseat()) {
            self.mid_turn = Some(self.me);
            self.turn_events = Some(Vec::new());
            self.hand_over(attack.defender);
        }
    }

    /// The attacker is back at the screen, and their turn goes on.
    pub(crate) fn back_to_turn(&mut self) {
        let news = self.news_of_others();
        let fight = |e: &Event| matches!(e, Event::Battle(_) | Event::BattleEnded { .. });
        self.note(news.into_iter().filter(|e| !fight(e)).collect());
    }

    fn notice(&mut self, key: &str, args: &Args) {
        let text = self.text_with(key, args);
        self.log.push(text.clone());
        self.modals.enqueue(Notice(text));
    }

    /// What the human at the screen has to hear at the start of their turn.
    pub(crate) fn news_of_others(&mut self) -> Vec<Event> {
        let news = self.game.take_mail(self.me);
        self.recall_fights(&news);
        for event in &news {
            if let Event::Diplomacy(DiplomacyEvent::ProposalAnswered {
                proposal, accepted, ..
            }) = event
            {
                if proposal.from == self.me && self.game.is_human(proposal.to) {
                    let key = if *accepted {
                        "hotseat.offer_accepted"
                    } else {
                        "hotseat.offer_refused"
                    };
                    let args = Args::new().text("wizard", self.diplo_name(proposal.to));
                    self.notice(key, &args);
                }
            }
        }
        news
    }

    /// The fights of their own units that a human was not there for, each with its result.
    fn recall_fights(&mut self, news: &[Event]) {
        let starts = |e: &Event| matches!(e, Event::BattleStarted { .. });
        let mut rest = news;
        while let Some(at) = rest.iter().position(starts) {
            let fight = &rest[at..];
            let end = fight.iter().skip(1).position(starts);
            let (fight, after) = fight.split_at(end.map_or(fight.len(), |n| n + 1));
            rest = after;
            if let Some(Event::BattleStarted {
                attacker,
                defender,
                site,
            }) = fight.first()
            {
                self.note_battle_start(*attacker, *defender, *site);
            }
            self.record_combat_results(fight);
            if let Some(results) = self.combat_results.take() {
                self.modals.enqueue(results);
            }
        }
    }
}
