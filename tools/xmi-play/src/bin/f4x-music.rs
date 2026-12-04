//! `f4x-music`: render the original's songs to OGG with the MT-32 emulation. Started by `f4x-setup`;
//! it can also be run by hand. Several songs are rendered at once. Progress goes to the standard
//! output, one line for each finished song: `rendered N/M NAME`, and `done M` at the end. Problems go
//! to the standard error and the exit status is not zero. Warnings (a timbre the library lacks, a
//! controller ignored: something replaced by the unit's own sound or dropped) go to the standard
//! error as `NAME: warning: ...` lines, with a count at the end; `--report FILE` also writes every
//! song's summary and warnings there, and `--strict` makes a warning an error. Every song is played
//! after the game's startup setup (`startup`); what it sets up is printed once, its warnings as
//! `startup: warning: ...`.
//!
//! LGPL-2.1-or-later, like `mt32-rs` which it links (this folder is its own workspace, apart from
//! the game's: `docs/installer-design.md` 3.3).

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

use xmi_play::ogg;
use xmi_play::render::{self, Unit};
use xmi_play::xmi::Timing;

const USAGE: &str = "usage: f4x-music --songs DIR --out DIR --roms DIR --timbres FILE [--jobs N]
                 [--report FILE] [--strict]

Render every .xmi song of --songs to an OGG file of the same name in --out.
  --roms DIR       the folder with mt32_ctrl_2_07.rom and mt32_pcm.rom
  --timbres FILE   the timbre library of the original (fat.mt)
  --jobs N         songs rendered at once (default: the number of processor cores, at most 8)
  --report FILE    write each song's timbres and warnings to FILE
  --strict         stop at the first song with a warning";

struct Options {
    songs: PathBuf,
    out: PathBuf,
    roms: PathBuf,
    timbres: PathBuf,
    jobs: usize,
    report: Option<PathBuf>,
    strict: bool,
}

fn parse(args: &[String]) -> Result<Options, String> {
    let (mut songs, mut out, mut roms, mut timbres, mut jobs) = (None, None, None, None, None);
    let (mut report, mut strict) = (None, false);
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        let mut value = || it.next().cloned().ok_or(format!("{arg} needs a value"));
        match arg.as_str() {
            "--songs" => songs = Some(PathBuf::from(value()?)),
            "--out" => out = Some(PathBuf::from(value()?)),
            "--roms" => roms = Some(PathBuf::from(value()?)),
            "--timbres" => timbres = Some(PathBuf::from(value()?)),
            "--report" => report = Some(PathBuf::from(value()?)),
            "--strict" => strict = true,
            "--jobs" => {
                jobs = Some(
                    value()?
                        .parse::<usize>()
                        .ok()
                        .filter(|n| *n > 0)
                        .ok_or("--jobs needs a number above 0")?,
                );
            }
            other => return Err(format!("unknown option {other}")),
        }
    }
    let need = |v: Option<PathBuf>, name: &str| v.ok_or(format!("{name} is missing"));
    let cores = std::thread::available_parallelism()
        .map_or(1, usize::from)
        .min(8);
    Ok(Options {
        songs: need(songs, "--songs")?,
        out: need(out, "--out")?,
        roms: need(roms, "--roms")?,
        timbres: need(timbres, "--timbres")?,
        jobs: jobs.unwrap_or(cores),
        report,
        strict,
    })
}

/// A song's summary line and its warnings.
type SongReport = (String, Vec<String>);

/// Render one song to OGG; returns its report.
fn render_one(unit: &Unit, song: &Path, out: &Path) -> Result<SongReport, String> {
    let rendered = render::render(unit, song, render::Options::default())?;
    let name = song.file_stem().unwrap_or_default();
    ogg::write_stereo(
        &rendered.samples,
        rendered.rate,
        &out.join(name).with_extension("ogg"),
    )?;
    let report = rendered.report;
    Ok((report.summary(Timing::Fixed), report.warnings))
}

fn run(args: &[String]) -> Result<(), String> {
    let options = parse(args)?;
    let unit = Unit::read(&options.roms, &options.timbres, true)?;
    println!("{}", unit.startup_summary());
    for w in &unit.startup_warnings {
        eprintln!("startup: warning: {w}");
    }
    if options.strict && !unit.startup_warnings.is_empty() {
        return Err(format!(
            "the startup setup: {} warnings (--strict)",
            unit.startup_warnings.len()
        ));
    }
    let songs = render::xmi_files(&options.songs)?;
    std::fs::create_dir_all(&options.out)
        .map_err(|e| format!("cannot create {}: {e}", options.out.display()))?;
    let next = AtomicUsize::new(0);
    let finished = AtomicUsize::new(0);
    let failure: Mutex<Option<String>> = Mutex::new(None);
    // Each song's summary and warnings, by its place in the list.
    let reports: Mutex<Vec<Option<SongReport>>> = Mutex::new(vec![None; songs.len()]);
    std::thread::scope(|scope| {
        for _ in 0..options.jobs.min(songs.len()) {
            scope.spawn(|| loop {
                let at = next.fetch_add(1, Ordering::SeqCst);
                let Some(song) = songs.get(at) else { return };
                if failure.lock().is_ok_and(|f| f.is_some()) {
                    return;
                }
                match render_one(&unit, song, &options.out) {
                    Ok((summary, warnings)) => {
                        let name = song.file_stem().unwrap_or_default().to_string_lossy();
                        for w in &warnings {
                            eprintln!("{name}: warning: {w}");
                        }
                        if options.strict && !warnings.is_empty() {
                            if let Ok(mut slot) = failure.lock() {
                                slot.get_or_insert(format!(
                                    "{name}: {} warnings (--strict)",
                                    warnings.len()
                                ));
                            }
                            return;
                        }
                        if let Ok(mut all) = reports.lock() {
                            all[at] = Some((summary, warnings));
                        }
                        let n = finished.fetch_add(1, Ordering::SeqCst) + 1;
                        println!("rendered {n}/{} {name}", songs.len());
                    }
                    Err(why) => {
                        let name = song.file_name().unwrap_or_default().to_string_lossy();
                        if let Ok(mut slot) = failure.lock() {
                            slot.get_or_insert(format!("{name}: {why}"));
                        }
                        return;
                    }
                }
            });
        }
    });
    if let Some(why) = failure.into_inner().map_err(|e| e.to_string())? {
        return Err(why);
    }
    let reports = reports.into_inner().map_err(|e| e.to_string())?;
    let warned: usize = unit.startup_warnings.len()
        + reports
            .iter()
            .flatten()
            .map(|(_, w)| w.len())
            .sum::<usize>();
    if let Some(path) = &options.report {
        let mut text = format!("{}\n", unit.startup_summary());
        for w in &unit.startup_warnings {
            text += &format!("  warning: {w}\n");
        }
        for (song, report) in songs.iter().zip(&reports) {
            let name = song.file_stem().unwrap_or_default().to_string_lossy();
            if let Some((summary, warnings)) = report {
                text += &format!("{name}: {summary}\n");
                for w in warnings {
                    text += &format!("  warning: {w}\n");
                }
            }
        }
        std::fs::write(path, text).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    }
    if warned > 0 {
        eprintln!(
            "{warned} warnings in {} songs",
            reports
                .iter()
                .flatten()
                .filter(|(_, w)| !w.is_empty())
                .count()
        );
    }
    println!("done {}", songs.len());
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "-h" || a == "--help") {
        println!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("{why}\n\n{USAGE}");
            ExitCode::FAILURE
        }
    }
}
