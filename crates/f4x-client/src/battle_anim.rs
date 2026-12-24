//! What a battle looks like while it plays: where each figure stands in its square, which way it
//! faces, and the walk, blow, shot and death animations that play after an order.

use f4x_battle::map::Pos;

use crate::spell_fx::SpellFx;

pub const STEP_TIME: f32 = 0.2;
const ATTACK_TIME: f32 = 0.6;
const SHOT_TIME: f32 = 0.9;
pub const SHOT_FLIGHT: f32 = 0.5;
const DEATH_TIME: f32 = 0.5;
pub const INSTANT_FRAME: f32 = 2.0 / 18.2;
const TELEPORT_FRAMES: usize = 8;
const SINK_FRAMES: usize = 4;
const RISE_FRAMES: usize = 5;
const WALK_FRAMES: &[u8] = &[0, 1, 2, 1];
const WALK_RATE: f32 = 7.0;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Anim {
    Move {
        unit: usize,
        path: Vec<Pos>,
    },
    Teleport {
        unit: usize,
        to: Pos,
    },
    Sink {
        unit: usize,
    },
    Rise {
        unit: usize,
        to: Pos,
    },
    Attack {
        attacker: usize,
        defender: usize,
        dealt: i32,
        taken: i32,
    },
    Shot {
        attacker: usize,
        defender: usize,
        dealt: i32,
    },
    Death {
        unit: usize,
    },
    Warning,
    Sound {
        cast: crate::audio::Key,
    },
    WallRise {
        wall: Option<bool>,
        frames: usize,
        line: String,
    },
    Spell {
        fx: SpellFx,
        frames: usize,
        cells: Vec<(Pos, usize)>,
        outcomes: Vec<u8>,
        line: String,
        sound: Option<crate::audio::Key>,
    },
}

impl Anim {
    pub fn duration(&self) -> f32 {
        match self {
            Anim::Move { path, .. } => path.len() as f32 * STEP_TIME,
            Anim::Teleport { .. } => TELEPORT_FRAMES as f32 * INSTANT_FRAME,
            Anim::Sink { .. } => SINK_FRAMES as f32 * INSTANT_FRAME,
            Anim::Rise { .. } => RISE_FRAMES as f32 * INSTANT_FRAME,
            Anim::Attack { .. } => ATTACK_TIME,
            Anim::Shot { .. } => SHOT_TIME,
            Anim::Death { .. } => DEATH_TIME,
            Anim::Sound { .. } | Anim::Warning => 0.0,
            Anim::WallRise { frames, .. } => *frames as f32 * SPELL_FRAME,
            Anim::Spell {
                fx, frames, cells, ..
            } => spell_time(fx, *frames, cells),
        }
    }
}

pub const SPELL_FRAME: f32 = 0.1;
pub const STONE_RISE_FRAMES: usize = 10;
pub const BOLT_FRAME: f32 = 0.06;

pub fn a_square_starts(cells: &[(Pos, usize)], before: f32, now: f32) -> bool {
    cells.iter().any(|&(_, delay)| {
        let start = delay as f32 * SPELL_FRAME;
        delay > 0 && start > before && start <= now
    })
}

fn spell_time(fx: &SpellFx, frames: usize, cells: &[(Pos, usize)]) -> f32 {
    match fx {
        SpellFx::Cell { .. } => {
            let latest = cells.iter().map(|&(_, delay)| delay).max().unwrap_or(0);
            (frames + latest) as f32 * SPELL_FRAME
        }
        SpellFx::Bolt { bolt, .. } => {
            let flight = bolt.frames().min(11) as f32 * BOLT_FRAME;
            flight + bolt.frames().saturating_sub(11) as f32 * SPELL_FRAME + 0.3
        }
        SpellFx::Ground { .. } => frames as f32 * SPELL_FRAME * 2.0,
        SpellFx::Chaos => {
            let latest = cells.iter().map(|&(_, delay)| delay).max().unwrap_or(0);
            (frames + latest) as f32 * SPELL_FRAME
        }
        SpellFx::Lightning => 0.8,
        SpellFx::Tint { .. } => 0.9,
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Visual {
    pub at: (f32, f32),
    pub facing: u8,
    pub frame: u8,
    pub alpha: f32,
    pub hurt: f32,
    pub sink: f32,
    pub twin: Option<((f32, f32), f32)>,
}

impl Visual {
    pub fn still(cell: Pos, facing: u8) -> Self {
        Self {
            at: (cell.0 as f32, cell.1 as f32),
            facing,
            frame: 1,
            alpha: 1.0,
            hurt: 0.0,
            sink: 0.0,
            twin: None,
        }
    }
}

pub fn facing(from: Pos, to: Pos) -> u8 {
    use std::cmp::Ordering::*;
    match (to.0.cmp(&from.0), from.1.cmp(&to.1)) {
        (Greater, Greater) => 0,
        (Equal, Greater) => 1,
        (Less, Greater) => 2,
        (Less, Equal) => 3,
        (Less, Less) => 4,
        (Equal, Less) => 5,
        (Greater, Less) => 6,
        (Greater, Equal) => 7,
        (Equal, Equal) => 2,
    }
}

pub fn figure_offset(count: usize, index: usize) -> (i32, i32) {
    const TABLE: &[&[(i32, i32)]] = &[
        &[(1, 8)],
        &[(-7, 9), (7, 9)],
        &[(0, 4), (-6, 10), (7, 10)],
        &[(1, 4), (8, 8), (1, 12), (-7, 8)],
        &[(1, 4), (8, 8), (1, 12), (-7, 8), (1, 8)],
        &[(1, 4), (9, 8), (-8, 8), (1, 12), (-3, 9), (4, 7)],
        &[(1, 4), (10, 8), (-8, 8), (1, 12), (6, 6), (-3, 11), (1, 8)],
        &[
            (1, 4),
            (10, 8),
            (-8, 8),
            (2, 12),
            (6, 6),
            (-3, 12),
            (-2, 7),
            (3, 9),
        ],
    ];
    let row = TABLE[count.clamp(1, 8) - 1];
    row[index.min(row.len() - 1)]
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Blood {
    pub gibs: usize,
    pub lost: usize,
    pub since: f32,
}

pub fn blood(figures: u32, hits: i32, damage: i32, since: f32) -> Option<Blood> {
    if damage <= 0 || since < 0.0 {
        return None;
    }
    let gibs = if figures == 0 {
        3
    } else {
        ((damage + figures as i32 / 2) / (figures as i32 * 2)).min(5)
    };
    let hits = hits.max(1);
    Some(Blood {
        gibs: gibs.max(1) as usize,
        lost: (((damage + hits - 1) / hits) as usize).min(figures as usize),
        since,
    })
}

pub fn blood_frame(unit: usize, index: usize, b: Blood) -> Option<usize> {
    let start = ((unit * 7 + index * 5 + 3) % 4) as i32 - 1;
    let frame = (start + (b.since * 12.0) as i32).min(5) - 2;
    let frame = if frame == 3 && b.lost == index + 1 {
        2
    } else {
        frame
    };
    usize::try_from(frame).ok()
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn walk_frame(time: f32) -> u8 {
    WALK_FRAMES[(time * WALK_RATE) as usize % WALK_FRAMES.len()]
}

fn frame_of(t: f32, frames: usize) -> usize {
    ((t / INSTANT_FRAME) as usize).min(frames - 1)
}

/// The original counts `i` down from 150 in steps of 20.
pub fn teleport_fade(frame: usize) -> (f32, f32) {
    let i = 150 - 20 * frame as i32;
    let leaving = if i > 50 { (i - 50) as f32 / 100.0 } else { 0.0 };
    let arriving = if i <= 100 {
        (100 - i) as f32 / 100.0
    } else {
        0.0
    };
    (leaving, arriving)
}

pub fn tunnel_step(frame: usize) -> (bool, f32, f32) {
    if frame < 4 {
        let i = (4 - frame) as f32;
        (false, (5.0 - i) * 5.0, i * 0.2)
    } else {
        let i = (frame - 4) as f32;
        (true, 20.0 - i * 5.0, i * 0.2)
    }
}

pub fn visual_in(anim: &Anim, t: f32, unit: usize, cell: Pos, base_facing: u8) -> Option<Visual> {
    let mut v = Visual::still(cell, base_facing);
    match anim {
        Anim::Move { unit: u, path } if *u == unit => {
            let steps: Vec<Pos> = std::iter::once(cell).chain(path.iter().copied()).collect();
            let i = ((t / STEP_TIME) as usize).min(steps.len().saturating_sub(2));
            let (a, b) = (steps[i], steps[(i + 1).min(steps.len() - 1)]);
            let f = ((t - i as f32 * STEP_TIME) / STEP_TIME).clamp(0.0, 1.0);
            v.at = (
                lerp(a.0 as f32, b.0 as f32, f),
                lerp(a.1 as f32, b.1 as f32, f),
            );
            v.facing = facing(a, b);
            v.frame = walk_frame(t);
            Some(v)
        }
        Anim::Teleport { unit: u, to } if *u == unit => {
            let (leaving, arriving) = teleport_fade(frame_of(t, TELEPORT_FRAMES));
            let there = (to.0 as f32, to.1 as f32);
            if leaving > 0.0 {
                v.alpha = leaving;
                if arriving > 0.0 {
                    v.twin = Some((there, arriving));
                }
            } else {
                v.at = there;
                v.alpha = arriving;
            }
            Some(v)
        }
        Anim::Sink { unit: u } if *u == unit => {
            let (_, sink, alpha) = tunnel_step(frame_of(t, SINK_FRAMES));
            v.sink = sink;
            v.alpha = alpha;
            Some(v)
        }
        Anim::Rise { unit: u, to } if *u == unit => {
            let (_, sink, alpha) = tunnel_step(4 + frame_of(t, RISE_FRAMES));
            v.at = (to.0 as f32, to.1 as f32);
            v.sink = sink;
            v.alpha = alpha;
            Some(v)
        }
        Anim::Death { unit: u } if *u == unit => {
            v.alpha = (1.0 - t / DEATH_TIME).clamp(0.0, 1.0);
            v.frame = 3;
            Some(v)
        }
        _ => None,
    }
}

pub fn visual_between(
    anim: &Anim,
    t: f32,
    unit: usize,
    cell: Pos,
    other: Pos,
    base_facing: u8,
) -> Option<Visual> {
    let (attacker, defender, melee, total) = match anim {
        Anim::Attack {
            attacker, defender, ..
        } => (*attacker, *defender, true, ATTACK_TIME),
        Anim::Shot {
            attacker, defender, ..
        } => (*attacker, *defender, false, SHOT_TIME),
        _ => return None,
    };
    let mut v = Visual::still(cell, base_facing);
    let phase = (t / total).clamp(0.0, 1.0);
    if unit == attacker {
        v.facing = facing(cell, other);
        if melee {
            let reach = (phase * std::f32::consts::PI).sin() * 0.35;
            v.at = (
                cell.0 as f32 + (other.0 - cell.0) as f32 * reach,
                cell.1 as f32 + (other.1 - cell.1) as f32 * reach,
            );
            v.frame = if phase < 0.5 { 1 } else { 3 };
        } else {
            v.frame = 1;
        }
        Some(v)
    } else if unit == defender {
        v.facing = facing(cell, other);
        let hit_at = if melee { 0.4 } else { SHOT_FLIGHT };
        if phase > hit_at {
            let left = 1.0 - (phase - hit_at) / (1.0 - hit_at);
            v.hurt = left.clamp(0.0, 1.0);
            v.frame = 3;
        }
        Some(v)
    } else {
        None
    }
}

pub fn missile_progress(t: f32) -> Option<f32> {
    let flight = SHOT_TIME * SHOT_FLIGHT;
    (t < flight).then(|| (t / flight).clamp(0.0, 1.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn facing_follows_the_original_table() {
        let m = |p: Pos| (20 - p.0, p.1);
        let f = |a: Pos, b: Pos| facing(m(a), m(b));
        assert_eq!(f((5, 5), (4, 4)), 0);
        assert_eq!(f((5, 5), (5, 4)), 1);
        assert_eq!(f((5, 5), (6, 4)), 2);
        assert_eq!(f((5, 5), (6, 5)), 3);
        assert_eq!(f((5, 5), (6, 6)), 4);
        assert_eq!(f((5, 5), (5, 6)), 5);
        assert_eq!(f((5, 5), (4, 6)), 6);
        assert_eq!(f((5, 5), (4, 5)), 7);
        assert_eq!(f((5, 5), (5, 5)), 2);
    }

    #[test]
    fn figures_stand_where_the_original_puts_them() {
        assert_eq!(figure_offset(1, 0), (1, 8));
        assert_eq!(figure_offset(2, 1), (7, 9));
        assert_eq!(figure_offset(8, 7), (3, 9));
        assert_eq!(figure_offset(6, 5), (4, 7));
        assert_eq!(figure_offset(12, 0), figure_offset(8, 0));
        for n in 1..=8 {
            for i in 0..n {
                let _ = figure_offset(n, i);
            }
        }
    }

    #[test]
    fn a_walker_is_between_two_squares_half_way_through_a_step() {
        let anim = Anim::Move {
            unit: 3,
            path: vec![(5, 5), (6, 5)],
        };
        let v = visual_in(&anim, STEP_TIME * 0.5, 3, (4, 5), 2)
            .expect("the unit has a place on screen");
        assert!((v.at.0 - 4.5).abs() < 1e-4 && (v.at.1 - 5.0).abs() < 1e-4);
        assert_eq!(v.facing, 7);
        let v = visual_in(&anim, STEP_TIME * 1.5, 3, (4, 5), 2)
            .expect("the unit has a place on screen");
        assert!((v.at.0 - 5.5).abs() < 1e-4);
        assert!(visual_in(&anim, 0.1, 4, (4, 5), 2).is_none());
        assert_eq!(anim.duration(), 2.0 * STEP_TIME);
    }

    #[test]
    fn the_end_of_a_walk_is_the_last_square() {
        let anim = Anim::Move {
            unit: 0,
            path: vec![(1, 0), (2, 0)],
        };
        let v = visual_in(&anim, anim.duration(), 0, (0, 0), 2)
            .expect("the unit has a place on screen");
        assert!((v.at.0 - 2.0).abs() < 1e-4);
    }

    #[test]
    fn blood_grows_with_the_damage_and_the_figures_vanish_at_its_end() {
        assert_eq!(blood(4, 2, 0, 0.1), None);
        let b = blood(4, 2, 5, 0.0).expect("the blow draws blood");
        assert_eq!((b.gibs, b.lost), (1, 3));
        assert_eq!(blood(1, 2, 20, 0.0).expect("the blow draws blood").gibs, 5);
        let late = Blood { since: 1.0, ..b };
        assert_eq!(blood_frame(0, 0, late), Some(3));
        assert_eq!(blood_frame(0, 2, late), Some(2));
        assert_eq!(blood_frame(0, 5, Blood { since: 0.0, ..b }), None);
    }

    #[test]
    fn a_blow_lunges_and_returns_and_hurts_the_defender_late() {
        let anim = Anim::Attack {
            attacker: 0,
            defender: 1,
            dealt: 0,
            taken: 0,
        };
        let a = |t| {
            visual_between(&anim, t, 0, (5, 5), (6, 5), 2).expect("the unit has a place on screen")
        };
        assert_eq!(a(0.0).at, (5.0, 5.0));
        assert!(a(ATTACK_TIME * 0.5).at.0 > 5.2);
        assert!((a(ATTACK_TIME).at.0 - 5.0).abs() < 1e-3);
        let d = |t| {
            visual_between(&anim, t, 1, (6, 5), (5, 5), 7).expect("the unit has a place on screen")
        };
        assert_eq!(d(0.0).hurt, 0.0);
        assert!(d(ATTACK_TIME * 0.5).hurt > 0.5);
        assert_eq!(d(0.0).facing, 3);
    }

    #[test]
    fn a_teleporter_fades_out_and_in_over_the_same_frames() {
        assert_eq!(teleport_fade(0), (1.0, 0.0));
        let (leaving, arriving) = teleport_fade(3);
        assert!((leaving - 0.4).abs() < 1e-6 && (arriving - 0.1).abs() < 1e-6);
        assert_eq!(teleport_fade(5), (0.0, 0.5));
        let (_, last) = teleport_fade(7);
        assert!((last - 0.9).abs() < 1e-6);
        let anim = Anim::Teleport {
            unit: 1,
            to: (7, 4),
        };
        let first = visual_in(&anim, 0.0, 1, (2, 2), 2).expect("the unit has a place on screen");
        assert_eq!(first.at, (2.0, 2.0));
        assert!(first.twin.is_none());
        let middle = visual_in(&anim, INSTANT_FRAME * 4.5, 1, (2, 2), 2)
            .expect("the unit has a place on screen");
        assert_eq!(middle.at, (2.0, 2.0));
        assert_eq!(middle.twin.map(|(at, _)| at), Some((7.0, 4.0)));
        let end = visual_in(&anim, anim.duration(), 1, (2, 2), 2)
            .expect("the unit has a place on screen");
        assert_eq!(end.at, (7.0, 4.0));
        assert!(end.twin.is_none() && end.alpha > 0.8);
        assert!(visual_in(&anim, 0.0, 2, (2, 2), 2).is_none());
    }

    #[test]
    fn a_merging_unit_sinks_where_it_stands_and_fades() {
        assert_eq!(tunnel_step(0), (false, 5.0, 0.8));
        assert_eq!(tunnel_step(3), (false, 20.0, 0.2 * 1.0));
        let anim = Anim::Sink { unit: 0 };
        let down = visual_in(&anim, INSTANT_FRAME * 1.5, 0, (1, 1), 2)
            .expect("the unit has a place on screen");
        assert_eq!(down.at, (1.0, 1.0));
        assert_eq!(down.sink, 10.0);
        let end = visual_in(&anim, anim.duration() * 2.0, 0, (1, 1), 2)
            .expect("the unit has a place on screen");
        assert_eq!(end.at, (1.0, 1.0));
        assert!(end.alpha <= 0.2 + 1e-6);
        assert!(visual_in(&anim, 0.0, 5, (1, 1), 2).is_none());
    }

    #[test]
    fn a_surfacing_unit_rises_on_the_square_it_was_given() {
        let anim = Anim::Rise {
            unit: 3,
            to: (7, 2),
        };
        let start = visual_in(&anim, 0.0, 3, (1, 1), 2).expect("the unit has a place on screen");
        assert_eq!((start.at, start.sink, start.alpha), ((7.0, 2.0), 20.0, 0.0));
        let end = visual_in(&anim, anim.duration() * 2.0, 3, (1, 1), 2)
            .expect("the unit has a place on screen");
        assert_eq!((end.sink, end.at), (0.0, (7.0, 2.0)));
        assert!(end.alpha > 0.7);
    }

    #[test]
    fn the_dying_fade_out() {
        let anim = Anim::Death { unit: 2 };
        let start = visual_in(&anim, 0.0, 2, (3, 3), 2).expect("the unit has a place on screen");
        let end =
            visual_in(&anim, DEATH_TIME, 2, (3, 3), 2).expect("the unit has a place on screen");
        assert_eq!(start.alpha, 1.0);
        assert_eq!(end.alpha, 0.0);
    }

    #[test]
    fn a_spell_on_several_squares_sounds_as_each_later_square_starts() {
        let cell = |d: usize| ((0, 0), d);
        let cells = [cell(0), cell(2), cell(4)];
        assert!(!a_square_starts(&cells, 0.0, 0.1));
        assert!(a_square_starts(&cells, 0.1, 2.5 * SPELL_FRAME));
        assert!(a_square_starts(
            &cells,
            3.0 * SPELL_FRAME,
            4.0 * SPELL_FRAME
        ));
        assert!(!a_square_starts(&cells, 4.0 * SPELL_FRAME, 9.0));
        assert!(!a_square_starts(&[cell(0)], 0.0, 9.0));
    }

    #[test]
    fn a_missile_flies_then_lands() {
        assert_eq!(missile_progress(0.0), Some(0.0));
        assert!(missile_progress(SHOT_TIME * 0.3).expect("the missile is in flight") > 0.4);
        assert_eq!(missile_progress(SHOT_TIME), None);
    }
}
