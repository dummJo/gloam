// Copyright (c) 2026 dummJo / DummVinci. MIT licensed, see LICENSE and NOTICE.
//! Command line of gloam. Without a command it opens the window.
//!
//! On Windows gloam is a program with a window: a double click opens no console. Where there is nothing to print to, what
//! the player has to see (a taken port, a failed install) is shown in a small window, and the error is also kept in
//! `last-error.txt` in the data folder.
//!
//! A program with a window has no console, so nothing it prints reaches a terminal. What `gpu`, `train` and `setup`
//! print, and their errors (they open no message window), are seen only when redirected, for example `gloam gpu > gpu.txt`
//! or `gloam setup > setup.txt 2>&1`. `--no-window` only keeps the message window from opening; it does not give back a
//! console.
#![cfg_attr(all(windows, not(test)), windows_subsystem = "windows")]

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use anyhow::{Context as _, Result, bail};
use clap::{Parser, Subcommand, ValueEnum};
use gloam_companion::{Book, FILE_NAME, window};
use gloam_core::catalog::Catalog;
use gloam_core::review::{self, Outcome as Fought, Record};
use gloam_core::sample;
use gloam_desktop::engine::Engine;
use gloam_desktop::listen::{Listener, PORT};
use gloam_desktop::{install, popout, setup};
use gloam_learn::gpu::{Gpu, survey};
use gloam_learn::store::Store;
use gloam_learn::train::{MOST, NEEDED, Outcome, train};

/// Advice for Dota Underlords matches against AI opponents. You play, gloam explains.
#[derive(Debug, Parser)]
#[command(version, about)]
struct Args {
    /// Folder for recorded fights and the trained model.
    #[arg(long, global = true)]
    data: Option<PathBuf>,
    /// Use this GPU, numbered as in `gloam gpu`, instead of the best one.
    #[arg(long, global = true)]
    gpu: Option<usize>,
    /// Local port the game sends to.
    #[arg(long, global = true, default_value_t = PORT, value_parser = clap::value_parser!(u16).range(1..))]
    port: u16,
    /// Do not open the message window for errors and results (for scripts). Output still needs redirecting.
    #[arg(long, global = true)]
    no_window: bool,
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum DemoScene {
    Shop,
    Underlord,
    Fight,
    AfterFight,
    Startup,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum CompanionTab {
    Prepare,
    Notes,
    Checklist,
    References,
}

impl From<CompanionTab> for window::Section {
    fn from(tab: CompanionTab) -> Self {
        match tab {
            CompanionTab::Prepare => Self::Prepare,
            CompanionTab::Notes => Self::Notes,
            CompanionTab::Checklist => Self::Checklist,
            CompanionTab::References => Self::References,
        }
    }
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Open the window and wait for the game (the default).
    Run,
    /// Show the window with a made-up match. Records nothing.
    Demo {
        /// Save a screenshot of a synthetic match as a new PPM image and close.
        #[arg(long)]
        screenshot: Option<PathBuf>,
        /// Choose a synthetic screenshot scene; the default is the shop.
        #[arg(long, value_enum, requires = "screenshot")]
        scene: Option<DemoScene>,
    },
    /// Copy gloam.exe to the app folder (next to the data folder) and put a shortcut with the icon on the desktop.
    /// An existing Gloam.lnk is replaced. To uninstall, delete the app folder and Gloam.lnk.
    Install {
        /// Desktop folder, if gloam does not find it.
        #[arg(long)]
        desktop: Option<PathBuf>,
    },
    /// Make Underlords send its state to gloam: adds one file to its cfg folder.
    Setup {
        /// Underlords folder, if gloam does not find it.
        #[arg(long)]
        game: Option<PathBuf>,
        /// Remove the file again.
        #[arg(long)]
        remove: bool,
    },
    /// Check the public GitHub channel now, without opening the game.
    CheckUpdate,
    /// List the GPUs, their speed, and the one gloam uses.
    Gpu,
    /// Train on the recorded fights now and show the result.
    Train,
    /// Manual companion for any match. No game access, no live suggestions.
    Companion {
        /// Read and validate the notes file without opening a window or creating files.
        #[arg(long)]
        check: bool,
        /// Render a synthetic companion preview to a new PPM image; do not read personal notes.
        #[arg(long, conflicts_with = "check")]
        preview: Option<PathBuf>,
        /// Choose a tab for a synthetic preview.
        #[arg(long, value_enum, requires = "preview")]
        preview_tab: Option<CompanionTab>,
    },
    /// Look back at your finished matches of every kind, ranked too. Reads the game's own log and saves nothing.
    Review {
        /// Underlords folder, if gloam does not find it.
        #[arg(long)]
        game: Option<PathBuf>,
        /// Show this many matches in detail, the newest last.
        #[arg(long, default_value_t = 1)]
        last: usize,
        /// Open the completed-match report in a readable window.
        #[arg(long)]
        window: bool,
    },
}

fn main() -> Result<()> {
    let args = Args::parse();
    let data = folder(args.data.clone()).ok();
    if let Some(data) = data.clone() {
        keep_crashes(data);
    }
    let window = !args.no_window;
    match args.command {
        None | Some(Command::Run) => report(
            run(args.data, args.gpu, args.port),
            "Cannot start",
            window,
            data.as_deref(),
        ),
        Some(Command::Demo { screenshot, scene }) => report(
            demo(screenshot, scene),
            "Cannot start",
            window,
            data.as_deref(),
        ),
        Some(Command::Install { desktop }) => report(
            install_here(args.data, desktop, window),
            "Not installed",
            window,
            data.as_deref(),
        ),
        Some(Command::Setup { game, remove }) => set_up(game, remove, args.port),
        Some(Command::CheckUpdate) => {
            use gloam_desktop::updates::{Status, channel};
            let status = gloam_desktop::updates::check();
            let message = status.message(channel());
            println!("{message}");
            if window {
                popout::notice("GitHub revision check", &message)?;
            }
            if matches!(status, Status::Unavailable | Status::NoChannel) {
                bail!("{message}");
            }
            Ok(())
        }
        Some(Command::Gpu) => gpus(),
        Some(Command::Train) => train_now(args.data, args.gpu),
        Some(Command::Review {
            game,
            last,
            window: show,
        }) => {
            let result = look_back(game, last, show && window);
            if let Err(error) = &result
                && show
                && window
            {
                let _ = popout::notice("Review unavailable", &explain(error));
            }
            result
        }
        Some(Command::Companion {
            check: true,
            preview: None,
            ..
        }) => companion(args.data, true, None, None),
        Some(Command::Companion {
            check,
            preview,
            preview_tab,
        }) => {
            let show_window = window && preview.is_none();
            let log_data = if preview.is_none() {
                data.as_deref()
            } else {
                None
            };
            report(
                companion(args.data, check, preview, preview_tab),
                "Cannot open companion",
                show_window,
                log_data,
            )
        }
    }
}

/// Without a console nobody reads stderr. Keep the error in a file, and show it in a window.
fn report(result: Result<()>, title: &str, window: bool, data: Option<&Path>) -> Result<()> {
    let Err(error) = result else { return Ok(()) };
    let text = explain(&error);
    eprintln!("Error: {text}");
    if let Some(data) = data {
        let _ = fs::create_dir_all(data);
        let _ = fs::write(
            data.join("last-error.txt"),
            format!("gloam: {title}\n{text}\n"),
        );
    }
    if window {
        // The message window is a second window of this process; if even that cannot open, the file has the error.
        let _ = popout::notice(title, &text);
    }
    Err(error)
}

/// The error as the player should read it: what happened and, for a taken port, what to do.
fn explain(error: &anyhow::Error) -> String {
    let mut text = format!("{error:#}");
    if let Some(gloam_desktop::Error::Port { port, .. }) = error.downcast_ref() {
        let _ = write!(
            text,
            "\n\nMost likely gloam is already open: look for its window in the taskbar, close it, and start gloam again.\n\
             If another program holds port {port}, start gloam with --port <another number> and press Connect Underlords again."
        );
    }
    text
}

/// A panic ends the program at once, and with no console it would end without a trace. Write it down.
fn keep_crashes(data: PathBuf) {
    std::panic::set_hook(Box::new(move |info| {
        let text = format!("gloam {} stopped: {info}\n", env!("CARGO_PKG_VERSION"));
        eprint!("{text}");
        let _ = fs::create_dir_all(&data);
        let _ = fs::write(data.join("crash.txt"), text);
    }));
}

fn install_here(data: Option<PathBuf>, desktop: Option<PathBuf>, window: bool) -> Result<()> {
    let exe = std::env::current_exe().context("cannot tell where gloam.exe is")?;
    let desktop = match desktop {
        Some(desktop) => desktop,
        None => install::desktop()?,
    };
    let done = install::install(&exe, &folder(data)?.join("app"), &desktop)?;
    let text = format!(
        "Installed {}\nShortcut {}\nStart gloam from the shortcut on the desktop.",
        done.exe.display(),
        done.shortcut.display()
    );
    println!("{text}");
    if window {
        popout::notice("Installed", &text)?;
    }
    Ok(())
}

fn folder(chosen: Option<PathBuf>) -> Result<PathBuf> {
    Ok(match chosen {
        Some(folder) => folder,
        None => std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .or_else(|| std::env::home_dir().map(|h| h.join(".local/share")))
            .context("no home folder; name one with --data")?
            .join("gloam"),
    })
}

fn run(data: Option<PathBuf>, gpu: Option<usize>, port: u16) -> Result<()> {
    let folder = folder(data)?;
    let settings = folder.join("window.toml");
    let store = Store::open(folder)?;
    let listener = Listener::bind(port)?;
    let engine = Engine::new(Catalog::shipped()?);
    println!("gloam listens on 127.0.0.1:{port}. Close the window to stop.");
    let shared = Arc::clone(&engine);
    popout::open(
        engine,
        Some(port),
        Some(settings),
        None,
        false,
        move |repaint| {
            let again = Arc::clone(&repaint);
            shared.learn(store, gpu, move || again());
            thread::spawn(move || {
                listener.run(|text| {
                    if shared.receive(text) {
                        repaint();
                    }
                });
            });
        },
    )?;
    Ok(())
}

fn demo(screenshot: Option<PathBuf>, scene: Option<DemoScene>) -> Result<()> {
    let engine = Engine::new(Catalog::shipped()?);
    if screenshot.is_some() {
        let payload = match scene.unwrap_or(DemoScene::Shop) {
            DemoScene::Shop | DemoScene::Startup => sample::shop(),
            DemoScene::Underlord => sample::underlord(),
            DemoScene::Fight => sample::fight(),
            DemoScene::AfterFight => sample::after_fight(),
        };
        engine.take(&payload);
        popout::open(
            engine,
            None,
            None,
            screenshot,
            matches!(scene, Some(DemoScene::Startup)),
            |_| {},
        )?;
        return Ok(());
    }
    let shared = Arc::clone(&engine);
    popout::open(engine, None, None, None, false, move |repaint| {
        thread::spawn(move || {
            loop {
                for (payload, seconds) in [
                    (sample::shop(), 20),
                    (sample::underlord(), 10),
                    (sample::fight(), 8),
                    (sample::after_fight(), 12),
                ] {
                    shared.take(&payload);
                    repaint();
                    thread::sleep(Duration::from_secs(seconds));
                }
            }
        });
    })?;
    Ok(())
}

fn companion(
    data: Option<PathBuf>,
    check: bool,
    preview: Option<PathBuf>,
    preview_tab: Option<CompanionTab>,
) -> Result<()> {
    if let Some(path) = preview {
        window::preview(path, preview_tab.unwrap_or(CompanionTab::Prepare).into())?;
        return Ok(());
    }
    let folder = folder(data)?;
    let path = folder.join(FILE_NAME);
    let book = Book::load(&path)?;
    if check {
        println!(
            "Companion ready: {} notes characters, {} checklist items, {} links. Gloam is not reading the game and opens no port.",
            book.notes.chars().count(),
            book.checklist.len(),
            book.references.len()
        );
        return Ok(());
    }
    fs::create_dir_all(folder)?;
    window::open(book, path)?;
    Ok(())
}

fn game_folder(chosen: Option<PathBuf>) -> Result<PathBuf> {
    Ok(match chosen {
        Some(game) => game,
        None => match setup::find().as_slice() {
            [one] => one.clone(),
            [] => bail!("Underlords not found; name its folder with --game"),
            many => bail!(
                "several Underlords folders found; choose one with --game:\n{}",
                many.iter()
                    .map(|g| format!("  {}", g.display()))
                    .collect::<Vec<_>>()
                    .join("\n")
            ),
        },
    })
}

fn look_back(game: Option<PathBuf>, last: usize, window: bool) -> Result<()> {
    let mut report = String::new();
    let folder = game_folder(game)?.join("game/dac");
    let catalog = Catalog::shipped()?;
    let mut records = Vec::new();
    let mut logs = 0;
    // The game keeps older logs with a number, the highest is the oldest.
    for name in [
        "console.log.3",
        "console.log.2",
        "console.log.1",
        "console.log",
    ] {
        match std::fs::read(folder.join(name)) {
            Ok(text) => {
                logs += 1;
                records.extend(review::read(&String::from_utf8_lossy(&text)));
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e).with_context(|| format!("cannot read {name}")),
        }
    }
    if logs == 0 {
        bail!("no console.log in {}", folder.display());
    }
    let Some(sum) = review::sum_up(&records, &catalog) else {
        let message = "No complete supported post-match record in the log yet.";
        println!("{message}");
        if window {
            popout::review_notice("Finished-match review", message)?;
        }
        return Ok(());
    };
    for record in &records[records.len().saturating_sub(last)..] {
        show(record, &catalog, &mut report);
    }
    let level_score = sum.rating.map_or_else(
        || "logged level score unavailable".into(),
        |change| format!("logged level-score change {change:+}"),
    );
    let _ = writeln!(
        report,
        "All {} matches in the log: average place {:.1}, first four {} times, {level_score} (MMR unavailable)",
        sum.matches, sum.place, sum.top
    );
    let _ = writeln!(report, "Fights won, by fight number:");
    for (n, won, all) in &sum.fights {
        let _ = writeln!(report, "  {n:>2}  {won} of {all}");
    }
    if !sum.heroes.is_empty() {
        let _ = writeln!(
            report,
            "Heroes in your last line-up, average place (few matches, so only a hint):"
        );
        for (id, matches, place) in &sum.heroes {
            let _ = writeln!(
                report,
                "  {:<20} {place:.1} in {matches} matches",
                catalog.hero(*id)
            );
        }
    }
    print!("{report}");
    if window {
        popout::review_notice("Finished-match review", &report)?;
    }
    Ok(())
}

fn show(record: &Record, catalog: &Catalog, report: &mut String) {
    let (won, lost) = record.score();
    let rating = record
        .rating
        .map(|(before, after)| {
            format!(
                ", logged level score {before} to {after} ({:+})",
                after - before
            )
        })
        .unwrap_or_default();
    let _ = writeln!(
        report,
        "{}  {} {}: place {}, fights {won}-{lost}{rating}",
        record.when, record.kind, record.mode, record.place
    );
    let _ = writeln!(
        report,
        "  fight  result  HP  level  gold left  on heroes  on rerolls"
    );
    for (n, round) in record.fights() {
        let _ = writeln!(
            report,
            "  {n:>5}  {:<6}  {:>2}  {:>5}  {:>9}  {:>9}  {:>10}",
            if round.outcome() == Fought::Won {
                "won"
            } else {
                "lost"
            },
            round.health,
            round.level,
            round.gold,
            round.heroes_gold,
            round.reroll_gold
        );
    }
    if let Some(round) = record.rounds.last() {
        let heroes: Vec<_> = round
            .units
            .iter()
            .filter(|(id, _)| catalog.heroes.contains_key(id))
            .map(|(id, rank)| format!("{} {rank}-star", catalog.hero(*id)))
            .collect();
        if heroes.is_empty() {
            let _ = writeln!(report, "  Last line-up unavailable in this record.");
        } else {
            let _ = writeln!(report, "  Last line-up: {}", heroes.join(", "));
        }
    }
    for remark in record.remarks() {
        let _ = writeln!(report, "  - {remark}");
    }
    let _ = writeln!(report);
}

fn set_up(game: Option<PathBuf>, remove: bool, port: u16) -> Result<()> {
    let game = game_folder(game)?;
    if remove {
        match setup::remove(&game)? {
            Some(path) => println!("Removed {}", path.display()),
            None => println!("Nothing to remove in {}", game.display()),
        }
        return Ok(());
    }
    let path = setup::install(&game, port)?;
    println!("Added {}", path.display());
    println!("Restart Underlords, then run `gloam` and start a match against bots.");
    println!("If the window keeps waiting, add the Steam launch option -gamestateintegration.");
    Ok(())
}

fn gpus() -> Result<()> {
    let (cards, best) = survey();
    for (i, found) in cards.iter().enumerate() {
        let mark = if best == Some(i) { '*' } else { ' ' };
        let time = match &found.time {
            Ok(time) => format!("{:.2} ms", time.as_secs_f64() * 1000.0),
            Err(e) => format!("not usable: {e}"),
        };
        let card = &found.card;
        println!(
            "{mark} {i}  {} ({:?}, {})  {time}",
            card.name, card.kind, card.api
        );
    }
    if best.is_none() {
        bail!("no hardware GPU found");
    }
    Ok(())
}

fn train_now(data: Option<PathBuf>, gpu: Option<usize>) -> Result<()> {
    let store = Store::open(folder(data)?)?;
    let gpu = Gpu::open(gpu)?;
    println!("Training on {}", gpu.card().name);
    let saved = store.matches(MOST, None)?;
    if saved.damaged > 0 {
        println!("{} damaged lines skipped", saved.damaged);
    }
    match train(&gpu, &Catalog::shipped()?, &saved.matches)? {
        Outcome::TooFew { matches } => {
            println!("{matches} matches recorded; training starts at {NEEDED}.");
        }
        Outcome::NoBetter { right, simple } => {
            store.save(None)?;
            println!(
                "Not used, not clearly better: right in {:.1}% of unseen fights, the price rule in {:.1}%.",
                right * 100.0,
                simple * 100.0
            );
        }
        Outcome::Better(model) => {
            store.save(Some(&model))?;
            println!(
                "Saved: right in {:.1}% of unseen fights, the price rule in {:.1}% ({} matches, {} fights).",
                model.right * 100.0,
                model.simple * 100.0,
                model.matches,
                model.fights
            );
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_taken_port_comes_with_what_to_do() {
        let taken = gloam_desktop::Error::Port {
            port: 3737,
            reason: "in use".into(),
        };
        let text = explain(&anyhow::Error::new(taken));
        assert!(text.contains("already open"), "{text}");
        assert!(text.contains("--port"), "{text}");
        assert!(text.contains("3737"), "{text}");
        let other = explain(&anyhow::anyhow!("no home folder"));
        assert_eq!(other, "no home folder");
    }

    #[test]
    fn a_failure_is_kept_in_a_file_without_a_window() {
        let data = tempfile::tempdir().unwrap();
        let result = report(
            Err(anyhow::anyhow!("boom")),
            "Cannot start",
            false,
            Some(data.path()),
        );
        assert!(result.is_err());
        let kept = fs::read_to_string(data.path().join("last-error.txt")).unwrap();
        assert_eq!(kept, "gloam: Cannot start\nboom\n");
        assert!(report(Ok(()), "t", false, None).is_ok());
    }
}
