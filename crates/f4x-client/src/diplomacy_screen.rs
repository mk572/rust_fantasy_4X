//! The diplomacy screen, laid out like the original's (`DIPLOMAC.c`) on its 320 by 200 pixels:
//! the wizard in the mirror between two gargoyles whose eyes show how the wizard feels about
//! you (green is warm, red is angry), what the wizard says below, and the menu of what you may
//! do. The wizard moves its lips while it speaks and then shows the face of its mood.
//!
//! The menu is the original's: propose a treaty (pact, alliance, peace, war on another wizard,
//! breaking an alliance with one), threaten or break a treaty, offer tribute, exchange spells.
//! A proposal is put to the core and the wizard answers at once by its own AI (`App::answer_proposals`),
//! as it does on this screen in the original.

use crate::audio::{diplomacy_entry, Track};
use crate::diplomacy_trade::{Cat, Draft, Side};
use crate::font::Style;
use crate::gfx::{clear_background, draw_rectangle, get_time, screen_height, screen_width};
use crate::input::Input;
use crate::page::Page;
use crate::text::Args;
use crate::ui;
use f4x_ai::relation_level;
use f4x_core::diplomacy::{Deal, Goods, Proposal, ProposalKind, Stage, Treaty};
use f4x_core::player::view::PlayerView;
use f4x_core::player::PlayerId;
use f4x_core::world::{Command, Event};
use f4x_def::rules::{Realm, SpellId};
use macroquad::prelude::*;

use crate::diplomacy_text as say;
use crate::frame::Layout;
use crate::view::{App, Screen, HUMAN};

/// Where the pictures go (`Diplomacy_Screen_Draw`, the portrait animation and the eyes).
const PORTRAIT_AT: (f32, f32) = (107.0, 13.0);
const MIRROR_AT: (f32, f32) = (95.0, 1.0);
const LEFT_EYES_AT: (f32, f32) = (64.0, 58.0);
const RIGHT_EYES_AT: (f32, f32) = (233.0, 58.0);
/// The text and the menu: left edge, width, and the top of the first line of text.
const TEXT_X: f32 = 38.0;
const TEXT_W: f32 = 245.0;
const TEXT_Y: f32 = 138.0;
const MENU_Y: f32 = 142.0;
/// Seconds a frame of the speaking animation lasts, and how many frames it has.
const TALK_FRAME: f64 = 0.055;
const TALK_FRAMES: usize = 25;
/// Font styles and colour sets: the message is style 4, the menu style 1.
const MESSAGE_STYLE: usize = 4;
const MENU_STYLE: usize = 1;
const MESSAGE_SET: usize = 4;
const MENU_SET: usize = 4;
/// The tint of a menu row that cannot be chosen: the enabled colours, greyed and dimmed.
const MENU_OFF_TINT: Color = Color::new(0.55, 0.55, 0.58, 0.9);

/// How the wizard's face looks when it is not speaking (`moodwiz.lbx` frames).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mood {
    Good,
    Bad,
    Neutral,
}

impl Mood {
    fn frame(self) -> usize {
        match self {
            Mood::Good => 0,
            Mood::Bad => 1,
            Mood::Neutral => 2,
        }
    }
}

/// Which list the menu shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Menu {
    /// The wizard has spoken; a click goes on to the main menu.
    Greeting,
    Main,
    Propose,
    /// The trade and research pacts (the expanded diplomacy options).
    Pacts,
    /// Choose a third wizard: for a war (true) or for breaking an alliance (false).
    Third(bool),
    Threaten,
    Tribute,
    TributeSpell,
    /// The realm of the spell wanted.
    ExchangeRealm,
    /// What to exchange: spells or world maps (the expanded diplomacy options).
    Exchange,
    /// The spell wanted, of this realm.
    ExchangeGet(Realm),
    /// What is offered for the spell wanted.
    ExchangeGive(SpellId),
    /// The trade being put together: what is given and what is asked.
    Trade,
    /// The categories to add to a side of the trade.
    TradeAdd(Side),
    /// The things (or amounts of gold) of a category to add to a side.
    TradePick(Side, Cat),
    /// A trade or treaty the wizard has put (an answer to the human's, or its own): accept,
    /// change, refuse.
    Counter,
    /// Which of the human's units of the lot it gives goes (task 910), before the draft is sent
    /// or the wizard's proposal accepted.
    PickUnit(Then),
    /// The wizard has answered; a click goes back to the main menu (or leaves).
    Reply,
}

/// What follows the choice of the unit that goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Then {
    /// Put the draft to the wizard.
    Send,
    /// Accept what the wizard has proposed.
    Accept,
}

/// What a row of the menu does.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Act {
    Go(Menu),
    Propose(ProposalKind),
    Break,
    Gold(i32),
    GiveSpell(SpellId),
    Swap {
        give: SpellId,
        get: SpellId,
    },
    /// Begin a new trade draft.
    StartTrade,
    /// Add goods to a side of the draft, and go back to the draft.
    DraftAdd(Side, Goods),
    DraftClear,
    /// Put the draft to the wizard (a counter when it answers what the wizard proposed).
    DraftSend,
    /// Answer the trade or treaty the wizard has put to the human.
    AnswerTrade(bool),
    /// Make the wizard's proposal the draft, turned round, to change it.
    ChangeTrade,
    /// This unit of the lot goes; then send or accept.
    PickUnit(f4x_core::world::serial::Serial, Then),
    Back,
    Leave,
    /// Not available: the row is shown dimmed.
    Nothing,
}

#[derive(Debug, Clone)]
struct Row {
    label: String,
    enabled: bool,
    act: Act,
}

/// Whether the draft may be put to the wizard now (a new offer or an answer to what it proposed).
fn ok_trade(app: &App, with: PlayerId, draft: Draft) -> bool {
    app.game.check_proposal(HUMAN, with, draft.kind()).is_ok()
}

/// Whether a proposal is one that can be answered with another: a trade or a treaty.
fn takes_counter(kind: ProposalKind) -> bool {
    matches!(kind, ProposalKind::Trade { .. }) || Deal::of(kind).is_some()
}

/// The key of the name of a treaty.
fn deal_key(deal: Deal) -> &'static str {
    match deal {
        Deal::Pact => "diplomacy.wizard_pact",
        Deal::Alliance => "diplomacy.alliance",
        Deal::Peace => "diplomacy.peace_treaty",
    }
}

fn row(label: impl Into<String>, enabled: bool, act: Act) -> Row {
    Row {
        label: format!("[ {}", label.into()),
        enabled,
        act,
    }
}

/// The diplomacy screen's state.
#[derive(Debug, Clone)]
pub(crate) struct DiploUi {
    pub with: PlayerId,
    pub menu: Menu,
    /// What the wizard last said, or the question over the menu.
    pub message: String,
    pub mood: Mood,
    /// When the wizard began to speak (seconds), for the lips.
    pub talk_since: f64,
    /// The talk is over once the reply has been read.
    pub leave_after: bool,
    /// When the room was entered and, once the player has left, when: the room fades in and out.
    pub opened: f64,
    pub leaving: Option<f64>,
    /// The screen the talk came from, which it goes back to: the Magic screen or the list.
    pub back: Screen,
    /// The trade being put together.
    pub draft: Draft,
}

/// Seconds the room takes to fade in and out.
const FADE: f64 = 0.35;

impl DiploUi {
    pub(crate) fn mood_is_bad(&self) -> bool {
        self.mood == Mood::Bad
    }
}

impl Default for DiploUi {
    fn default() -> Self {
        Self {
            with: PlayerId(1),
            menu: Menu::Main,
            message: String::new(),
            mood: Mood::Neutral,
            talk_since: 0.0,
            leave_after: false,
            opened: 0.0,
            leaving: None,
            back: Screen::Magic,
            draft: Draft::default(),
        }
    }
}

impl DiploUi {
    /// Leave the talk for the screen it came from.
    fn leave(&self, app: &mut App) {
        match self.back {
            Screen::Map => app.screen = Screen::Map,
            Screen::DiplomacyList => app.show_page(Screen::DiplomacyList, App::open_diplomacy_list),
            _ => app.show_page(Screen::Magic, App::open_magic),
        }
    }
}

impl App {
    /// Talk to a player met; false when there is no talk (not met, or the human is banished).
    pub(crate) fn try_open_diplomacy(&mut self, with: PlayerId) -> bool {
        self.try_open_diplomacy_from(with, Screen::Magic)
    }

    /// [`App::try_open_diplomacy`], to go back to `back` (the Magic screen or the Diplomacy list)
    /// when the talk is over.
    pub(crate) fn try_open_diplomacy_from(&mut self, with: PlayerId, back: Screen) -> bool {
        let Some(mut ui) = self.start_talk(with) else {
            return false;
        };
        ui.back = back;
        self.open_page(Screen::Diplomacy, ui);
        true
    }

    /// Whether the human may answer `proposal` with one of its own.
    pub(crate) fn counterable(&self, proposal: Proposal) -> bool {
        // A call to arms takes a price once.
        let call = proposal.round == 0 && self.game.is_call_to_arms(proposal);
        (call || takes_counter(proposal.kind))
            && proposal.round + 1 < self.game.content().rules.config.diplomacy.max_rounds
            && !self.game.wizard(HUMAN).is_some_and(|w| w.is_banished())
    }

    /// The diplomacy screen with the counter to `proposal` to be put together, to go back to the
    /// map; false when there is no talk.
    pub(crate) fn open_counter(&mut self, proposal: Proposal) -> bool {
        let Some(mut ui) = self.start_talk(proposal.from) else {
            return false;
        };
        ui.back = Screen::Map;
        ui.draft = Draft::answering(proposal);
        ui.menu = Menu::Trade;
        ui.leave_after = false;
        ui.message = ui.diplo_rows(self).0;
        self.open_page(Screen::Diplomacy, ui);
        true
    }

    /// The diplomacy screen with the choice of the unit the human gives to accept `proposal`
    /// (task 910), to go back to the map; false when there is no talk.
    pub(crate) fn open_pick(&mut self, proposal: Proposal) -> bool {
        let Some(mut ui) = self.start_talk(proposal.from) else {
            return false;
        };
        ui.back = Screen::Map;
        ui.menu = Menu::PickUnit(Then::Accept);
        ui.leave_after = false;
        ui.message = ui.diplo_rows(self).0;
        self.open_page(Screen::Diplomacy, ui);
        true
    }

    /// The start of a talk with `with`, who opens it (the greeting the first time).
    fn start_talk(&mut self, with: PlayerId) -> Option<DiploUi> {
        if !self.game.have_met(HUMAN, with) {
            return None;
        }
        if self.game.wizard(HUMAN).is_some_and(|w| w.is_banished()) {
            self.log.push(self.text("log.banished_diplomacy"));
            return None;
        }
        let level = relation_level(self.feeling(with));
        let first = self
            .game
            .diplomacy
            .stance(HUMAN, with)
            .is_some_and(|s| s.stage == Stage::Greeted);
        let salt = (self.game.round() as usize).wrapping_add(usize::from(with.0));
        let personality = self
            .game
            .wizard(with)
            .map(|w| w.personality())
            .unwrap_or_default();
        let mut ui = DiploUi {
            with,
            ..Default::default()
        };
        if first {
            ui.menu = Menu::Greeting;
            ui.message = say::greeting(self.texts(), level, personality, salt);
            ui.mood = if level >= 7 {
                Mood::Good
            } else if level <= 3 {
                Mood::Bad
            } else {
                Mood::Neutral
            };
            self.game.apply(
                HUMAN,
                Command::Diplomacy(f4x_core::diplomacy::DiplomacyCommand::Greeted {
                    player: HUMAN,
                    with,
                }),
            );
        } else if self.audience_refused(with) {
            ui.menu = Menu::Reply;
            ui.message = say::cold_shoulder(self.texts(), salt);
            ui.mood = Mood::Bad;
            ui.leave_after = true;
        } else {
            ui.message = say::menu_prompt(self.texts());
        }
        ui.talk_since = get_time();
        ui.opened = get_time();
        Some(ui)
    }

    /// The screen as a screenshot shows it (`--talk MENU`): a wizard met, a relation, a menu.
    pub fn open_test_talk(&mut self, menu: &str, relation: i32) {
        let Some(with) = self.game.wizards().into_iter().find(|&w| w != HUMAN) else {
            return;
        };
        self.game.world_mut().make_contact(HUMAN, with);
        self.ai_of(with)
            .set_feeling(&PlayerView::new(&self.game, with), HUMAN, relation);
        self.game.world_mut().drain_diplomacy_events();
        let Some(mut ui) = self.start_talk(with) else {
            return;
        };
        let menu = match menu {
            "propose" => Menu::Propose,
            "threaten" => Menu::Threaten,
            "tribute" => Menu::Tribute,
            "exchange" => Menu::ExchangeRealm,
            "greeting" => {
                self.open_page(Screen::Diplomacy, ui);
                return;
            }
            "gems" => {
                self.open_magic();
                return;
            }
            _ => Menu::Main,
        };
        if ui.menu == Menu::Greeting {
            ui.menu = Menu::Main;
        }
        ui.diplo_act(self, Act::Go(menu));
        ui.talk_since = get_time() - 10.0;
        ui.opened = get_time() - 10.0;
        self.open_page(Screen::Diplomacy, ui);
    }

    /// A wizard that hates you beyond reason will not see you (`Ai::refuses_audience`).
    fn audience_refused(&self, with: PlayerId) -> bool {
        self.ai_of(with)
            .refuses_audience(&PlayerView::new(&self.game, with), HUMAN)
    }

    pub(crate) fn diplo_name(&self, p: PlayerId) -> String {
        self.player_name(p).unwrap_or_else(|| "?".to_string())
    }

    /// How a player is called: a wizard by its name, the independent player of a race "Independent
    /// {race}" with the race in the plural ("Independent Barbarians"). None for the monsters and for a
    /// player the game does not have.
    pub(crate) fn player_name(&self, p: PlayerId) -> Option<String> {
        if let Some(w) = self.game.wizard(p) {
            return Some(w.name());
        }
        let race = self.game.race_of_player(p)?;
        let num = self.game.content().rules.races.get(race).num;
        Some(self.text_with(
            "diplomacy.neutral_name",
            &Args::new().term("race", self.names.race_plural_term(num)),
        ))
    }

    /// The wizards another proposal can be about: met by both of us.
    fn third_wizards(&self, with: PlayerId, war: bool) -> Vec<PlayerId> {
        self.game
            .player_ids()
            .into_iter()
            .filter(|&t| self.game.takes_part_in_diplomacy(t) && !self.game.is_dormant(t))
            .filter(|&t| t != HUMAN && t != with)
            .filter(|&t| {
                let kind = if war {
                    ProposalKind::WarOn(t)
                } else {
                    ProposalKind::BreakAllianceWith(t)
                };
                self.game.check_proposal(HUMAN, with, kind).is_ok()
            })
            .collect()
    }

    /// Spells `a` knows and `b` lacks, the more valuable first.
    fn spells_to_give(&self, a: PlayerId, b: PlayerId) -> Vec<SpellId> {
        let (Some(ma), Some(mb)) = (self.game.wizard(a), self.game.wizard(b)) else {
            return Vec::new();
        };
        let spells = &self.game.content().rules.spells;
        let mut out: Vec<SpellId> = ma
            .known()
            .iter()
            .copied()
            .filter(|s| !mb.knows(*s) && mb.books_allow(spells.get(*s)))
            .collect();
        out.sort_by_key(|&s| (std::cmp::Reverse(spells.get(s).research_cost), s));
        out
    }

    /// The realms with a spell `with` could give.
    fn exchange_realms(&self, with: PlayerId) -> Vec<Realm> {
        let rules = &self.game.content().rules;
        let spells = self.spells_to_give(with, HUMAN);
        Realm::ALL
            .into_iter()
            .filter(|&r| spells.iter().any(|&s| rules.spells.get(s).realm == r))
            .collect()
    }

    /// Break a long message into lines that fit `width` in a font style.
    fn diplo_wrap(&self, style: usize, text: &str, width: f32) -> Vec<String> {
        let mut lines = Vec::new();
        let mut line = String::new();
        for word in text.split_whitespace() {
            let trial = if line.is_empty() {
                word.to_string()
            } else {
                format!("{line} {word}")
            };
            if self.art.text_width(style, &trial) > width && !line.is_empty() {
                lines.push(std::mem::take(&mut line));
                line = word.to_string();
            } else {
                line = trial;
            }
        }
        if !line.is_empty() {
            lines.push(line);
        }
        lines
    }

    /// The log line for something that happened between wizards, and the greeting a wizard just
    /// met brings: it comes on the turn after the meeting.
    pub(crate) fn diplomacy_line(
        &mut self,
        d: f4x_core::diplomacy::DiplomacyEvent,
    ) -> Option<String> {
        use f4x_core::diplomacy::DiplomacyEvent as D;
        match d {
            D::ContactMade { a, b } if a == HUMAN || b == HUMAN => {
                let other = if a == HUMAN { b } else { a };
                self.greetings_due.push(other);
                Some(self.text_with(
                    "diplomacy.met",
                    &Args::new().text("wizard", self.diplo_name(other)),
                ))
            }
            D::WarDeclared { attacker, defender } if attacker == HUMAN || defender == HUMAN => {
                let other = if attacker == HUMAN {
                    defender
                } else {
                    attacker
                };
                Some(self.text_with(
                    "diplomacy.at_war_with_you",
                    &Args::new().text("wizard", self.diplo_name(other)),
                ))
            }
            D::WarDeclared { attacker, defender } => {
                let args = Args::new()
                    .text("attacker", self.diplo_name(attacker))
                    .text("defender", self.diplo_name(defender));
                Some(self.text_with("diplomacy.declares_war", &args))
            }
            D::TreatyBroken {
                breaker, victim, ..
            } => {
                let args = Args::new()
                    .text("breaker", self.diplo_name(breaker))
                    .text("victim", self.diplo_name(victim));
                Some(self.text_with("diplomacy.breaks_treaty", &args))
            }
            D::IndependenceLost { player } if self.game.have_met(HUMAN, player) => {
                let race = self.game.race_of_player(player)?;
                let num = self.game.content().rules.races.get(race).num;
                Some(self.text_with(
                    "diplomacy.independence_lost",
                    &Args::new().term("race", self.names.race_plural_term(num)),
                ))
            }
            D::Remarked { from, to, why } if to == HUMAN => Some(self.text_with(
                why.key(),
                &Args::new().text("wizard", self.diplo_name(from)),
            )),
            D::Warned { from, to } if to == HUMAN => Some(self.text_with(
                "diplomacy.warns_you",
                &Args::new().text("wizard", self.diplo_name(from)),
            )),
            D::Trespassing {
                owner,
                intruder,
                warning,
            } if owner == HUMAN || intruder == HUMAN => {
                let (key, other) = if intruder == HUMAN {
                    ("diplomacy.trespass", owner)
                } else {
                    ("diplomacy.you_warn_trespass", intruder)
                };
                let limit = self.game.content().rules.config.diplomacy.trespass_warnings;
                Some(
                    self.text_with(
                        key,
                        &Args::new()
                            .text("wizard", self.diplo_name(other))
                            .count("warning", warning)
                            .count("limit", limit),
                    ),
                )
            }
            D::GoldGiven { from, to, gold } if to == HUMAN && from != HUMAN => Some(
                self.text_with(
                    "diplomacy.gives_gold",
                    &Args::new()
                        .text("wizard", self.diplo_name(from))
                        .count("gold", gold),
                ),
            ),
            D::SpellGiven { from, to, spell } if to == HUMAN && from != HUMAN => {
                let name_term = self
                    .names
                    .spell_term(self.game.content().rules.spells.get(spell).num);
                Some(
                    self.text_with(
                        "diplomacy.gives_spell",
                        &Args::new()
                            .text("wizard", self.diplo_name(from))
                            .term("spell", name_term),
                    ),
                )
            }
            D::TreatyChanged { a, b, treaty } if a == HUMAN || b == HUMAN => {
                let other = if a == HUMAN { b } else { a };
                let key = match treaty {
                    Treaty::None | Treaty::War => return None,
                    Treaty::Pact => "diplomacy.have_pact",
                    Treaty::Alliance => "diplomacy.have_alliance",
                };
                Some(self.text_with(key, &Args::new().text("wizard", self.diplo_name(other))))
            }
            _ => None,
        }
    }
}
impl DiploUi {
    /// The rows of the menu now, and the prompt over them.
    fn diplo_rows(&self, app: &App) -> (String, Vec<Row>) {
        let with = self.with;
        let status = app.game.treaty(HUMAN, with);
        let ok = |kind| app.game.check_proposal(HUMAN, with, kind).is_ok();
        let forget = || row(app.text("diplomacy.forget_it"), true, Act::Back);
        match self.menu {
            Menu::Main => {
                let war = status == Treaty::War;
                let gold = app
                    .game
                    .player(HUMAN)
                    .map_or(0, |p| p.treasury().gold.floor());
                let mut rows = vec![
                    row(
                        app.text("diplomacy.propose_treaty"),
                        true,
                        Act::Go(Menu::Propose),
                    ),
                    row(
                        app.text("diplomacy.threaten_break"),
                        !war,
                        Act::Go(Menu::Threaten),
                    ),
                    row(
                        app.text("diplomacy.offer_tribute"),
                        gold >= 25,
                        Act::Go(Menu::Tribute),
                    ),
                    // With the expanded options there is more than spells to exchange, so
                    // they have a menu of their own: the main one has no room for more rows.
                    if app.game.settings().rules.expanded_diplomacy {
                        row(
                            app.text("diplomacy.exchange"),
                            !war,
                            Act::Go(Menu::Exchange),
                        )
                    } else {
                        row(
                            app.text("diplomacy.exchange_spells"),
                            !war,
                            Act::Go(Menu::ExchangeRealm),
                        )
                    },
                    row(app.text("diplomacy.trade"), !war, Act::StartTrade),
                    row(app.text("diplomacy.good_bye"), true, Act::Leave),
                ];
                if self.waiting_offer(app).is_some() {
                    rows.insert(
                        0,
                        row(
                            app.text("diplomacy.trade_consider"),
                            true,
                            Act::Go(Menu::Counter),
                        ),
                    );
                }
                // A neutral player has no spells to trade (task 522).
                if app.game.race_of_player(with).is_some() {
                    rows.retain(|r| !matches!(r.act, Act::Go(Menu::ExchangeRealm)));
                }
                (say::menu_prompt(app.texts()), rows)
            }
            Menu::Exchange => {
                let mut rows = vec![
                    row(
                        app.text("diplomacy.exchange_spells"),
                        status != Treaty::War,
                        Act::Go(Menu::ExchangeRealm),
                    ),
                    row(
                        app.text("diplomacy.exchange_maps"),
                        ok(ProposalKind::MapExchange),
                        Act::Propose(ProposalKind::MapExchange),
                    ),
                    forget(),
                ];
                if app.game.race_of_player(with).is_some() {
                    rows.retain(|r| !matches!(r.act, Act::Go(Menu::ExchangeRealm)));
                }
                // What the other's map would show, by the swap of maps (task 906).
                let prompt = match PlayerView::new(&app.game, HUMAN).map_news(with) {
                    Some(news) => app.text_with(
                        "diplomacy.exchange_what_prompt_maps",
                        &Args::new()
                            .count("squares", news.squares)
                            .count("new", news.new),
                    ),
                    None => app.text("diplomacy.exchange_what_prompt"),
                };
                (prompt, rows)
            }
            Menu::Pacts => {
                let pacts = &app.game.diplomacy;
                let mut rows: Vec<Row> = [
                    (
                        ProposalKind::TradePact,
                        pacts.has_trade_pact(HUMAN, with),
                        "diplomacy.trade_pact",
                        "diplomacy.trade_pact_held",
                    ),
                    (
                        ProposalKind::ResearchPact,
                        pacts.has_research_pact(HUMAN, with),
                        "diplomacy.research_pact",
                        "diplomacy.research_pact_held",
                    ),
                ]
                .into_iter()
                // A neutral race does no research.
                .filter(|&(kind, ..)| {
                    kind != ProposalKind::ResearchPact || app.game.race_of_player(with).is_none()
                })
                .map(|(kind, held, offer, in_force)| {
                    let label = app.text(if held { in_force } else { offer });
                    row(label, ok(kind), Act::Propose(kind))
                })
                .collect();
                rows.push(forget());
                (app.text("diplomacy.pacts_prompt"), rows)
            }
            Menu::Propose => {
                let mut rows = vec![
                    row(
                        app.text("diplomacy.wizard_pact"),
                        ok(ProposalKind::Pact),
                        Act::Propose(ProposalKind::Pact),
                    ),
                    row(
                        app.text("diplomacy.alliance"),
                        ok(ProposalKind::Alliance),
                        Act::Propose(ProposalKind::Alliance),
                    ),
                    row(
                        app.text("diplomacy.peace_treaty"),
                        ok(ProposalKind::Peace),
                        Act::Propose(ProposalKind::Peace),
                    ),
                    row(
                        app.text("diplomacy.declare_war"),
                        !app.third_wizards(with, true).is_empty(),
                        Act::Go(Menu::Third(true)),
                    ),
                    row(
                        app.text("diplomacy.break_alliance_with"),
                        !app.third_wizards(with, false).is_empty(),
                        Act::Go(Menu::Third(false)),
                    ),
                    forget(),
                ];
                if app.game.settings().rules.expanded_diplomacy {
                    rows.insert(
                        rows.len() - 1,
                        row(
                            app.text("diplomacy.economic_pacts"),
                            status != Treaty::War,
                            Act::Go(Menu::Pacts),
                        ),
                    );
                }
                (say::propose_prompt(app.texts()), rows)
            }
            Menu::Third(war) => {
                let mut rows: Vec<Row> = app
                    .third_wizards(with, war)
                    .into_iter()
                    .map(|t| {
                        let kind = if war {
                            ProposalKind::WarOn(t)
                        } else {
                            ProposalKind::BreakAllianceWith(t)
                        };
                        row(app.diplo_name(t), true, Act::Propose(kind))
                    })
                    .collect();
                rows.push(forget());
                (say::third_prompt(app.texts(), war), rows)
            }
            Menu::Threaten => {
                let rows = vec![
                    row(
                        app.text("diplomacy.break_pact"),
                        status == Treaty::Pact,
                        if status == Treaty::Pact {
                            Act::Break
                        } else {
                            Act::Nothing
                        },
                    ),
                    row(
                        app.text("diplomacy.break_alliance"),
                        status == Treaty::Alliance,
                        if status == Treaty::Alliance {
                            Act::Break
                        } else {
                            Act::Nothing
                        },
                    ),
                    row(
                        app.text("diplomacy.threaten_attack"),
                        ok(ProposalKind::Threat),
                        Act::Propose(ProposalKind::Threat),
                    ),
                    forget(),
                ];
                (say::threaten_prompt(app.texts()), rows)
            }
            Menu::Tribute => {
                let gold = app
                    .game
                    .player(HUMAN)
                    .map_or(0, |p| p.treasury().gold.floor());
                let cap = gold / 25 * 25;
                let amounts: Vec<i32> = if cap < 100 {
                    (1..=cap / 25).map(|i| i * 25).collect()
                } else {
                    [cap / 4, cap / 2, cap * 3 / 4, cap]
                        .iter()
                        .map(|a| a / 25 * 25)
                        .collect()
                };
                let mut rows: Vec<Row> = amounts
                    .into_iter()
                    .map(|a| {
                        row(
                            app.text_with("diplomacy.gold_amount", &Args::new().count("n", a)),
                            true,
                            Act::Gold(a),
                        )
                    })
                    .collect();
                rows.push(row(
                    app.text("diplomacy.spells"),
                    !app.spells_to_give(HUMAN, with).is_empty(),
                    Act::Go(Menu::TributeSpell),
                ));
                rows.push(forget());
                (say::tribute_prompt(app.texts()), rows)
            }
            Menu::TributeSpell => {
                let mut rows: Vec<Row> = app
                    .spells_to_give(HUMAN, with)
                    .into_iter()
                    .take(5)
                    .map(|s| {
                        let name = app
                            .names
                            .spell(app.game.content().rules.spells.get(s).num)
                            .to_string();
                        row(name, true, Act::GiveSpell(s))
                    })
                    .collect();
                rows.push(forget());
                (say::tribute_prompt(app.texts()), rows)
            }
            Menu::ExchangeRealm => {
                let realms = app.exchange_realms(with);
                if realms.is_empty() || app.spells_to_give(HUMAN, with).is_empty() {
                    return (say::nothing_to_trade(app.texts()), vec![forget()]);
                }
                let mut rows: Vec<Row> = realms
                    .into_iter()
                    .map(|r| {
                        let name = app.names.realm(r).to_string();
                        row(name, true, Act::Go(Menu::ExchangeGet(r)))
                    })
                    .collect();
                rows.push(forget());
                (say::exchange_prompt(app.texts()), rows)
            }
            Menu::ExchangeGet(realm) => {
                let rules = &app.game.content().rules;
                let mut rows: Vec<Row> = app
                    .spells_to_give(with, HUMAN)
                    .into_iter()
                    .filter(|&s| rules.spells.get(s).realm == realm)
                    .take(5)
                    .map(|s| {
                        row(
                            app.names.spell(rules.spells.get(s).num).to_string(),
                            true,
                            Act::Go(Menu::ExchangeGive(s)),
                        )
                    })
                    .collect();
                rows.push(forget());
                (say::exchange_prompt(app.texts()), rows)
            }
            Menu::ExchangeGive(get) => {
                let rules = &app.game.content().rules;
                let mut rows: Vec<Row> = app
                    .spells_to_give(HUMAN, with)
                    .into_iter()
                    .take(5)
                    .map(|s| {
                        row(
                            app.names.spell(rules.spells.get(s).num).to_string(),
                            true,
                            Act::Swap { give: s, get },
                        )
                    })
                    .collect();
                rows.push(forget());
                (say::exchange_give_prompt(app.texts()), rows)
            }
            Menu::Trade => {
                let draft = self.draft;
                let mut rows = vec![
                    row(
                        app.text("diplomacy.trade_add_give"),
                        true,
                        Act::Go(Menu::TradeAdd(Side::Give)),
                    ),
                    row(
                        app.text("diplomacy.trade_add_ask"),
                        true,
                        Act::Go(Menu::TradeAdd(Side::Ask)),
                    ),
                    row(
                        app.text(if draft.counter {
                            "diplomacy.trade_send_counter"
                        } else {
                            "diplomacy.trade_send"
                        }),
                        ok_trade(app, with, draft),
                        Act::DraftSend,
                    ),
                    row(app.text("diplomacy.trade_clear"), true, Act::DraftClear),
                    forget(),
                ];
                // A price for joining a war only asks.
                if draft.war.is_some() {
                    rows.remove(0);
                }
                let mut args = Args::new()
                    .text("give", app.goods_text(draft.give))
                    .text("ask", app.goods_text(draft.ask));
                let key = match (draft.war, draft.deal) {
                    (Some(third), _) => {
                        args = args.text("third", app.diplo_name(third));
                        "diplomacy.war_price_draft"
                    }
                    (None, Some(deal)) => {
                        args = args.text("deal", app.text(deal_key(deal)));
                        "diplomacy.priced_draft"
                    }
                    (None, None) => "diplomacy.trade_draft",
                };
                (app.text_with(key, &args), rows)
            }
            Menu::TradeAdd(side) => {
                let (owner, to) = match side {
                    Side::Give => (HUMAN, with),
                    Side::Ask => (with, HUMAN),
                };
                // A neutral race has no spells, no vault and no heroes to trade.
                let neutral = app.game.race_of_player(with).is_some();
                let mut rows: Vec<Row> = Cat::ALL
                    .into_iter()
                    .map(|cat| {
                        let free = !neutral || matches!(cat, Cat::Gold | Cat::Unit);
                        let any = free && app.can_pick(owner, to, cat);
                        row(
                            app.text(cat.key()),
                            any,
                            if any {
                                Act::Go(Menu::TradePick(side, cat))
                            } else {
                                Act::Nothing
                            },
                        )
                    })
                    .collect();
                rows.push(row(
                    app.text("diplomacy.forget_it"),
                    true,
                    Act::Go(Menu::Trade),
                ));
                (app.text("diplomacy.trade_category_prompt"), rows)
            }
            Menu::TradePick(side, cat) => {
                let (owner, to) = match side {
                    Side::Give => (HUMAN, with),
                    Side::Ask => (with, HUMAN),
                };
                let mut rows: Vec<Row> = if cat == Cat::Gold {
                    let gold = app
                        .game
                        .player(owner)
                        .map_or(0, |p| p.treasury().gold.floor());
                    app.gold_steps()
                        .into_iter()
                        .filter(|&g| side == Side::Ask || g <= gold)
                        .map(|g| {
                            row(
                                app.text_with(
                                    "diplomacy.goods_gold",
                                    &Args::new().count("gold", g),
                                ),
                                true,
                                Act::DraftAdd(side, Goods::gold(g)),
                            )
                        })
                        .collect()
                } else {
                    app.pick_things(owner, to, cat)
                        .into_iter()
                        .map(|(label, thing)| row(label, true, Act::DraftAdd(side, thing)))
                        .collect()
                };
                rows.push(row(
                    app.text("diplomacy.forget_it"),
                    true,
                    Act::Go(Menu::Trade),
                ));
                let key = if cat == Cat::Gold {
                    "diplomacy.trade_gold_prompt"
                } else {
                    "diplomacy.trade_which_prompt"
                };
                (app.text(key), rows)
            }
            Menu::Counter => {
                let Some(p) = self.waiting_offer(app) else {
                    return (say::menu_prompt(app.texts()), vec![forget()]);
                };
                let text = match p.kind {
                    ProposalKind::Trade { give, get } => app.text_with(
                        "diplomacy.counter_offer",
                        &Args::new()
                            .text("give", app.goods_text(give))
                            .text("get", app.goods_text(get)),
                    ),
                    _ => app.proposal_question(p),
                };
                // An open trade names no deal: it can only be countered or turned down.
                let open = matches!(p.kind, ProposalKind::Trade { give, get }
                    if give.is_empty() || get.is_empty());
                let can_counter = app.counterable(p);
                let (yes, change, no) = if app.game.is_call_to_arms(p) {
                    (
                        "diplomacy.counter_join",
                        "diplomacy.counter_price",
                        "diplomacy.counter_end_alliance",
                    )
                } else {
                    (
                        "diplomacy.counter_accept",
                        "diplomacy.counter_change",
                        "diplomacy.counter_refuse",
                    )
                };
                let mut rows = vec![row(
                    app.text(yes),
                    !open && app.game.check_proposal(p.from, HUMAN, p.kind).is_ok(),
                    Act::AnswerTrade(true),
                )];
                // A price for joining a war is paid or not.
                if !matches!(p.kind, ProposalKind::WarPrice { .. }) {
                    rows.push(row(app.text(change), can_counter, Act::ChangeTrade));
                }
                rows.push(row(app.text(no), true, Act::AnswerTrade(false)));
                (text, rows)
            }
            Menu::PickUnit(then) => {
                let (goods, back) = match then {
                    Then::Send => (self.draft.give, Menu::Trade),
                    Then::Accept => (
                        self.waiting_offer(app)
                            .map_or(Goods::NONE, |p| p.kind.part(false)),
                        Menu::Counter,
                    ),
                };
                let mut rows: Vec<Row> = goods
                    .lot
                    .map(|lot| app.lot_choices(lot))
                    .unwrap_or_default()
                    .into_iter()
                    .map(|(label, unit)| row(label, true, Act::PickUnit(unit, then)))
                    .collect();
                rows.push(row(app.text("diplomacy.forget_it"), true, Act::Go(back)));
                (app.text("diplomacy.trade_which_unit_prompt"), rows)
            }
            Menu::Greeting | Menu::Reply => (self.message.clone(), Vec::new()),
        }
    }

    /// The trade or treaty the wizard has put to the human and that waits for an answer.
    fn waiting_offer(&self, app: &App) -> Option<Proposal> {
        f4x_core::player::view::PlayerView::new(&app.game, HUMAN)
            .proposals_to_me()
            .into_iter()
            .find(|&p| {
                p.from == self.with
                    && (takes_counter(p.kind)
                        || matches!(p.kind, ProposalKind::WarPrice { .. })
                        || app.game.is_call_to_arms(p))
            })
    }

    /// The wizard speaks: the message is shown, the lips move, and the face takes the mood.
    fn diplo_say(&mut self, text: impl Into<String>, mood: Mood, leave_after: bool) {
        self.message = text.into();
        self.mood = mood;
        self.talk_since = get_time();
        self.menu = Menu::Reply;
        self.leave_after = leave_after;
    }

    /// Put a proposal and show the wizard's answer.
    fn diplo_propose(&mut self, app: &mut App, kind: ProposalKind) {
        self.diplo_send(app, kind, false, None);
    }

    /// Put a proposal, or answer the wizard's with one (`counter`), and show the answer. `pick` is
    /// the unit of the lot the human gives that goes (task 910), chosen before the wizard answers.
    fn diplo_send(
        &mut self,
        app: &mut App,
        kind: ProposalKind,
        counter: bool,
        pick: Option<f4x_core::world::serial::Serial>,
    ) {
        let with = self.with;
        let salt = app.game.round() as usize + usize::from(with.0);
        let level = relation_level(app.feeling(with));
        let command = if counter {
            f4x_core::diplomacy::DiplomacyCommand::Counter {
                player: HUMAN,
                from: with,
                kind,
            }
        } else {
            f4x_core::diplomacy::DiplomacyCommand::Propose {
                from: HUMAN,
                to: with,
                kind,
            }
        };
        // Whether this calls an ally to arms, asked before the answer changes the treaty.
        let call = !counter
            && app.game.is_call_to_arms(Proposal {
                from: HUMAN,
                to: with,
                kind,
                round: 0,
            });
        let mut events = app.game.apply(HUMAN, Command::Diplomacy(command));
        if events.iter().any(|e| matches!(e, Event::Rejected(_))) {
            app.note(events);
            let said = say::refused(app.texts(), kind, level, salt);
            self.diplo_say(said, Mood::Neutral, false);
            return;
        }
        if let Some(unit) = pick {
            app.pick_unit(with, unit);
        }
        events.extend(app.answer_proposals(with));
        let answer = events.iter().find_map(|e| match e {
            Event::Diplomacy(f4x_core::diplomacy::DiplomacyEvent::ProposalAnswered {
                accepted,
                lapsed,
                ..
            }) => Some((*accepted, *lapsed)),
            _ => None,
        });
        let countered = events.iter().any(|e| {
            matches!(e, Event::Diplomacy(f4x_core::diplomacy::DiplomacyEvent::ProposalCountered { new, .. })
                if new.to == HUMAN)
        });
        app.note(events);
        // A price not paid puts a call to arms to the human once more.
        let called_again = self
            .waiting_offer(app)
            .is_some_and(|p| app.game.is_call_to_arms(p));
        if countered || called_again {
            // The wizard has put a proposal of its own: show it, to accept, change or refuse.
            self.menu = Menu::Counter;
            self.message = self.diplo_rows(app).0;
            self.talk_since = get_time();
            self.mood = Mood::Neutral;
            return;
        }
        match answer {
            Some((true, _)) => {
                let said = say::accepted(app.texts(), kind, salt);
                self.diplo_say(said, Mood::Good, false)
            }
            Some((false, false)) if kind == ProposalKind::Threat => {
                let at_war = app.game.treaty(HUMAN, with) == Treaty::War;
                let key = if at_war {
                    "diplomacy.threat_war"
                } else {
                    "diplomacy.refused_threat"
                };
                let said = app.text(key);
                self.diplo_say(said, Mood::Bad, false);
            }
            Some((false, false)) if call && app.game.treaty(HUMAN, with) != Treaty::Alliance => {
                let said = app.text("diplomacy.call_refused");
                self.diplo_say(said, Mood::Bad, false);
            }
            Some((false, false)) => {
                let level = relation_level(app.feeling(with));
                let said = say::refused(app.texts(), kind, level, salt);
                self.diplo_say(said, Mood::Bad, false);
            }
            _ => self.diplo_say(say::lapsed(app.texts()), Mood::Neutral, false),
        }
    }

    fn diplo_act(&mut self, app: &mut App, act: Act) {
        let with = self.with;
        let salt = app.game.round() as usize + usize::from(with.0);
        match act {
            Act::Nothing => {}
            Act::Go(menu) => {
                self.menu = menu;
                self.message = self.diplo_rows(app).0;
            }
            Act::Back => {
                self.menu = Menu::Main;
                self.message = say::menu_prompt(app.texts());
            }
            Act::Leave => {
                if self.leaving.is_none() {
                    self.leaving = Some(get_time());
                }
            }
            Act::Propose(kind) => self.diplo_propose(app, kind),
            Act::Break => {
                let events = app.game.apply(
                    HUMAN,
                    Command::Diplomacy(f4x_core::diplomacy::DiplomacyCommand::BreakTreaty {
                        player: HUMAN,
                        with,
                    }),
                );
                app.note(events);
                self.diplo_say(say::treaty_broken(app.texts()), Mood::Bad, false);
            }
            Act::Gold(amount) => {
                let events = app.game.apply(
                    HUMAN,
                    Command::Diplomacy(f4x_core::diplomacy::DiplomacyCommand::GiveGold {
                        from: HUMAN,
                        to: with,
                        amount,
                    }),
                );
                let failed = events.iter().any(|e| matches!(e, Event::Rejected(_)));
                app.note(events);
                if !failed {
                    let said = say::gold_thanks(app.texts(), salt);
                    self.diplo_say(said, Mood::Good, false);
                }
            }
            Act::GiveSpell(spell) => {
                let events = app.game.apply(
                    HUMAN,
                    Command::Diplomacy(f4x_core::diplomacy::DiplomacyCommand::GiveSpell {
                        from: HUMAN,
                        to: with,
                        spell,
                    }),
                );
                let failed = events.iter().any(|e| matches!(e, Event::Rejected(_)));
                app.note(events);
                if !failed {
                    let said = say::spell_thanks(app.texts(), salt);
                    self.diplo_say(said, Mood::Good, false);
                }
            }
            Act::Swap { give, get } => self.diplo_propose(
                app,
                ProposalKind::Trade {
                    give: Goods::spell(give),
                    get: Goods::spell(get),
                },
            ),
            Act::StartTrade => {
                self.draft = Draft::default();
                self.menu = Menu::Trade;
                self.message = self.diplo_rows(app).0;
            }
            Act::DraftAdd(side, goods) => {
                self.draft.add(side, goods);
                self.menu = Menu::Trade;
                self.message = self.diplo_rows(app).0;
            }
            Act::DraftClear => {
                self.draft = Draft {
                    counter: self.draft.counter,
                    deal: self.draft.deal,
                    war: self.draft.war,
                    ..Draft::default()
                };
                self.message = self.diplo_rows(app).0;
            }
            Act::DraftSend => {
                if self.draft.pick.is_none() && app.must_pick(self.draft.give) {
                    self.menu = Menu::PickUnit(Then::Send);
                    self.message = self.diplo_rows(app).0;
                    return;
                }
                let kind = self.draft.kind();
                let counter = self.draft.counter;
                let pick = self.draft.pick;
                self.draft = Draft::default();
                self.diplo_send(app, kind, counter, pick);
            }
            Act::PickUnit(unit, then) => match then {
                Then::Send => {
                    self.draft.pick = Some(unit);
                    self.diplo_act(app, Act::DraftSend);
                }
                Then::Accept => {
                    app.pick_unit(with, unit);
                    self.diplo_act(app, Act::AnswerTrade(true));
                }
            },
            Act::ChangeTrade => {
                if let Some(p) = self.waiting_offer(app) {
                    self.draft = Draft::answering(p);
                }
                self.menu = Menu::Trade;
                self.message = self.diplo_rows(app).0;
            }
            Act::AnswerTrade(accept) => {
                let Some(p) = self.waiting_offer(app) else {
                    return;
                };
                // The human chooses the unit it gives first (task 910), unless it just has.
                let picked = matches!(self.menu, Menu::PickUnit(_));
                if accept && !picked && app.must_pick(p.kind.part(false)) {
                    self.menu = Menu::PickUnit(Then::Accept);
                    self.message = self.diplo_rows(app).0;
                    return;
                }
                let call = app.game.is_call_to_arms(p);
                let events = app.answer_offer(with, accept);
                app.note(events);
                let allied = app.game.treaty(HUMAN, with) == Treaty::Alliance;
                if call {
                    let (key, mood) = if accept {
                        ("diplomacy.call_thanks", Mood::Good)
                    } else {
                        ("diplomacy.call_betrayed", Mood::Bad)
                    };
                    let said = app.text(key);
                    self.diplo_say(said, mood, false);
                } else if matches!(p.kind, ProposalKind::WarPrice { .. }) && !accept {
                    // The ally has chosen between joining and ending the alliance.
                    let (key, mood) = if allied {
                        ("diplomacy.accepted_war", Mood::Neutral)
                    } else {
                        ("diplomacy.call_refused", Mood::Bad)
                    };
                    let said = app.text(key);
                    self.diplo_say(said, mood, false);
                } else if accept {
                    let said = say::accepted(app.texts(), p.kind, salt);
                    self.diplo_say(said, Mood::Good, false);
                } else {
                    let level = relation_level(app.feeling(with));
                    let said = say::refused(app.texts(), p.kind, level, salt);
                    self.diplo_say(said, Mood::Neutral, false);
                }
            }
        }
    }
}

impl Page for DiploUi {
    /// The talking wizard's own tune: the angry one when its mood is bad.
    fn music(&self, app: &App) -> Option<Track> {
        let w = app.wizard_tracks_of(self.with)?;
        Some(Track::looping(diplomacy_entry(w, self.mood_is_bad())))
    }

    fn frame(&mut self, app: &mut App, input: &Input) {
        let with = self.with;
        if !app.game.have_met(HUMAN, with) {
            self.leave(app);
            return;
        }
        clear_background(Color::new(0.03, 0.03, 0.05, 1.0));
        let lay = Layout::new();
        let view = (lay.origin.x, lay.origin.y, lay.scale);
        let level = relation_level(app.feeling(with));
        let slot = app.game.wizard(with).map_or(0, |w| w.portrait());
        let pictures = app.art.wizard(slot);

        // The room, the wizard, the mirror's frame over him, and the gargoyles' eyes.
        app.draw_pic(&lay, "diplomac", 0, 0, 0.0, 0.0);
        let talking = get_time() - self.talk_since;
        let frame = (talking / TALK_FRAME) as usize;
        if let Some(race) = app.game.race_of_player(with) {
            // A neutral player has no wizard to move its lips or show a mood: its race's picture
            // (`neutral_art.rs`) stays in the mirror.
            app.draw_neutral(
                &lay,
                race.num(),
                crate::neutral_art::Kind::Portrait,
                PORTRAIT_AT.0,
                PORTRAIT_AT.1,
            );
        } else if frame < TALK_FRAMES && self.menu != Menu::Main {
            app.draw_pic(
                &lay,
                "diplomac",
                pictures.talk,
                frame,
                PORTRAIT_AT.0,
                PORTRAIT_AT.1,
            );
        } else {
            let mood = self.mood.frame();
            app.draw_pic(
                &lay,
                "moodwiz",
                pictures.mirror,
                mood,
                PORTRAIT_AT.0,
                PORTRAIT_AT.1,
            );
        }
        app.draw_pic(&lay, "backgrnd", 18, 0, MIRROR_AT.0, MIRROR_AT.1);
        app.draw_pic(
            &lay,
            "diplomac",
            2 + level,
            0,
            LEFT_EYES_AT.0,
            LEFT_EYES_AT.1,
        );
        app.draw_pic(
            &lay,
            "diplomac",
            13 + level,
            0,
            RIGHT_EYES_AT.0,
            RIGHT_EYES_AT.1,
        );

        // What is said, and what may be answered.
        let (prompt, rows) = self.diplo_rows(app);
        let text = if rows.is_empty() {
            self.message.clone()
        } else {
            prompt
        };
        let line_height = app.art.text_height(MESSAGE_STYLE) + 1.0;
        let mut y = TEXT_Y;
        for line in app.diplo_wrap(MESSAGE_STYLE, &text, TEXT_W) {
            app.draw_styled(
                view,
                &Style::set(MESSAGE_STYLE, MESSAGE_SET),
                &line,
                TEXT_X,
                y,
            );
            y += line_height;
        }

        let click = input.mouse_pressed(MouseButton::Left);
        let mut chosen: Option<Act> = None;
        if rows.is_empty() {
            // A message waits to be read.
            if click || input.key_pressed(KeyCode::Space) || input.key_pressed(KeyCode::Enter) {
                if self.menu == Menu::Greeting {
                    if app.audience_refused(with) {
                        let salt = app.game.round() as usize;
                        let said = say::cold_shoulder(app.texts(), salt);
                        self.diplo_say(said, Mood::Bad, true);
                    } else {
                        chosen = Some(Act::Back);
                    }
                } else if self.leave_after {
                    chosen = Some(Act::Leave);
                } else {
                    chosen = Some(Act::Back);
                }
            }
        } else {
            let spacing = if rows.len() <= 5 {
                9.0
            } else {
                (42.0 / (rows.len() - 1) as f32).floor().min(9.0)
            };
            for (i, r) in rows.iter().enumerate() {
                let ry = MENU_Y + spacing * (i + 1) as f32;
                let rect = lay.rect((TEXT_X, ry - 1.0, TEXT_W, 8.0));
                let over = ui::hit(rect, true, input).hovered();
                if over && r.enabled {
                    draw_rectangle(
                        rect.x,
                        rect.y,
                        rect.w,
                        rect.h,
                        Color::new(0.85, 0.7, 0.3, 0.28),
                    );
                }
                if r.enabled {
                    app.draw_styled(
                        view,
                        &Style::set(MENU_STYLE, MENU_SET),
                        &r.label,
                        TEXT_X,
                        ry,
                    );
                } else {
                    app.draw_styled(
                        view,
                        &Style::flat(MENU_STYLE, MENU_OFF_TINT),
                        &r.label,
                        TEXT_X,
                        ry,
                    );
                }
                if over && r.enabled && click {
                    chosen = Some(r.act.clone());
                }
            }
        }
        if input.key_pressed(KeyCode::Escape) {
            chosen = Some(match self.menu {
                Menu::Main | Menu::Greeting => Act::Leave,
                Menu::Reply if self.leave_after => Act::Leave,
                _ => Act::Back,
            });
        }
        if self.leaving.is_none() {
            if let Some(act) = chosen {
                self.diplo_act(app, act);
            }
        }
        // The room fades in when it is entered and out when it is left.
        let now = get_time();
        let dark = match self.leaving {
            Some(since) => ((now - since) / FADE).min(1.0),
            None => 1.0 - ((now - self.opened) / FADE).min(1.0),
        };
        if dark > 0.0 {
            draw_rectangle(
                0.0,
                0.0,
                screen_width(),
                screen_height(),
                Color::new(0.0, 0.0, 0.0, dark as f32),
            );
        }
        if dark >= 1.0 && self.leaving.is_some() {
            self.leave(app);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use f4x_def::testdir::TestResult;

    const RIVAL: PlayerId = PlayerId(1);

    #[test]
    fn the_pact_menu_is_there_under_the_expanded_options() {
        for expanded in [false, true] {
            let mut app = App::for_test();
            app.game.make_contact(HUMAN, RIVAL);
            app.game.start_treaty(HUMAN, RIVAL, Treaty::Pact);
            app.game
                .scenario_change_settings(|s| s.rules.expanded_diplomacy = expanded);
            let ui = |menu| {
                let ui = DiploUi {
                    with: RIVAL,
                    menu,
                    ..DiploUi::default()
                };
                ui.diplo_rows(&app).1.into_iter()
            };
            assert_eq!(
                ui(Menu::Propose).any(|r| r.act == Act::Go(Menu::Pacts)),
                expanded
            );
            for kind in [ProposalKind::TradePact, ProposalKind::ResearchPact] {
                assert_eq!(
                    ui(Menu::Pacts).any(|r| r.act == Act::Propose(kind) && r.enabled),
                    expanded,
                    "{kind:?}"
                );
            }
        }
    }

    /// The app with a book of every realm for the human wizard, so the rival's spells are all
    /// ones the human's books allow.
    fn app_with_books() -> App {
        let mut app = App::for_test();
        let mut human = app.game.wizard_mut(HUMAN).expect("a human wizard");
        for &realm in f4x_core::rules::BOOK_REALMS {
            let books = &mut human.get_mut::<f4x_core::wizard::sheet::Books>().0;
            let n = books.entry(realm).or_insert(0);
            *n = (*n).max(3);
        }
        app
    }

    #[test]
    fn world_maps_are_offered_under_exchange_when_the_options_are_expanded() -> TestResult {
        let mut app = App::for_test();
        app.game.make_contact(HUMAN, RIVAL);
        app.game.start_treaty(HUMAN, RIVAL, Treaty::Pact);
        let ui = |menu| DiploUi {
            with: RIVAL,
            menu,
            ..DiploUi::default()
        };
        let leads_to = |app: &App, menu: Menu| {
            ui(Menu::Main)
                .diplo_rows(app)
                .1
                .iter()
                .any(|r| matches!(r.act, Act::Go(m) if m == menu))
        };
        for expanded in [false, true] {
            app.game
                .scenario_change_settings(|s| s.rules.expanded_diplomacy = expanded);
            assert_eq!(leads_to(&app, Menu::Exchange), expanded);
            assert_eq!(leads_to(&app, Menu::ExchangeRealm), !expanded);
        }
        let maps = ui(Menu::Exchange)
            .diplo_rows(&app)
            .1
            .into_iter()
            .find(|r| matches!(r.act, Act::Propose(ProposalKind::MapExchange)));
        assert!(maps.ok_or("no row for the maps")?.enabled);
        Ok(())
    }

    #[test]
    fn the_human_is_told_that_a_race_met_has_lost_its_independence() -> TestResult {
        let mut app = App::for_test();
        let race = app
            .game
            .player_ids()
            .into_iter()
            .find(|&p| app.game.race_of_player(p).is_some() && !app.game.is_dormant(p))
            .ok_or("no independent race")?;
        let news = f4x_core::diplomacy::DiplomacyEvent::IndependenceLost { player: race };
        assert_eq!(app.diplomacy_line(news.clone()), None, "never met");
        app.game.make_contact(HUMAN, race);
        let line = app.diplomacy_line(news).ok_or("no news")?;
        let num = app.game.race_of_player(race).ok_or("no race")?;
        let num = app.game.content().rules.races.get(num).num;
        let name = app.names.race_plural_term(num);
        assert!(line.contains(&name.text), "{line}");
        Ok(())
    }

    #[test]
    fn the_human_chooses_which_unit_of_a_lot_goes_before_the_offer_is_made() -> TestResult {
        let mut app = App::for_test();
        app.game.make_contact(HUMAN, RIVAL);
        let home = app.game.economy().cities_of(HUMAN)[0].1;
        let unit = f4x_core::rules::UnitId::new(113 /* high_men_paladins */);
        let made = [
            app.game.spawn_unit(HUMAN, home, unit),
            app.game.spawn_unit(HUMAN, home, unit),
        ];
        let lot = f4x_core::diplomacy::trade::UnitLot::of(&app.game, made[0]).ok_or("a lot")?;
        let mut ui = DiploUi {
            with: RIVAL,
            menu: Menu::Trade,
            ..DiploUi::default()
        };
        ui.draft.add(Side::Give, Goods::lot(lot));
        ui.draft.add(Side::Ask, Goods::gold(25));
        ui.diplo_act(&mut app, Act::DraftSend);
        assert_eq!(ui.menu, Menu::PickUnit(Then::Send), "asked which unit goes");
        let serials: Vec<_> = made
            .iter()
            .map(|&u| app.game.units().serial_of(u))
            .collect();
        let offered: Vec<_> = ui
            .diplo_rows(&app)
            .1
            .into_iter()
            .filter_map(|r| match r.act {
                Act::PickUnit(u, Then::Send) => Some(u),
                _ => None,
            })
            .collect();
        assert_eq!(
            offered, serials,
            "each unit of the lot, the one that goes unchosen first"
        );
        // The choice sends the offer, and the wizard's answer is spoken (the window's clock):
        // the sending is the same as without a choice.
        Ok(())
    }

    #[test]
    fn a_counter_starts_from_the_offer_turned_round_and_keeps_its_treaty() {
        let proposal = Proposal {
            from: RIVAL,
            to: HUMAN,
            kind: ProposalKind::Priced {
                deal: Deal::Alliance,
                give: Goods::NONE,
                get: Goods::gold(100),
            },
            round: 1,
        };
        let mut draft = Draft::answering(proposal);
        assert!(draft.counter);
        assert_eq!(draft.give, Goods::gold(100));
        assert_eq!(
            draft.kind(),
            ProposalKind::Priced {
                deal: Deal::Alliance,
                give: Goods::gold(100),
                get: Goods::NONE,
            }
        );
        draft.add(Side::Give, Goods::gold(50));
        assert!(matches!(
            draft.kind(),
            ProposalKind::Priced { give, .. } if give == Goods::gold(50)
        ));
    }

    #[test]
    fn the_counter_to_a_call_to_arms_is_the_price_asked_for_joining() {
        let third = PlayerId(2);
        let call = Proposal {
            from: RIVAL,
            to: HUMAN,
            kind: ProposalKind::WarOn(third),
            round: 0,
        };
        let mut draft = Draft::answering(call);
        assert!(draft.counter);
        draft.add(Side::Ask, Goods::gold(50));
        assert_eq!(
            draft.kind(),
            ProposalKind::WarPrice {
                third,
                price: Goods::gold(50),
            }
        );
    }

    #[test]
    fn what_a_wizard_can_give_is_what_the_other_lacks_the_dearest_first() -> TestResult {
        let mut app = app_with_books();
        let offered = app.spells_to_give(RIVAL, HUMAN);
        assert!(
            !offered.is_empty(),
            "the rival starts with spells the human lacks"
        );
        let human = app.game.wizard(HUMAN).ok_or("no human wizard")?;
        assert!(offered.iter().all(|&s| !human.knows(s)));
        let spells = &app.game.content().rules.spells;
        assert!(offered
            .windows(2)
            .all(|w| spells.get(w[0]).research_cost >= spells.get(w[1]).research_cost));
        let first = offered[0];
        assert!(app.game.cheat_learn_spell(HUMAN, first));
        assert!(!app.spells_to_give(RIVAL, HUMAN).contains(&first));
        Ok(())
    }

    #[test]
    fn the_exchange_menu_lists_the_realms_the_wizard_has_a_spell_in() {
        let app = app_with_books();
        let rules = &app.game.content().rules;
        let spells = app.spells_to_give(RIVAL, HUMAN);
        let realms = app.exchange_realms(RIVAL);
        assert!(!realms.is_empty());
        for realm in Realm::ALL {
            let has = spells.iter().any(|&s| rules.spells.get(s).realm == realm);
            assert_eq!(realms.contains(&realm), has, "{realm:?}");
        }
    }

    #[test]
    fn a_war_on_a_third_wizard_needs_a_third_wizard() {
        let app = App::for_test();
        assert!(app.third_wizards(RIVAL, true).is_empty());
        assert!(app.third_wizards(RIVAL, false).is_empty());
        assert_eq!(app.diplo_name(PlayerId(99)), "?");
        assert!(!app.audience_refused(RIVAL));
    }
}
