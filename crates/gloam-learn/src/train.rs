// Copyright (c) 2026 dummJo / DummVinci. All rights reserved. See LICENSE and NOTICE.
//! Training: logistic regression whose matrix products run on the GPU.
//!
//! A new model is only handed out if it predicts matches it has never seen better than "the more expensive board wins".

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
const DECAY: f32 = 0.01;

/// Result of a training run.
#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    /// Not enough matches yet.
    TooFew {
        /// Matches recorded.
        matches: usize,
    },
    /// The trained model was no better than the simple rule and is not used.
    NoBetter {
        /// Share of right answers on unseen matches.
        right: f32,
        /// The same for the simple rule.
        simple: f32,
    },
    /// A model worth using.
    Better(Model),
}

/// Train on recorded matches, oldest first. The newest quarter checks the result.
///
/// # Errors
///
/// Returns [`Error::Gpu`] when the GPU fails.
pub fn train(gpu: &Gpu, catalog: &Catalog, matches: &[Vec<Fight>]) -> Result<Outcome, Error> {
    let matches: Vec<_> = matches.iter().filter(|m| !m.is_empty()).collect();
    if matches.len() < NEEDED {
        return Ok(Outcome::TooFew {
            matches: matches.len(),
        });
    }
    let (learn, check) = matches.split_at(matches.len() - matches.len() / 4);
    let flat = |part: &[&Vec<Fight>]| -> Vec<Fight> {
        part.iter().flat_map(|m| m.iter().cloned()).collect()
    };
    let (learn, check) = (flat(learn), flat(check));
    let mut model = Model {
        build: catalog.build.clone(),
        weights: fit(gpu, catalog, &learn)?,
        matches: matches.len(),
        fights: learn.len() + check.len(),
        right: 0.0,
        simple: 0.0,
    };
    model.right = share(&check, |f| {
        let chance = model.chance(catalog, &f.ours, &f.theirs);
        score(chance - 0.5, f.won)
    });
    model.simple = share(&check, |f| {
        score(worth(catalog, &f.ours) - worth(catalog, &f.theirs), f.won)
    });
    if model.right <= model.simple {
        return Ok(Outcome::NoBetter {
            right: model.right,
            simple: model.simple,
        });
    }
    model.weights = fit(gpu, catalog, &flat(&matches))?;
    Ok(Outcome::Better(model))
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
fn share(fights: &[Fight], right: impl Fn(&Fight) -> f32) -> f32 {
    fights.iter().map(right).sum::<f32>() / fights.len().max(1) as f32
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
fn fit(gpu: &Gpu, catalog: &Catalog, fights: &[Fight]) -> Result<Vec<f32>, Error> {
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
            *v = MOMENTUM * *v - RATE * (g / n as f32 + DECAY * *w);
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
        let data = matches(&c, |a, b, _| worth(&c, a) > worth(&c, b));
        assert!(matches!(
            train(&gpu, &c, &data).unwrap(),
            Outcome::NoBetter { .. }
        ));
        assert_eq!(
            train(&gpu, &c, &data[..3]).unwrap(),
            Outcome::TooFew { matches: 3 }
        );
    }
}
