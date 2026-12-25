// Copyright (c) 2026 dummJo / DummVinci. All rights reserved. See LICENSE and NOTICE.
//! Facts about the game: heroes, alliances, items and the AI opponents.

use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;

use crate::Error;

/// Costs and limits.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rules {
    /// Gold for new shop cards.
    pub reroll: i32,
    /// Experience per purchase.
    pub xp: i32,
    /// Gold per purchase of experience.
    pub xp_gold: i32,
    /// Gold needed for each gold of interest.
    pub interest_step: i32,
    /// Most interest per round.
    pub interest_max: i32,
    /// Places on the bench.
    pub bench: usize,
}

impl Rules {
    /// Interest paid on an amount of gold.
    #[must_use]
    pub fn interest(&self, gold: i32) -> i32 {
        (gold.max(0) / self.interest_step).min(self.interest_max)
    }
}

/// Kind of damage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Style {
    /// Attacks.
    Physical,
    /// Abilities.
    Magic,
}

/// An alliance.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Alliance {
    /// Keyword number in the game.
    pub id: u32,
    /// Name.
    pub name: String,
    /// Different heroes needed for each level.
    pub steps: Vec<usize>,
    /// Damage its heroes mostly deal, where that is clear.
    pub style: Option<Style>,
}

impl Alliance {
    /// Level reached with `n` different heroes.
    #[must_use]
    pub fn level(&self, n: usize) -> usize {
        self.steps.iter().filter(|s| **s <= n).count()
    }
}

/// A hero.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Hero {
    /// Number in the game.
    pub id: i64,
    /// Name.
    pub name: String,
    /// Cost at one star.
    pub cost: i32,
    /// Attack range in cells.
    pub range: u32,
    /// Alliances.
    pub alliances: Vec<u32>,
}

impl Hero {
    /// Fights hand to hand.
    #[must_use]
    pub fn melee(&self) -> bool {
        self.range <= 1
    }
}

/// Who profits most from an item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Wants {
    /// Heroes that attack.
    Attack,
    /// Heroes that live from their ability.
    Ability,
    /// Heroes that stand in front.
    Front,
    /// Anyone.
    Any,
    /// Nobody: it stands on the board itself.
    None,
}

/// Restriction of an item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Only {
    /// Hand to hand fighters.
    Melee,
    /// Everyone else.
    Ranged,
}

/// An item.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Item {
    /// Number in the game.
    pub id: u32,
    /// Name.
    pub name: String,
    /// Tier, 1 to 5.
    pub tier: i32,
    /// Who profits.
    pub wants: Wants,
    /// Who may carry it.
    pub only: Option<Only>,
    /// Damage it protects from.
    pub against: Option<Style>,
    /// Alliance it adds to the carrier.
    pub alliance: Option<u32>,
}

/// What an Underlord does in a fight.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    /// Takes the hits.
    Front,
    /// Deals damage from a distance.
    Back,
    /// Helps the others.
    Support,
}

/// One of the two versions of an Underlord.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Build {
    /// Name.
    pub name: String,
    /// Heals the crew.
    pub heals: bool,
}

/// An Underlord.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Underlord {
    /// Number in the picker of the game.
    pub id: u32,
    /// Name.
    pub name: String,
    /// What it does.
    pub role: Role,
    /// Versions, in the order of the game.
    pub builds: Vec<Build>,
}

impl Underlord {
    /// Number as a unit on the board.
    #[must_use]
    pub fn unit(&self) -> i64 {
        1000 + i64::from(self.id)
    }
}

/// An AI opponent.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bot {
    /// Name as the game sends it.
    pub id: String,
    /// Name as shown.
    pub name: String,
    /// Heroes it buys first, if known.
    pub likes: Vec<i64>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    build: String,
    rules: Rules,
    alliances: Vec<Alliance>,
    heroes: Vec<Hero>,
    items: Vec<Item>,
    bots: Vec<Bot>,
    underlords: Vec<Underlord>,
}

/// All facts, by number.
#[derive(Debug, Clone)]
pub struct Catalog {
    /// Game build the facts come from.
    pub build: String,
    /// Costs and limits.
    pub rules: Rules,
    /// Alliances.
    pub alliances: BTreeMap<u32, Alliance>,
    /// Heroes.
    pub heroes: BTreeMap<i64, Hero>,
    /// Items.
    pub items: BTreeMap<u32, Item>,
    /// AI opponents.
    pub bots: BTreeMap<String, Bot>,
    /// Underlords.
    pub underlords: BTreeMap<u32, Underlord>,
}

impl Catalog {
    /// The facts gloam ships.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Catalog`] if the shipped file is wrong, which the tests rule out.
    pub fn shipped() -> Result<Self, Error> {
        Self::parse(include_str!("../data/underlords.toml"))
    }

    /// Read and check a data file.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Catalog`] naming the first problem.
    pub fn parse(text: &str) -> Result<Self, Error> {
        let file: File = toml::from_str(text).map_err(|e| Error::Catalog(e.to_string()))?;
        let r = file.rules;
        if r.interest_step < 1 || r.xp < 1 || r.xp_gold < 1 {
            return Err(Error::Catalog(
                "interest_step, xp and xp_gold must be at least 1".into(),
            ));
        }
        let catalog = Self {
            build: file.build,
            rules: r,
            alliances: by_id(file.alliances, |a| a.id)?,
            heroes: by_id(file.heroes, |h| h.id)?,
            items: by_id(file.items, |i| i.id)?,
            bots: by_id(file.bots, |b| b.id.clone())?,
            underlords: by_id(file.underlords, |u| u.id)?,
        };
        for hero in catalog.heroes.values() {
            if let Some(id) = hero
                .alliances
                .iter()
                .find(|a| !catalog.alliances.contains_key(a))
            {
                return Err(Error::Catalog(format!(
                    "{} has the unknown alliance {id}",
                    hero.name
                )));
            }
        }
        for item in catalog.items.values() {
            if item
                .alliance
                .is_some_and(|a| !catalog.alliances.contains_key(&a))
            {
                return Err(Error::Catalog(format!(
                    "{} gives an unknown alliance",
                    item.name
                )));
            }
        }
        for bot in catalog.bots.values() {
            if bot.likes.iter().any(|h| !catalog.heroes.contains_key(h)) {
                return Err(Error::Catalog(format!(
                    "{} likes an unknown hero",
                    bot.name
                )));
            }
        }
        Ok(catalog)
    }

    /// Name of a hero, or its number.
    #[must_use]
    pub fn hero(&self, id: i64) -> String {
        self.heroes
            .get(&id)
            .map_or_else(|| format!("hero #{id}"), |h| h.name.clone())
    }

    /// Name of an item, or its number.
    #[must_use]
    pub fn item(&self, id: u32) -> String {
        self.items
            .get(&id)
            .map_or_else(|| format!("item #{id}"), |i| i.name.clone())
    }

    /// Different heroes per alliance.
    #[must_use]
    pub fn count(&self, heroes: &BTreeSet<i64>) -> BTreeMap<u32, usize> {
        let mut counts = BTreeMap::new();
        for id in heroes.iter().filter_map(|h| self.heroes.get(h)) {
            for alliance in &id.alliances {
                *counts.entry(*alliance).or_default() += 1;
            }
        }
        counts
    }

    /// A hero mostly deals this damage.
    #[must_use]
    pub fn deals(&self, hero: &Hero, style: Style) -> bool {
        hero.alliances
            .iter()
            .filter_map(|a| self.alliances.get(a))
            .any(|a| a.style == Some(style))
    }
}

fn by_id<K: Ord + std::fmt::Debug, T>(
    list: Vec<T>,
    key: impl Fn(&T) -> K,
) -> Result<BTreeMap<K, T>, Error> {
    let mut map = BTreeMap::new();
    for entry in list {
        let id = key(&entry);
        if map.contains_key(&id) {
            return Err(Error::Catalog(format!("{id:?} is listed twice")));
        }
        map.insert(id, entry);
    }
    Ok(map)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shipped_facts_are_consistent() {
        let c = Catalog::shipped().unwrap();
        assert_eq!((c.heroes.len(), c.alliances.len()), (62, 26));
        assert_eq!(c.underlords.len(), 4);
        assert!(c.heroes.values().all(|h| (1..=5).contains(&h.cost)));
        assert!(c.items.values().all(|i| (1..=5).contains(&i.tier)));
        assert!(
            c.alliances
                .values()
                .all(|a| !a.steps.is_empty() && a.steps.is_sorted())
        );
    }

    #[test]
    fn interest_stops_at_thirty_gold() {
        let r = Catalog::shipped().unwrap().rules;
        assert_eq!(
            [9, 10, 29, 30, 80, -4].map(|g| r.interest(g)),
            [0, 1, 2, 3, 3, 0]
        );
    }

    #[test]
    fn wrong_files_are_refused() {
        let good = include_str!("../data/underlords.toml");
        let bad = |from: &str, to: &str| {
            assert!(good.contains(from));
            Catalog::parse(&good.replacen(from, to, 1))
                .unwrap_err()
                .to_string()
        };
        assert!(bad("alliances = [34, 52]", "alliances = [34, 999]").contains("unknown alliance"));
        assert!(
            bad(
                "id = 2\nname = \"Enchantress\"",
                "id = 1\nname = \"Enchantress\""
            )
            .contains("twice")
        );
        assert!(bad("interest_step = 10", "interest_step = 0").contains("interest_step"));
        assert!(bad("bench = 8", "bench = 8\nmore = 1").contains("more"));
    }
}
