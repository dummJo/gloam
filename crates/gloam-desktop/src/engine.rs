// Copyright (c) 2026 dummJo / DummVinci. MIT licensed, see LICENSE and NOTICE.
//! Connects the listener, the coach and the training. The window only reads from here.

use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use gloam_core::advise::Strategy;
use gloam_core::catalog::Catalog;
use gloam_core::coach::{Coach, View};
use gloam_core::feed::{Block, Payload};
use gloam_core::state::Fight;
use gloam_learn::gpu::Gpu;
use gloam_learn::store::Store;
use gloam_learn::train::{MOST, NEEDED, Outcome, train};

/// What the training hears from the match.
enum Lesson {
    /// Fights to save for this match.
    Fights(u128, Vec<Fight>),
    /// The match is over: time to learn from it.
    End,
}

/// Where the fights of the current match go.
#[derive(Debug, Default)]
struct Class {
    /// Number of the match, once it has a recorded fight.
    number: Option<u128>,
    /// Fights were sent since the last end.
    open: bool,
    sender: Option<Sender<Lesson>>,
}

/// What is wrong, each kept until the same thing works again.
#[derive(Debug, Default)]
struct Problems {
    message: Option<String>,
    saving: Option<String>,
    settings: Option<String>,
}

/// Shared state of the program.
#[derive(Debug)]
pub struct Engine {
    coach: Mutex<Coach>,
    last_state: Mutex<Option<Instant>>,
    learning: Mutex<String>,
    problems: Mutex<Problems>,
    class: Mutex<Class>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    // A thread that failed leaves whole values behind; there is nothing half-written to protect.
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Engine {
    /// Start without training and without records.
    #[must_use]
    pub fn new(catalog: Catalog) -> Arc<Self> {
        Arc::new(Self {
            coach: Mutex::new(Coach::new(catalog)),
            last_state: Mutex::default(),
            learning: Mutex::new("Training is off".into()),
            problems: Mutex::default(),
            class: Mutex::default(),
        })
    }

    /// Record fights in `store` and train on them in the background, now and after every match.
    ///
    /// `ready` runs whenever there is something new to show.
    pub fn learn(
        self: &Arc<Self>,
        store: Store,
        gpu: Option<usize>,
        ready: impl Fn() + Send + 'static,
    ) {
        let (sender, lessons) = channel();
        lock(&self.class).sender = Some(sender);
        *lock(&self.learning) = "Training: starting the GPU".into();
        let engine = Arc::clone(self);
        thread::spawn(move || engine.study(&store, gpu, &lessons, &ready));
    }

    fn study(
        &self,
        store: &Store,
        gpu: Option<usize>,
        lessons: &Receiver<Lesson>,
        ready: &dyn Fn(),
    ) {
        match store.model() {
            Ok(model) => self.coach().learn(model),
            Err(e) => self.note(format!("Cannot read the old model: {e}")),
        }
        let mut card = None;
        let catalog = self.coach().catalog().clone();
        let (mut running, mut learn) = (None, true);
        loop {
            // The match being played would only teach half of itself, and training costs GPU time during the fights.
            if std::mem::take(&mut learn) {
                // After a failure the card is opened again: its driver may have been restarted.
                let opened = card.take().map_or_else(|| Gpu::open(gpu), Ok);
                self.note(match opened {
                    Ok(open) => match self.retrain(store, &open, &catalog, running) {
                        Ok(text) => {
                            card = Some(open);
                            text
                        }
                        Err(e) => format!("Training failed: {e}"),
                    },
                    Err(e) => format!("Training is off: {e}"),
                });
            }
            ready();
            // Sleep until something happens; take everything that came in meanwhile.
            let Ok(first) = lessons.recv() else { return };
            for lesson in std::iter::once(first).chain(lessons.try_iter()) {
                match lesson {
                    Lesson::Fights(number, fights) => {
                        running = Some(number);
                        let saved = store.add(number, &fights);
                        lock(&self.problems).saving =
                            saved.err().map(|e| format!("Cannot save the match: {e}"));
                    }
                    Lesson::End => (running, learn) = (None, true),
                }
            }
        }
    }

    fn retrain(
        &self,
        store: &Store,
        gpu: &Gpu,
        catalog: &Catalog,
        running: Option<u128>,
    ) -> Result<String, gloam_learn::Error> {
        let saved = store.matches(MOST, running)?;
        let outcome = train(gpu, catalog, &saved.matches)?;
        let card = &gpu.card().name;
        let text = match outcome {
            Outcome::TooFew { matches } => {
                format!("Training: {matches} of {NEEDED} matches saved ({card})")
            }
            Outcome::NoBetter { right, simple } => {
                store.save(None)?;
                self.coach().learn(None);
                format!(
                    "Training: not clearly better than a price guess yet ({:.0}% vs {:.0}%), so not used",
                    right * 100.0,
                    simple * 100.0
                )
            }
            Outcome::Better(model) => {
                store.save(Some(&model))?;
                let text = format!(
                    "Training: {} matches, right {:.0}% (price guess {:.0}%), {card}",
                    model.matches,
                    model.right * 100.0,
                    model.simple * 100.0
                );
                self.coach().learn(Some(model));
                text
            }
        };
        Ok(match saved.damaged {
            0 => text,
            n => format!("{text}. {n} damaged lines skipped"),
        })
    }

    /// Show a problem with the settings at the bottom of the window, or that there is none any more.
    pub fn settings(&self, problem: Option<String>) {
        lock(&self.problems).settings = problem;
    }

    fn note(&self, text: String) {
        *lock(&self.learning) = text;
    }

    /// The coach.
    pub fn coach(&self) -> MutexGuard<'_, Coach> {
        lock(&self.coach)
    }

    /// State of the training in one line.
    #[must_use]
    pub fn learning(&self) -> String {
        lock(&self.learning).clone()
    }

    /// What is wrong, if anything.
    #[must_use]
    pub fn problem(&self) -> Option<String> {
        let now = lock(&self.problems);
        let all: Vec<_> = [&now.message, &now.saving, &now.settings]
            .into_iter()
            .filter_map(|p| p.as_deref())
            .collect();
        (!all.is_empty()).then(|| all.join("\n"))
    }

    /// Keep advice off the screen when the game stops updating or a message is damaged.
    #[must_use]
    pub fn live_view(&self) -> Arc<View> {
        self.live_snapshot().0
    }

    /// One coherent view of the live advice and strategy.
    #[must_use]
    pub fn live_snapshot(&self) -> (Arc<View>, Strategy) {
        let coach = self.coach();
        let view = coach.view();
        let strategy = coach.strategy();
        let stale = lock(&self.last_state).is_none_or(|at| at.elapsed() >= Duration::from_secs(25));
        let damaged = lock(&self.problems).message.is_some();
        if matches!(*view, View::Playing { .. }) && (stale || damaged) {
            return (Arc::new(View::Quiet {
                title: "Live feed paused".into(),
                text: "Waiting for fresh match data. Old advice is hidden until the players are verified again.".into(),
                silent: false,
            }), strategy);
        }
        (view, strategy)
    }

    /// Take in a message as the game sent it, or the answer to one that was refused. Returns whether the window has
    /// something new to show.
    pub fn receive(&self, message: Result<&[u8], &str>) -> bool {
        let before = (self.live_view(), self.problem());
        let payload = message
            .map_err(|status| format!("A message of the game was refused: {status}"))
            .and_then(|text| Payload::parse(text).map_err(|e| e.to_string()));
        {
            let mut coach = self.coach();
            match payload {
                Ok(payload) => {
                    let has_state = payload.block.iter().flat_map(|b| &b.data).any(|e| {
                        e.public_player_state.is_some() || e.private_player_state.is_some()
                    });
                    let has_public = payload
                        .block
                        .iter()
                        .flat_map(|b| &b.data)
                        .any(|e| e.public_player_state.is_some());
                    if has_state {
                        let now = Instant::now();
                        let after_gap = lock(&self.last_state).is_some_and(|at| {
                            now.saturating_duration_since(at) >= Duration::from_secs(25)
                        });
                        let damaged = lock(&self.problems).message.is_some();
                        if after_gap || damaged {
                            // Preserve human evidence even before a reconnect discards the old roster.
                            coach.quarantine(&payload);
                            coach.discard_live_state();
                        }
                        self.take_locked(&mut coach, &payload);
                        if has_public {
                            *lock(&self.last_state) = Some(now);
                        }
                        lock(&self.problems).message = None;
                    }
                }
                Err(e) => lock(&self.problems).message = Some(e),
            }
        }
        before != (self.live_view(), self.problem())
    }

    /// Take in a message.
    pub fn take(&self, payload: &Payload) {
        // Held until the end, so that the window never shows the state between two blocks.
        self.take_locked(&mut self.coach(), payload);
    }

    fn take_locked(&self, coach: &mut Coach, payload: &Payload) {
        if coach.quarantine(payload) {
            lock(&self.class).end();
            return;
        }
        for block in payload.block.iter().filter(|b| !b.data.is_empty()) {
            self.step(coach, block);
        }
    }

    fn step(&self, coach: &mut Coach, block: &Block) {
        let (new_match, fights) = coach.step(block);
        let mut class = lock(&self.class);
        // The sender fails only while the program is closing.
        if new_match {
            class.end();
            class.number = None;
        }
        if !fights.is_empty() {
            let number = *class.number.get_or_insert_with(|| {
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map_or(0, |d| d.as_millis())
            });
            class.open = true;
            if let Some(sender) = &class.sender {
                let _ = sender.send(Lesson::Fights(number, fights));
            }
        }
        // Fights that go on after the player is out are learned right away too, not during the next match.
        if coach.finished() {
            class.end();
        }
    }
}

impl Class {
    fn end(&mut self) {
        if std::mem::take(&mut self.open)
            && let Some(sender) = &self.sender
        {
            let _ = sender.send(Lesson::End);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gloam_core::sample;

    #[test]
    fn messages_become_cards_and_finished_fights_are_recorded() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path().to_owned()).unwrap();
        let engine = Engine::new(Catalog::shipped().unwrap());
        let (sender, ready) = channel();
        engine.learn(store.clone(), None, move || {
            let _ = sender.send(());
        });
        ready.recv().unwrap();
        for payload in [sample::shop(), sample::fight(), sample::after_fight()] {
            let text = serde_json::to_vec(&payload).unwrap();
            assert!(engine.receive(Ok(&text)));
            // The same again changes nothing.
            assert!(!engine.receive(Ok(&text)));
        }
        ready.recv().unwrap();
        let matches = store.matches(9, None).unwrap().matches;
        assert_eq!((matches.len(), matches[0].len()), (1, 8));
        assert!(matches!(*engine.coach().view(), View::Playing { .. }));
        assert!(engine.receive(Ok(b"nonsense")));
        assert!(engine.problem().is_some());
        assert!(engine.receive(Err("411 Length Required")));
        assert!(engine.problem().unwrap().contains("411"));
        engine.receive(Ok(&serde_json::to_vec(&sample::after_fight()).unwrap()));
        assert_eq!(engine.problem(), None);
    }

    #[test]
    fn stale_or_bad_feed_hides_tips_until_a_new_roster() {
        let engine = Engine::new(Catalog::shipped().unwrap());
        let text = serde_json::to_vec(&sample::shop()).unwrap();
        engine.receive(Ok(&text));
        assert!(matches!(*engine.live_view(), View::Playing { .. }));
        *lock(&engine.last_state) = Instant::now().checked_sub(Duration::from_secs(26));
        assert!(matches!(*engine.live_view(), View::Quiet { .. }));
        engine.receive(Ok(b"{}"));
        assert!(matches!(*engine.live_view(), View::Quiet { .. }));
        let mut private_only = sample::shop();
        private_only.block[0]
            .data
            .retain(|e| e.private_player_state.is_some());
        engine.receive(Ok(&serde_json::to_vec(&private_only).unwrap()));
        assert!(matches!(*engine.live_view(), View::Quiet { .. }));
        let mut partial = sample::shop();
        partial.block[0].data.truncate(1);
        engine.receive(Ok(&serde_json::to_vec(&partial).unwrap()));
        assert!(matches!(*engine.live_view(), View::Quiet { .. }));
        engine.receive(Ok(&text));
        assert!(matches!(*engine.live_view(), View::Playing { .. }));
        engine.receive(Ok(b"broken"));
        assert!(matches!(*engine.live_view(), View::Quiet { .. }));
    }

    #[test]
    fn live_snapshot_and_concurrent_receive_keep_quarantine() {
        let engine = Engine::new(Catalog::shipped().unwrap());
        let text = serde_json::to_vec(&sample::shop()).unwrap();
        engine.receive(Ok(&text));
        let mut mixed = sample::shop();
        for entry in &mut mixed.block[0].data {
            if let Some(p) = &mut entry.public_player_state
                && p.player_slot == 6
            {
                p.is_human_player = Some(true);
            }
        }
        let human = serde_json::to_vec(&mixed).unwrap();
        thread::scope(|scope| {
            scope.spawn(|| engine.receive(Ok(&human)));
            scope.spawn(|| engine.receive(Ok(&text)));
        });
        assert!(matches!(*engine.live_view(), View::Quiet { .. }));
        engine.receive(Ok(&text));
        assert!(matches!(*engine.live_view(), View::Quiet { .. }));
    }

    #[test]
    fn a_match_that_cannot_be_saved_stays_visible() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path().join("data")).unwrap();
        let engine = Engine::new(Catalog::shipped().unwrap());
        let (sender, ready) = channel();
        engine.learn(store, None, move || {
            let _ = sender.send(());
        });
        ready.recv().unwrap();
        std::fs::remove_dir_all(dir.path().join("data")).unwrap();
        for payload in [sample::shop(), sample::fight(), sample::after_fight()] {
            engine.receive(Ok(&serde_json::to_vec(&payload).unwrap()));
        }
        ready.recv().unwrap();
        engine.receive(Ok(&serde_json::to_vec(&sample::after_fight()).unwrap()));
        assert!(engine.problem().unwrap().contains("Cannot save the match"));
        // Settings are another matter.
        engine.settings(Some("odd".into()));
        engine.settings(None);
        assert!(engine.problem().is_some());
    }

    #[test]
    fn training_waits_for_the_end_of_the_match() {
        let engine = Engine::new(Catalog::shipped().unwrap());
        let (sender, lessons) = channel();
        lock(&engine.class).sender = Some(sender);
        let heard = || -> String {
            let name = |l| match l {
                Lesson::Fights(..) => 'f',
                Lesson::End => 'e',
            };
            lessons.try_iter().map(name).collect()
        };
        for payload in [sample::shop(), sample::fight(), sample::after_fight()] {
            engine.take(&payload);
        }
        assert_eq!(heard(), "f");
        let mut out = sample::after_fight();
        if let Some(p) = &mut out.block[0].data[0].public_player_state {
            p.final_place = 3;
        }
        engine.take(&out);
        engine.take(&out);
        assert_eq!(heard(), "e");
        // The bots go on without the player.
        for (fighting, won) in [(2, 0), (0, 1)] {
            for entry in &mut out.block[0].data {
                if let Some(p) = &mut entry.public_player_state
                    && p.player_slot > 2
                {
                    p.combat_type = fighting;
                    p.wins += won * (p.player_slot % 2);
                    p.losses += won * (1 - p.player_slot % 2);
                }
            }
            engine.take(&out);
        }
        assert_eq!(heard(), "fe");
        // The next match: nothing new to learn from the old one.
        let mut next = sample::shop();
        for entry in &mut next.block[0].data {
            if let Some(p) = &mut entry.public_player_state {
                (p.wins, p.losses, p.sequence_number) = (0, 0, 40);
            }
        }
        engine.take(&next);
        assert_eq!(heard(), "");
        assert_eq!(lock(&engine.class).number, None);
    }
}
