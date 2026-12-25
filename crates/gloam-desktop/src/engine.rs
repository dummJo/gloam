// Copyright (c) 2026 dummJo / DummVinci. All rights reserved. See LICENSE and NOTICE.
//! Connects the listener, the coach and the training. The window only reads from here.

use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

use gloam_core::catalog::Catalog;
use gloam_core::coach::Coach;
use gloam_core::feed::Payload;
use gloam_core::state::Fight;
use gloam_learn::gpu::Gpu;
use gloam_learn::store::Store;
use gloam_learn::train::{MOST, NEEDED, Outcome, train};

/// Fights of one match.
type Lesson = (u128, Vec<Fight>);

/// Shared state of the program.
#[derive(Debug)]
pub struct Engine {
    coach: Mutex<Coach>,
    learning: Mutex<String>,
    problem: Mutex<Option<String>>,
    /// Number of the current match, once it has a recorded fight, and where to send its fights.
    lessons: Mutex<(Option<u128>, Option<Sender<Lesson>>)>,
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
            learning: Mutex::new("Latihan mati".into()),
            problem: Mutex::new(None),
            lessons: Mutex::new((None, None)),
        })
    }

    /// Record fights in `store` and train on them in the background, now and after every round.
    ///
    /// `ready` runs whenever there is something new to show.
    pub fn learn(
        self: &Arc<Self>,
        store: Store,
        gpu: Option<usize>,
        ready: impl Fn() + Send + 'static,
    ) {
        let (sender, lessons) = channel();
        lock(&self.lessons).1 = Some(sender);
        *lock(&self.learning) = "Latihan: menyiapkan GPU".into();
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
            Err(e) => self.note(format!("Model lama tidak terbaca: {e}")),
        }
        let gpu = Gpu::open(gpu);
        let catalog = self.coach().catalog().clone();
        loop {
            let text = match &gpu {
                Ok(gpu) => self
                    .retrain(store, gpu, &catalog)
                    .unwrap_or_else(|e| format!("Latihan gagal: {e}")),
                Err(e) => format!("Latihan mati: {e}"),
            };
            self.note(text);
            ready();
            // Sleep until a round ends; take everything that came in meanwhile.
            let Ok(first) = lessons.recv() else { return };
            for (number, fights) in std::iter::once(first).chain(lessons.try_iter()) {
                if let Err(e) = store.add(number, &fights) {
                    *lock(&self.problem) = Some(format!("Rekaman tidak tersimpan: {e}"));
                }
            }
        }
    }

    fn retrain(
        &self,
        store: &Store,
        gpu: &Gpu,
        catalog: &Catalog,
    ) -> Result<String, gloam_learn::Error> {
        let outcome = train(gpu, catalog, &store.matches(MOST)?)?;
        let card = &gpu.card().name;
        Ok(match outcome {
            Outcome::TooFew { matches } => {
                format!("Latihan: {matches} dari {NEEDED} match terkumpul ({card})")
            }
            Outcome::NoBetter { right, simple } => {
                store.save(None)?;
                self.coach().learn(None);
                format!(
                    "Latihan: belum lebih baik dari tebakan harga ({:.0}% banding {:.0}%), jadi belum dipakai",
                    right * 100.0,
                    simple * 100.0
                )
            }
            Outcome::Better(model) => {
                store.save(Some(&model))?;
                let text = format!(
                    "Latihan: {} match, benar {:.0}% (tebakan harga {:.0}%), {card}",
                    model.matches,
                    model.right * 100.0,
                    model.simple * 100.0
                );
                self.coach().learn(Some(model));
                text
            }
        })
    }

    /// Show a problem at the bottom of the window.
    pub fn report(&self, problem: String) {
        *lock(&self.problem) = Some(problem);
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
        lock(&self.problem).clone()
    }

    /// Take in a message as the game sent it.
    pub fn receive(&self, text: &[u8]) {
        match Payload::parse(text) {
            Ok(payload) => {
                *lock(&self.problem) = None;
                self.take(&payload);
            }
            Err(e) => *lock(&self.problem) = Some(e.to_string()),
        }
    }

    /// Take in a message.
    pub fn take(&self, payload: &Payload) {
        let (new_match, fights) = self.coach().update(payload);
        let mut lessons = lock(&self.lessons);
        if new_match {
            lessons.0 = None;
        }
        if fights.is_empty() {
            return;
        }
        let number = *lessons.0.get_or_insert_with(|| {
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_millis())
        });
        if let Some(sender) = &lessons.1 {
            // Fails only while the program is closing.
            let _ = sender.send((number, fights));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gloam_core::coach::View;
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
            engine.receive(&serde_json::to_vec(&payload).unwrap());
        }
        ready.recv().unwrap();
        let matches = store.matches(9).unwrap();
        assert_eq!((matches.len(), matches[0].len()), (1, 8));
        assert!(matches!(engine.coach().view(), View::Playing { .. }));
        engine.receive(b"nonsense");
        assert!(engine.problem().is_some());
    }
}
