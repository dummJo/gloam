// Copyright (c) 2026 dummJo / DummVinci. MIT licensed, see LICENSE and NOTICE.
//! Command line of gloam. Without a command it opens the window.

use std::path::PathBuf;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use anyhow::{Context as _, Result, bail};
use clap::{Parser, Subcommand};
use gloam_core::catalog::Catalog;
use gloam_core::review::{self, Outcome as Fought, Record};
use gloam_core::sample;
use gloam_desktop::engine::Engine;
use gloam_desktop::listen::{Listener, PORT};
use gloam_desktop::{popout, setup};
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
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Open the window and wait for the game (the default).
    Run,
    /// Show the window with a made-up match. Records nothing.
    Demo,
    /// Make Underlords send its state to gloam: adds one file to its cfg folder.
    Setup {
        /// Underlords folder, if gloam does not find it.
        #[arg(long)]
        game: Option<PathBuf>,
        /// Remove the file again.
        #[arg(long)]
        remove: bool,
    },
    /// List the GPUs, their speed, and the one gloam uses.
    Gpu,
    /// Train on the recorded fights now and show the result.
    Train,
    /// Look back at your finished matches of every kind, ranked too. Reads the game's own log and saves nothing.
    Review {
        /// Underlords folder, if gloam does not find it.
        #[arg(long)]
        game: Option<PathBuf>,
        /// Show this many matches in detail, the newest last.
        #[arg(long, default_value_t = 1)]
        last: usize,
    },
}

fn main() -> Result<()> {
    let args = Args::parse();
    match args.command {
        None => run(args.data, args.gpu, args.port).inspect_err(|e| {
            // Opened with a double click, the console would close before anyone can read this.
            eprintln!("Error: {e:#}\nPress Enter to close.");
            let _ = std::io::stdin().read_line(&mut String::new());
        }),
        Some(Command::Run) => run(args.data, args.gpu, args.port),
        Some(Command::Demo) => demo(),
        Some(Command::Setup { game, remove }) => set_up(game, remove, args.port),
        Some(Command::Gpu) => gpus(),
        Some(Command::Train) => train_now(args.data, args.gpu),
        Some(Command::Review { game, last }) => look_back(game, last),
    }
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
    popout::open(engine, Some(port), Some(settings), move |repaint| {
        let again = Arc::clone(&repaint);
        shared.learn(store, gpu, move || again());
        thread::spawn(move || {
            listener.run(|text| {
                if shared.receive(text) {
                    repaint();
                }
            });
        });
    })?;
    Ok(())
}

fn demo() -> Result<()> {
    let engine = Engine::new(Catalog::shipped()?);
    let shared = Arc::clone(&engine);
    popout::open(engine, None, None, move |repaint| {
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

fn look_back(game: Option<PathBuf>, last: usize) -> Result<()> {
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
        println!("No finished match in the log yet.");
        return Ok(());
    };
    for record in &records[records.len().saturating_sub(last)..] {
        show(record, &catalog);
    }
    println!(
        "All {} matches in the log: average place {:.1}, first four {} times, rating {:+}",
        sum.matches, sum.place, sum.top, sum.rating
    );
    println!("Fights won, by fight number:");
    for (n, won, all) in &sum.fights {
        println!("  {n:>2}  {won} of {all}");
    }
    if !sum.heroes.is_empty() {
        println!("Heroes in your last line-up, average place (few matches, so only a hint):");
        for (id, matches, place) in &sum.heroes {
            println!(
                "  {:<20} {place:.1} in {matches} matches",
                catalog.hero(*id)
            );
        }
    }
    Ok(())
}

fn show(record: &Record, catalog: &Catalog) {
    let (won, lost) = record.score();
    let rating = record
        .rating
        .map(|(before, after)| format!(", rating {before} to {after} ({:+})", after - before))
        .unwrap_or_default();
    println!(
        "{}  {} {}: place {}, fights {won}-{lost}{rating}",
        record.when, record.kind, record.mode, record.place
    );
    println!("  fight  result  HP  level  gold left  on heroes  on rerolls");
    for (n, round) in record.fights() {
        println!(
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
        println!("  Last line-up: {}", heroes.join(", "));
    }
    for remark in record.remarks() {
        println!("  - {remark}");
    }
    println!();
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
