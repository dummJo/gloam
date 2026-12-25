// Copyright (c) 2026 dummJo / DummVinci. All rights reserved. See LICENSE and NOTICE.
//! Training: logistic regression whose matrix products run on the GPU.
//!
//! A new model is only handed out if it predicts matches it has never seen clearly better than "the more expensive board
//! wins". One lucky fight is not enough.

use gloam_core::catalog::Catalog;
use gloam_core::predict::{Model, features};
use gloam_core::state::{Fight, Lineup};

use crate::Error;
use crate::gpu::Gpu;

/// Matches needed before training makes sense: some to learn from and at least one to check with.
pub const NEEDED: usize = 4;
/// Matches kept for training; older ones say less about how the player plays now.
pub const MOST: usize = 200;

const STEPS: usize = 300;
const RATE: f32 = 0.5;
const MOMENTUM: f32 = 0.9;
/// Pull towards zero, so that heroes seen once do not get large weights.
/// It is divided by the number of fights, so it fades when there is more to learn from.
const DECAY: f32 = 5.0;
/// Parts the matches are split into; each one is checked with a model that learned from the others.
const PARTS: usize = 4;
/// Lead over the simple rule in standard errors, below which it may be luck: roughly one time in twenty per training.
/// The error is counted per match, because the same boards meet again and again within one.
const LEAD: f32 = 1.65;

/// Result of a training run.
#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    /// Not enough matches yet.
    TooFew {
        /// Matches recorded.
        matches: usize,
    },
    /// The trained model was not clearly better than the simple rule and is not used.
    NoBetter {
        /// Share of right answers on unseen matches.
        right: f32,
        /// The same for the simple rule.
        simple: f32,
    },
    /// A model worth using.
    Better(Model),
}

/// Train on finished matches, oldest first.
///
/// # Errors
///
/// Returns [`Error::Gpu`] when the GPU fails.
pub fn train(gpu: &Gpu, catalog: &Catalog, matches: &[Vec<Fight>]) -> Result<Outcome, Error> {
    let matches: Vec<_> = matches
        .iter()
        .map(|m| once(m))
        .filter(|m| !m.is_empty())
        .collect();
    if matches.len() < NEEDED {
        return Ok(Outcome::TooFew {
            matches: matches.len(),
        });
    }
    let mut model = Model {
        build: catalog.build.clone(),
        weights: Vec::new(),
        matches: matches.len(),
        fights: matches.iter().map(Vec::len).sum(),
        right: 0.0,
        simple: 0.0,
    };
    let mut leads = Vec::with_capacity(matches.len());
    for part in 0..PARTS {
        let learn: Vec<_> = matches
            .iter()
            .enumerate()
            .filter(|(i, _)| i % PARTS != part)
            .flat_map(|(_, m)| m.iter().copied())
            .collect();
        model.weights = fit(gpu, catalog, &learn)?;
        for held in matches.iter().skip(part).step_by(PARTS) {
            let (mut right, mut simple) = (0.0, 0.0);
            for f in held {
                let chance = model.chance(catalog, &f.ours, &f.theirs);
                let price = worth(catalog, &f.ours) - worth(catalog, &f.theirs);
                right += score(chance - 0.5, f.won);
                simple += score(price, f.won);
            }
            model.right += right;
            model.simple += simple;
            leads.push(right - simple);
        }
    }
    model.right = share(model.right, model.fights);
    model.simple = share(model.simple, model.fights);
    let lead: f32 = leads.iter().sum();
    let error = leads.iter().map(|d| d * d).sum::<f32>().sqrt();
    if lead <= LEAD * error {
        return Ok(Outcome::NoBetter {
            right: model.right,
            simple: model.simple,
        });
    }
    let all: Vec<_> = matches.iter().flatten().copied().collect();
    model.weights = fit(gpu, catalog, &all)?;
    Ok(Outcome::Better(model))
}

/// The fights of a match without second reports: the game tells every fight from both sides.
fn once(fights: &[Fight]) -> Vec<&Fight> {
    let mut kept: Vec<(&Fight, bool)> = Vec::with_capacity(fights.len());
    for fight in fights {
        let twin = kept.iter_mut().find(|(k, paired)| {
            !paired && k.won != fight.won && k.ours == fight.theirs && k.theirs == fight.ours
        });
        match twin {
            Some((_, paired)) => *paired = true,
            None => kept.push((fight, false)),
        }
    }
    kept.into_iter().map(|(fight, _)| fight).collect()
}

/// One for a right answer, a half for "cannot tell".
fn score(lead: f32, won: bool) -> f32 {
    if lead.abs() < 1e-6 {
        0.5
    } else {
        f32::from(u8::from((lead > 0.0) == won))
    }
}

#[allow(clippy::cast_precision_loss, reason = "far below 2^24 fights")]
fn share(right: f32, of: usize) -> f32 {
    right / of.max(1) as f32
}

#[allow(
    clippy::cast_precision_loss,
    reason = "a board costs a few hundred gold"
)]
fn worth(catalog: &Catalog, side: &Lineup) -> f32 {
    side.heroes
        .iter()
        .filter_map(|(id, stars)| {
            Some(catalog.heroes.get(id)?.cost * 3_i32.pow(stars.clamp(&1, &3) - 1))
        })
        .sum::<i32>() as f32
}

#[allow(clippy::cast_precision_loss, reason = "far below 2^24 fights")]
fn fit(gpu: &Gpu, catalog: &Catalog, fights: &[&Fight]) -> Result<Vec<f32>, Error> {
    let rows: Vec<_> = fights
        .iter()
        .map(|f| features(catalog, &f.ours, &f.theirs))
        .collect();
    let (n, k) = (rows.len(), rows.first().map_or(0, Vec::len));
    let by_row = rows.concat();
    let by_column: Vec<f32> = (0..k)
        .flat_map(|c| rows.iter().map(move |r| r[c]))
        .collect();
    let mut weights = vec![0.0; k];
    let mut speed = vec![0.0; k];
    for _ in 0..STEPS {
        let sums = gpu.product(&by_row, &weights, k)?;
        let errors: Vec<f32> = sums
            .iter()
            .zip(fights)
            .map(|(s, f)| 1.0 / (1.0 + (-s).exp()) - f32::from(u8::from(f.won)))
            .collect();
        let slope = gpu.product(&by_column, &errors, n)?;
        for ((w, v), g) in weights.iter_mut().zip(&mut speed).zip(slope) {
            *v = MOMENTUM * *v - RATE * ((g + DECAY * *w) / n as f32);
            *w += *v;
        }
    }
    if weights.iter().all(|w: &f32| w.is_finite()) {
        Ok(weights)
    } else {
        Err(Error::Gpu("training did not settle".into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gpu;

    /// Small repeatable random numbers.
    struct Dice(u64);

    impl Dice {
        fn roll(&mut self, sides: usize) -> usize {
            self.0 = self
                .0
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695);
            usize::try_from((self.0 >> 33) % sides as u64).unwrap()
        }
    }

    /// Matches in which `won` decides from the two sides.
    fn matches(c: &Catalog, won: impl Fn(&Lineup, &Lineup, &mut Dice) -> bool) -> Vec<Vec<Fight>> {
        let ids: Vec<_> = c.heroes.keys().copied().collect();
        let mut dice = Dice(7);
        (0..8)
            .map(|_| {
                (0..60)
                    .map(|_| {
                        let mut side = || Lineup {
                            level: 5,
                            heroes: (0..5)
                                .map(|_| {
                                    (ids[dice.roll(ids.len())], 1 + u32::from(dice.roll(4) == 0))
                                })
                                .collect(),
                            items: vec![],
                        };
                        let (ours, theirs) = (side(), side());
                        let won = won(&ours, &theirs, &mut dice);
                        Fight { ours, theirs, won }
                    })
                    .collect()
            })
            .collect()
    }

    #[test]
    fn a_rule_the_price_does_not_show_is_learned() {
        let Some(gpu) = gpu::any() else { return };
        let c = Catalog::shipped().unwrap();
        // Knights win.
        let knights = |side: &Lineup| {
            let unique = side.heroes.iter().map(|h| h.0).collect();
            c.count(&unique).get(&19).copied().unwrap_or(0)
        };
        let data = matches(&c, |a, b, dice| match knights(a).cmp(&knights(b)) {
            std::cmp::Ordering::Equal => dice.roll(2) == 0,
            other => other.is_gt(),
        });
        let Outcome::Better(model) = train(&gpu, &c, &data).unwrap() else {
            panic!("nothing learned");
        };
        assert!(model.right > model.simple + 0.05, "{model:?}");
        assert!(model.fits(&c));
        assert_eq!((model.matches, model.fights), (8, 480));
    }

    #[test]
    fn a_model_that_is_no_better_than_the_price_is_not_used() {
        let Some(gpu) = gpu::any() else { return };
        let c = Catalog::shipped().unwrap();
        // The price decides, with some luck: whatever else the model finds is chance.
        for luck in [1, 3, 4] {
            let data = matches(&c, |a, b, dice| {
                (worth(&c, a) > worth(&c, b)) != (dice.roll(luck + 9) < luck - 1)
            });
            let outcome = train(&gpu, &c, &data).unwrap();
            assert!(matches!(outcome, Outcome::NoBetter { .. }), "{outcome:?}");
        }
        let data = matches(&c, |_, _, dice| dice.roll(2) == 0);
        assert_eq!(
            train(&gpu, &c, &data[..3]).unwrap(),
            Outcome::TooFew { matches: 3 }
        );
    }
    #[test]
    fn a_fight_told_from_both_sides_counts_once() {
        let side = |level| Lineup {
            level,
            ..Lineup::default()
        };
        let fight = |a, b, won| Fight {
            ours: side(a),
            theirs: side(b),
            won,
        };
        // The same two boards met twice, and one fight was only seen from one side.
        let all = [
            fight(1, 2, true),
            fight(2, 1, false),
            fight(2, 1, false),
            fight(1, 2, true),
            fight(3, 4, true),
        ];
        assert_eq!(once(&all), [&all[0], &all[2], &all[4]]);
    }
}
