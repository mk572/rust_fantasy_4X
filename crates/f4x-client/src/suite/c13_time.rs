//! Class 13 of `docs/f4x-client-test-design.md`: the animations and scenes end, and end the same at any
//! frame rate. They read the clock through `gfx::get_time`, which the test sets, so each is played here at
//! several step sizes: it is still up after its first frame, it is gone within a bound of seconds, and
//! what is left is the same for every step.

use f4x_def::testdir::{deep, evenly, par_map, sample};

use crate::gfx::headless;
use crate::input::Input;
use crate::view::App;

use super::support::{app, frame};

type Start = Box<dyn Fn(&mut App) + Send + Sync>;

/// Something is up that is not the overland map and its log.
fn busy(app: &App) -> bool {
    !app.modals.is_empty()
        || !app.end_scenes.is_empty()
        || !matches!(app.screen, crate::view::Screen::Map)
}

fn left(app: &App) -> String {
    format!(
        "{:?} {:?} {} round {}",
        app.screen,
        app.modals.kinds().collect::<Vec<_>>(),
        app.end_scenes.len(),
        app.game.round()
    )
}

/// What one run of an animation did.
#[derive(Debug)]
enum Run {
    /// Nothing came up: not an animation in this game.
    Nothing,
    /// It was gone after its first frame.
    GoneAtOnce,
    /// Still there after the bound.
    Never(f64),
    /// Over, leaving this.
    Over(String),
}

/// The bound, in seconds, on any scene of the game: the longest is the end scenes.
const BOUND: f64 = 240.0;

fn play(start: &Start, step: f64) -> Run {
    let mut app = app();
    headless::set_time(0.0);
    start(&mut app);
    if !busy(&app) {
        return Run::Nothing;
    }
    frame(&mut app, &Input::default());
    if !busy(&app) {
        return Run::GoneAtOnce;
    }
    let mut t = 0.0;
    let mut frames = 0;
    // A step past the bound still gets a few frames: a scene of several stages needs one per stage.
    while t < BOUND || frames < 6 {
        frames += 1;
        t += step;
        headless::set_time(t);
        frame(&mut app, &Input::default());
        if !busy(&app) {
            return Run::Over(left(&app));
        }
    }
    Run::Never(BOUND)
}

fn spell_nums(app: &App) -> Vec<u16> {
    app.game
        .content()
        .rules
        .spells
        .defs()
        .iter()
        .map(|d| d.num)
        .collect()
}

fn starters() -> Vec<(String, Start)> {
    let mut all: Vec<(String, Start)> = Vec::new();
    for name in [
        "win",
        "lose",
        "mastery_lost",
        "parade",
        "conquest",
        "return",
    ] {
        all.push((
            format!("end scene {name}"),
            Box::new(move |a| a.open_test_scene(name)),
        ));
    }
    all.push(("wrath".into(), Box::new(|a| a.open_test_wrath(0, 0.0))));
    for zombies in [true, false] {
        all.push((
            format!("undead zombies={zombies}"),
            Box::new(move |a| a.open_test_undead(zombies, 3, 0.0)),
        ));
    }
    all.push(("mastery".into(), Box::new(|a| a.open_test_mastery(0, 0.0))));
    let nums = spell_nums(&app());
    let picked = evenly(&nums, sample(nums.len(), 6));
    for n in picked {
        all.push((
            format!("global {n}"),
            Box::new(move |a| a.open_test_global(n, 0, 0.0)),
        ));
        all.push((
            format!("wizard anim {n}"),
            Box::new(move |a| a.open_test_wizard_anim(n, 0, 0.0)),
        ));
        all.push((
            format!("city scroll {n}"),
            Box::new(move |a| a.open_test_city_scroll(n, 0, 0.0)),
        ));
        all.push((
            format!("summon {n}"),
            Box::new(move |a| a.open_test_summon(n, 0, 0.0)),
        ));
        all.push((
            format!("learn {n}"),
            Box::new(move |a| a.open_test_learn(n, 0.0)),
        ));
    }
    all
}

#[test]
fn every_animation_ends_at_every_frame_rate_and_leaves_the_same_game() {
    let steps: &[f64] = if deep() {
        &[0.001, 0.016, 0.1, 1.0, 1000.0]
    } else {
        &[0.033, 0.1, 1.0, 1000.0]
    };
    let all = starters();
    let results = par_map(&all, |(name, start)| {
        let runs: Vec<(f64, Run)> = steps.iter().map(|&s| (s, play(start, s))).collect();
        (name.clone(), runs)
    });
    let (mut problems, mut animated) = (Vec::new(), 0);
    for (name, runs) in results {
        if runs.iter().all(|(_, r)| matches!(r, Run::Nothing)) {
            continue;
        }
        animated += 1;
        let mut left: Option<String> = None;
        for (step, run) in runs {
            match run {
                Run::Nothing => problems.push(format!("{name}: nothing came up at step {step}")),
                Run::GoneAtOnce => {
                    problems.push(format!("{name}: gone after its first frame at step {step}"))
                }
                Run::Never(s) => {
                    problems.push(format!("{name}: still up after {s} s at step {step}"))
                }
                Run::Over(state) => match &left {
                    None => left = Some(state),
                    Some(first) if *first != state => {
                        problems.push(format!(
                            "{name}: step {step} leaves {state}, another step leaves {first}"
                        ));
                    }
                    _ => {}
                },
            }
        }
    }
    assert!(
        animated >= 8,
        "only {animated} animations came up: the starters do nothing"
    );
    problems.sort();
    assert!(
        problems.is_empty(),
        "{} problems:\n{}",
        problems.len(),
        problems.join("\n")
    );
}
