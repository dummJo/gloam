// Copyright (c) 2026 dummJo / DummVinci. All rights reserved. See LICENSE and NOTICE.
//! Chance to win a fight, from fights gloam has seen. Training happens in `gloam-learn`.

use serde::{Deserialize, Serialize};

use crate::catalog::Catalog;
use crate::state::Lineup;

/// Features that describe the whole board, before the ones per alliance and per hero.
const GENERAL: usize = 4;

/// Numbers that describe a fight: our board minus theirs, so swapping the sides flips every sign.
#[must_use]
pub fn features(catalog: &Catalog, ours: &Lineup, theirs: &Lineup) -> Vec<f32> {
    board(catalog, ours)
        .into_iter()
        .zip(board(catalog, theirs))
        .map(|(a, b)| a - b)
        .collect()
}

#[allow(clippy::cast_precision_loss, reason = "all numbers are far below 2^24")]
fn board(catalog: &Catalog, side: &Lineup) -> Vec<f32> {
    let worth: i32 = side
        .heroes
        .iter()
        .filter_map(|(id, stars)| {
            Some(catalog.heroes.get(id)?.cost * 3_i32.pow(stars.clamp(&1, &3) - 1))
        })
        .sum();
    let tiers: i32 = side
        .items
        .iter()
        .filter_map(|i| catalog.items.get(i).map(|i| i.tier))
        .sum();
    let mut out = Vec::with_capacity(GENERAL + catalog.alliances.len() + catalog.heroes.len());
    out.extend([
        (1.0 + worth as f32).ln(),
        side.level as f32 / 5.0,
        side.heroes.len() as f32 / 5.0,
        tiers as f32 / 5.0,
    ]);
    let unique = side.heroes.iter().map(|(id, _)| *id).collect();
    let counts = catalog.count(&unique);
    out.extend(
        catalog
            .alliances
            .values()
            .map(|a| a.level(counts.get(&a.id).copied().unwrap_or(0)) as f32 / 2.0),
    );
    out.extend(catalog.heroes.keys().map(|id| {
        let stars: u32 = side
            .heroes
            .iter()
            .filter(|(h, _)| h == id)
            .map(|(_, stars)| stars)
            .sum();
        stars as f32 / 3.0
    }));
    out
}

/// Below this many matches the percentages are only a rough guess.
const SURE: usize = 20;

/// A trained predictor.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Model {
    /// Game data it was trained with.
    pub build: String,
    /// One weight per feature.
    pub weights: Vec<f32>,
    /// Matches it learned from.
    pub matches: usize,
    /// Fights it learned from.
    pub fights: usize,
    /// Share of right answers on matches kept out of training.
    pub right: f32,
    /// The same for "the more expensive board wins".
    pub simple: f32,
}

impl Model {
    /// Number of matches while that is too few to rely on.
    #[must_use]
    pub fn rough(&self) -> Option<usize> {
        (self.matches < SURE).then_some(self.matches)
    }

    /// The model belongs to this game data.
    #[must_use]
    pub fn fits(&self, catalog: &Catalog) -> bool {
        self.build == catalog.build
            && self.weights.len() == GENERAL + catalog.alliances.len() + catalog.heroes.len()
    }

    /// Chance that `ours` beats `theirs`.
    #[must_use]
    pub fn chance(&self, catalog: &Catalog, ours: &Lineup, theirs: &Lineup) -> f32 {
        let sum: f32 = features(catalog, ours, theirs)
            .iter()
            .zip(&self.weights)
            .map(|(x, w)| x * w)
            .sum();
        1.0 / (1.0 + (-sum).exp())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn swapping_the_sides_mirrors_the_chance() {
        let c = Catalog::shipped().unwrap();
        let side = |heroes: &[(i64, u32)]| Lineup {
            level: 4,
            heroes: heroes.to_vec(),
            items: vec![10103],
        };
        let (a, b) = (side(&[(1, 2), (5, 1)]), side(&[(13, 1), (52, 1), (43, 1)]));
        let n = features(&c, &a, &b).len();
        assert_eq!(n, 4 + 26 + 62);
        let model = Model {
            build: c.build.clone(),
            weights: vec![0.3; n],
            matches: 1,
            fights: 1,
            right: 1.0,
            simple: 0.0,
        };
        assert!(model.fits(&c));
        let (ab, ba) = (model.chance(&c, &a, &b), model.chance(&c, &b, &a));
        assert!((ab + ba - 1.0).abs() < 1e-5);
        assert!((model.chance(&c, &a, &a) - 0.5).abs() < 1e-6);
    }
}
