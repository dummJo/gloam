// Copyright (c) 2026 dummJo / DummVinci. MIT licensed, see LICENSE and NOTICE.
//! Recommendations with their reasons. The points are rules of thumb, not measured win rates; only the reason that names
//! a win chance comes from fights gloam has seen.

use std::cmp::Reverse;
use std::collections::BTreeSet;

use crate::board::{Cell, Spot, plan};
use crate::catalog::{Catalog, Hero, Item, Only, Role, Style, Wants};
use crate::feed::{ItemSlot, Player, Position, Private, ShopUnit, Unit};
use crate::predict::Model;
use crate::state::{Gate, Lineup, Match, Phase};

/// Most cards shown at once.
const CARDS: usize = 6;
/// Below this health a round lost can be the last one.
const DANGER: i32 = 30;
/// From this level on, a level up gives another place. Everybody starts with room for three heroes.
const ROOM_FROM: i32 = 3;

/// How the player wants to play.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Strategy {
    /// Automatically prioritize the current bot-match situation.
    #[default]
    Auto,
    /// A bit of everything.
    Balanced,
    /// Save for interest, spend late.
    Economy,
    /// Spend on strength and levels now.
    Tempo,
    /// Look for copies of heroes already owned.
    Upgrades,
}

/// Weights in tenths.
struct Weights {
    copies: i32,
    alliances: i32,
    saving: i32,
    level: i32,
}

impl Strategy {
    /// Manual strategies, in the order they are shown.
    pub const ALL: [Self; 4] = [Self::Balanced, Self::Economy, Self::Tempo, Self::Upgrades];

    /// Name on the button.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Auto => "Auto",
            Self::Balanced => "Balanced",
            Self::Economy => "Economy",
            Self::Tempo => "Tempo",
            Self::Upgrades => "Upgrades",
        }
    }

    /// What it means, in one line.
    #[must_use]
    pub fn about(self) -> &'static str {
        match self {
            Self::Auto => "Choose a priority from the current bot match.",
            Self::Balanced => "A bit of everything.",
            Self::Economy => "Save gold now, spend later.",
            Self::Tempo => "Get strong and level up fast.",
            Self::Upgrades => "Get more stars on your heroes.",
        }
    }

    fn weights(self, danger: bool) -> Weights {
        let (copies, alliances, saving, level) = match self {
            Self::Auto | Self::Balanced => (10, 10, 10, 10),
            Self::Economy => (9, 8, 20, 6),
            Self::Tempo => (9, 11, 4, 16),
            Self::Upgrades => (16, 8, 10, 5),
        };
        Weights {
            copies,
            alliances,
            saving: if danger { 0 } else { saving },
            level,
        }
    }
}

/// The selected priority and concise reason, only exposed for a verified bot match.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StrategyDecision {
    /// User selection (Auto or manual).
    pub requested: Strategy,
    /// Resolved manual priority.
    pub active: Strategy,
    /// Why this priority was selected; not a win guarantee.
    pub reason: &'static str,
}

/// Choose a priority from the current verified bot match; manual selections always win.
#[must_use]
pub fn strategy_for(
    catalog: &Catalog,
    game: &Match,
    slot: u32,
    requested: Strategy,
) -> Option<StrategyDecision> {
    if game.gate() != (Gate::Open { me: slot }) {
        return None;
    }
    let player = game.player(slot)?;
    if player.final_place != 0 {
        return None;
    }
    let decision = |active, reason| StrategyDecision {
        requested,
        active,
        reason,
    };
    if requested != Strategy::Auto {
        return Some(decision(requested, requested.about()));
    }
    let Some(mine) = game.mine() else {
        return Some(decision(Strategy::Balanced, "Waiting for shop data"));
    };
    let count = player
        .board()
        .filter(|u| catalog.heroes.contains_key(&u.unit_id))
        .count();
    let full = i32::try_from(count).unwrap_or(i32::MAX) >= player.board_unit_limit;
    let upgrade = mine.shop_units.iter().any(|card| {
        catalog.heroes.contains_key(&card.unit_id)
            && card.gold_cost > 0
            && card.gold_cost <= player.gold
            && (card.will_combine_two_stars || card.will_combine_three_stars)
    });
    let result = if player.health <= DANGER {
        decision(Strategy::Tempo, "Low HP: get stronger now")
    } else if upgrade {
        decision(Strategy::Upgrades, "Affordable star upgrade")
    } else if !full && player.board_unit_limit > 0 {
        decision(Strategy::Tempo, "Fill the board")
    } else if player.health <= 50 && player.lose_streak >= 2 {
        decision(Strategy::Tempo, "Losing streak: build strength")
    } else if full
        && player.health >= 65
        && player.lose_streak < 2
        && player.gold >= catalog.rules.interest_step
        && catalog.rules.interest(player.gold) < catalog.rules.interest_max
    {
        decision(Strategy::Economy, "Build gold and interest")
    } else {
        decision(Strategy::Balanced, "No urgent priority")
    };
    Some(result)
}

/// Something the player can do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// Pick this Underlord in this version.
    Lead(u32, usize),
    /// Take an item from the reward.
    Take(u32),
    /// Buy the hero in this shop place, counted from 1.
    Buy(usize, i64),
    /// Sell the first hero, from the bench, to buy the hero in this shop place.
    Sell(i64, usize, i64),
    /// Buy experience until the next level, for this much gold.
    BuyXp(i32),
    /// Ask for new shop cards.
    Reroll,
    /// Keep the gold.
    Save,
    /// Put a hero from the bench on the board.
    Field(i64),
    /// Replace the second hero on the board with the first from the bench.
    Swap(i64, i64),
    /// Give an item to a hero.
    Equip(u32, i64),
    /// Put the heroes on these cells.
    Place(Vec<Spot>),
}

/// Why to do it, or why not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reason {
    /// Weight; negative speaks against.
    pub points: i32,
    /// Explanation for the player.
    pub text: String,
}

/// A recommendation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Advice {
    /// What to do.
    pub action: Action,
    /// Why, strongest first.
    pub reasons: Vec<Reason>,
}

impl Advice {
    /// Sum of the points.
    #[must_use]
    pub fn score(&self) -> i32 {
        self.reasons.iter().map(|r| r.points).sum()
    }

    /// Title for the player.
    #[must_use]
    pub fn title(&self, catalog: &Catalog) -> String {
        let hero = |id: &i64| catalog.hero(*id);
        match &self.action {
            Action::Lead(id, build) => catalog.underlords.get(id).map_or_else(
                || format!("Underlord #{id}"),
                |u| {
                    let build = u.builds.get(*build).map_or("", |b| b.name.as_str());
                    format!("Pick {}: {build}", u.name)
                },
            ),
            Action::Take(item) => format!("Take {}", catalog.item(*item)),
            Action::Buy(place, id) => format!("Buy {} (shop {place})", hero(id)),
            Action::Sell(old, place, new) => {
                format!("Sell {}, buy {} (shop {place})", hero(old), hero(new))
            }
            Action::BuyXp(gold) => format!("Level up, {gold} gold"),
            Action::Reroll => "Reroll shop".into(),
            Action::Save => "Save your gold".into(),
            Action::Field(id) => format!("Put {} on the board", hero(id)),
            Action::Swap(new, old) if new == old => format!("Swap in your better {}", hero(new)),
            Action::Swap(new, old) => format!("Swap in {} for {}", hero(new), hero(old)),
            Action::Equip(item, id) => format!("Give {} to {}", catalog.item(*item), hero(id)),
            Action::Place(_) => "Move your heroes".into(),
        }
    }
}

struct Table<'a> {
    catalog: &'a Catalog,
    me: &'a Player,
    mine: &'a Private,
    foes: Vec<&'a Player>,
    next: Option<&'a Player>,
    weights: Weights,
    danger: bool,
    model: Option<&'a Model>,
}

/// Recommendations for the person in `slot`, best first. Only call this when the gate is open.
#[must_use]
pub fn advise(
    catalog: &Catalog,
    game: &Match,
    slot: u32,
    strategy: Strategy,
    model: Option<&Model>,
) -> Vec<Advice> {
    if game.gate() != (Gate::Open { me: slot }) {
        return Vec::new();
    }
    let (Some(me), Some(mine)) = (game.player(slot), game.mine()) else {
        return Vec::new();
    };
    let Some(decision) = strategy_for(catalog, game, slot, strategy) else {
        return Vec::new();
    };
    let strategy = decision.active;
    let table = Table::new(catalog, game, me, mine, strategy, model);
    // Nothing else matters until the reward is taken, and then it goes away.
    let mut take = table.lead();
    if take.is_empty() {
        take = table.take();
    }
    if !take.is_empty() {
        return Table::finish(take);
    }
    let mut cards = Vec::new();
    let field = table.field().filter(|a| a.score() > 0);
    cards.extend(table.sell(field.as_ref()));
    if game.phase(slot) != Phase::Fight {
        let board = table.board_after(field.as_ref());
        cards.extend(table.place(&board));
        cards.extend(table.equip(&board));
        cards.extend(field.clone());
    }
    // What to buy is judged by the board the player has after the hero from the bench is in.
    let ready = table.ready(field.as_ref());
    let later = Table::new(catalog, game, &ready, mine, strategy, model);
    let buys = later.buy();
    // Rerolling throws the shop away, so anything worth buying goes first. With little health every card gets a point.
    let least = i32::from(table.danger);
    let wanted = buys.iter().any(|b| b.score() > least)
        || mine.shop_units.iter().any(|c| {
            c.gold_cost <= me.gold
                && (c.will_combine_two_stars
                    || c.will_combine_three_stars
                    || later.completes(c.unit_id).is_some())
        });
    cards.extend(buys);
    cards.extend(table.level());
    cards.extend(table.reroll(wanted));
    cards.extend(table.save());
    Table::finish(cards)
}

fn reason(points: i32, text: impl Into<String>) -> Reason {
    Reason {
        points,
        text: text.into(),
    }
}

impl<'a> Table<'a> {
    fn new(
        catalog: &'a Catalog,
        game: &'a Match,
        me: &'a Player,
        mine: &'a Private,
        strategy: Strategy,
        model: Option<&'a Model>,
    ) -> Self {
        let danger = me.health <= DANGER;
        Self {
            catalog,
            me,
            mine,
            foes: game.others(me.player_slot).collect(),
            next: me.opponent_player_slot.and_then(|o| game.player(o)),
            weights: strategy.weights(danger),
            danger,
            model,
        }
    }

    /// Own state after buying a card and putting the hero to use: merged if that completes stars, else on a free
    /// place, else instead of a weaker hero. A hero that would stay on the bench changes nothing.
    fn after_buying(&self, card: &ShopUnit) -> Player {
        let mut after = self.me.clone();
        let old = match (card.will_combine_three_stars, card.will_combine_two_stars) {
            (true, _) => 2,
            (false, true) => 1,
            (false, false) => 0,
        };
        let mut unit = Unit {
            entindex: -1,
            unit_id: card.unit_id,
            position: Position { x: 0, y: -1 },
            rank: old + 1,
            ..Unit::default()
        };
        if old > 0 {
            // The merged hero takes over the place and the item of the copy on the board.
            let same = |u: &Unit| u.unit_id == card.unit_id && u.stars() == old;
            if let Some(kept) = after
                .units
                .iter()
                .filter(|u| same(u))
                .max_by_key(|u| u.position.y)
            {
                (unit.entindex, unit.position) = (kept.entindex, kept.position);
            }
            after.units.retain(|u| !same(u));
        }
        if unit.position.y < 0 {
            let double = after.board().any(|u| u.unit_id == unit.unit_id);
            let count = self.heroes(&after);
            if count < after.board_unit_limit {
                unit.position.y = 0;
            } else if !double {
                // Evaluate every valid swap, not just the cheapest hero. A same-cost hero
                // can complete an alliance or fit the observed bot lobby better.
                let fielded = self.fielded();
                let best = after
                    .units
                    .iter()
                    .enumerate()
                    .filter(|(_, old)| {
                        old.position.y >= 0
                            && self.hero(old.unit_id).is_some()
                            && self.worth(old) <= self.worth(&unit)
                    })
                    .map(|(index, old)| {
                        let score = self.why_field(&unit, Some(old), &fielded, 0).score();
                        (index, score, self.worth(old), old.entindex)
                    })
                    .filter(|(_, score, _, _)| *score > 0)
                    .max_by_key(|(_, score, worth, entindex)| {
                        (*score, Reverse(*worth), Reverse(*entindex))
                    });
                if let Some((index, _, _, _)) = best {
                    after.units.remove(index);
                    unit.position.y = 0;
                }
            }
        }
        after.units.push(unit);
        after
    }

    fn pick(&self, place: usize, card: &ShopUnit) -> Option<Pick> {
        let hero = self.hero(card.unit_id)?;
        let after = self.after_buying(card);
        let used = after.board().any(|u| {
            u.unit_id == hero.id
                && !self
                    .me
                    .board()
                    .any(|b| b.entindex == u.entindex && b.rank == u.rank)
        });
        let (ours, theirs) = (Lineup::of(self.me), Lineup::of(&after));
        let both = |foes: &[&Player]| {
            let model = self.model?;
            Some((
                self.win(model, &ours, foes)?,
                self.win(model, &theirs, foes)?,
            ))
        };
        let next: Vec<_> = self.next.into_iter().collect();
        let units: Vec<_> = after
            .board()
            .map(|u| {
                let mut unit = u.clone();
                if u.entindex == -1 {
                    unit.position.y = -1;
                }
                unit
            })
            .collect();
        let cell = used
            .then(|| {
                plan(
                    self.catalog,
                    &units.iter().collect::<Vec<_>>(),
                    self.rival(),
                )
            })
            .flatten()
            // The new hero is the last one; the same hero can be on the board already.
            .and_then(|p| p.spots.into_iter().rfind(|s| s.hero == hero.id))
            .map(|s| s.to);
        let count = |p: &Player| self.catalog.count(&p.board().map(|u| u.unit_id).collect());
        let counts = count(&after);
        let mut reasons = self.why_buy(hero, card);
        reasons.extend(self.chance(|side| *side = theirs.clone()));
        let upgrade = self.me.copies(hero.id) > 0
            || card.will_combine_two_stars
            || card.will_combine_three_stars;
        let replaces = (!upgrade && used)
            .then(|| {
                self.me
                    .board()
                    .find(|old| after.units.iter().all(|u| u.entindex != old.entindex))
                    .map(|old| old.unit_id)
            })
            .flatten();
        let actionable = card.gold_cost <= self.me.gold
            && (self.me.bench().count() < self.catalog.rules.bench
                || card.will_combine_two_stars
                || card.will_combine_three_stars);
        Some(Pick {
            place,
            hero: hero.id,
            cost: card.gold_cost,
            affordable: card.gold_cost <= self.me.gold,
            actionable,
            kind: if upgrade {
                PickKind::Upgrade
            } else {
                PickKind::Pivot
            },
            replaces,
            used,
            next: both(&next),
            all: both(&self.foes),
            cell,
            alliances: hero
                .alliances
                .iter()
                .filter_map(|a| self.catalog.alliances.get(a))
                .map(|a| {
                    let n = counts.get(&a.id).copied().unwrap_or(0);
                    (
                        a.name.clone(),
                        n,
                        a.steps.iter().copied().find(|s| *s > n),
                        a.level(n) > 0,
                    )
                })
                .collect(),
            reasons,
        })
    }

    fn finish(mut cards: Vec<Advice>) -> Vec<Advice> {
        // Comparing the options of a reward is the point, so all of them stay.
        cards.retain(|a| a.score() > 0 || matches!(a.action, Action::Take(_) | Action::Lead(..)));
        for card in &mut cards {
            card.reasons.sort_by_key(|r| Reverse(r.points.abs()));
        }
        cards.sort_by_key(|a| Reverse(a.score()));
        cards.truncate(CARDS);
        cards
    }

    fn hero(&self, id: i64) -> Option<&Hero> {
        self.catalog.heroes.get(&id)
    }

    fn worth(&self, unit: &Unit) -> i32 {
        self.hero(unit.unit_id)
            .map_or(0, |h| h.cost * unit.copies())
    }

    fn fielded(&self) -> BTreeSet<i64> {
        self.me.board().map(|u| u.unit_id).collect()
    }

    /// Reasons from alliances when the heroes in `before` become `after`.
    fn alliances(&self, before: &BTreeSet<i64>, after: &BTreeSet<i64>) -> Vec<Reason> {
        let (old, new) = (self.catalog.count(before), self.catalog.count(after));
        let mut out = Vec::new();
        for alliance in self.catalog.alliances.values() {
            let n = |counts: &std::collections::BTreeMap<u32, usize>| {
                counts.get(&alliance.id).copied().unwrap_or(0)
            };
            let (a, b) = (n(&old), n(&new));
            let weight = self.weights.alliances;
            if alliance.level(b) > alliance.level(a) {
                out.push(reason(
                    5 * weight / 10,
                    format!("{} alliance active with {b} heroes", alliance.name),
                ));
            } else if alliance.level(b) < alliance.level(a) {
                out.push(reason(
                    -5 * weight / 10,
                    format!("{} alliance gets weaker ({b} left)", alliance.name),
                ));
            } else if b > a && b > 1 && alliance.steps.contains(&(b + 1)) {
                out.push(reason(
                    (weight / 10).max(1),
                    format!("{} alliance needs 1 more hero", alliance.name),
                ));
            }
        }
        out
    }

    /// Change of the win chance against the next opponent, or on average, in percent. While the model has seen few
    /// matches the change is shown but does not count.
    fn chance(&self, change: impl Fn(&mut Lineup)) -> Option<Reason> {
        let model = self.model?;
        let ours = Lineup::of(self.me);
        let mut changed = ours.clone();
        change(&mut changed);
        let foes = self.foes.clone();
        let (before, after) = (
            self.win(model, &ours, &foes)?,
            self.win(model, &changed, &foes)?,
        );
        if after == before {
            return None;
        }
        Some(match model.rough() {
            Some(n) => reason(
                0,
                format!("Win chance avg {before}% to {after}% (rough, {n} matches)"),
            ),
            None => reason(
                (after - before) / 3,
                format!("Win chance avg {before}% to {after}% (bot training)"),
            ),
        })
    }

    /// The opponent to place the heroes against. With one left, the game does not have to name it.
    fn rival(&self) -> Option<&Player> {
        self.next.or(match self.foes.as_slice() {
            [only] => Some(*only),
            _ => None,
        })
    }

    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_precision_loss,
        reason = "a percentage of at most seven opponents"
    )]
    fn win(&self, model: &Model, ours: &Lineup, foes: &[&Player]) -> Option<i32> {
        let foes: Vec<_> = foes
            .iter()
            .map(|p| Lineup::of(p))
            .filter(|l| !l.heroes.is_empty())
            .collect();
        if foes.is_empty() || ours.heroes.is_empty() {
            return None;
        }
        let sum: f32 = foes
            .iter()
            .map(|f| model.chance(self.catalog, ours, f))
            .sum();
        Some((100.0 * sum / foes.len() as f32).round() as i32)
    }

    /// Paying this still leaves the most interest.
    fn spare(&self, cost: i32) -> bool {
        let rules = &self.catalog.rules;
        self.me.gold - cost >= rules.interest_step * rules.interest_max
    }

    fn spending(&self, cost: i32) -> Option<Reason> {
        let rules = &self.catalog.rules;
        let lost = rules.interest(self.me.gold) - rules.interest(self.me.gold - cost);
        (lost > 0 && self.weights.saving > 0).then(|| {
            reason(
                -(lost * 2 * self.weights.saving / 10).max(1),
                format!("You lose {lost} gold of interest"),
            )
        })
    }

    fn buy(&self) -> Vec<Advice> {
        let bench_full = self.me.bench().count() >= self.catalog.rules.bench;
        (1..)
            .zip(&self.mine.shop_units)
            .filter(|(_, card)| card.gold_cost <= self.me.gold)
            .filter(|(_, c)| !bench_full || c.will_combine_two_stars || c.will_combine_three_stars)
            .filter_map(|(place, card)| {
                let mut reasons = self.why_buy(self.hero(card.unit_id)?, card);
                let after = Lineup::of(&self.after_buying(card));
                reasons.extend(self.chance(|side| *side = after.clone()));
                Some(Advice {
                    action: Action::Buy(place, card.unit_id),
                    reasons,
                })
            })
            .collect()
    }

    /// Sell a hero from the bench when that pays for a better one, or makes room for it. Only for a purchase that can be
    /// named, because selling without a goal costs strength.
    fn sell(&self, field: Option<&Advice>) -> Option<Advice> {
        let bench_full = self.me.bench().count() >= self.catalog.rules.bench;
        let coming = match field.map(|a| &a.action) {
            Some(Action::Field(id) | Action::Swap(id, _)) => Some(*id),
            _ => None,
        };
        (1..)
            .zip(&self.mine.shop_units)
            .filter_map(|(place, card)| {
                let hero = self.hero(card.unit_id)?;
                let merges = card.will_combine_two_stars || card.will_combine_three_stars;
                let old = self
                    .me
                    .bench()
                    .filter(|u| u.can_be_sold && u.gold_value > 0)
                    .filter(|u| self.hero(u.unit_id).is_some())
                    .filter(|u| u.unit_id != card.unit_id && Some(u.unit_id) != coming)
                    // Copies are on their way to a star.
                    .filter(|u| self.me.copies(u.unit_id) < 2)
                    .filter(|u| self.me.gold + u.gold_value >= card.gold_cost)
                    .min_by_key(|u| self.worth(u))?;
                let after = self.after_buying(card);
                let reason_to_sell = if merges && card.gold_cost > self.me.gold {
                    format!("Gives {} gold, then you can pay for it", old.gold_value)
                } else if !merges
                    && bench_full
                    // A better hero on the bench goes first.
                    && field.is_none()
                    && after.board().any(|u| u.entindex == -1)
                    && self.worth(old) <= hero.cost
                {
                    "Your bench is full: this makes room".into()
                } else {
                    return None;
                };
                let mut reasons = self.why_buy(hero, card);
                let after = Lineup::of(&after);
                reasons.extend(self.chance(|side| *side = after.clone()));
                reasons.push(reason(1, reason_to_sell));
                reasons.push(reason(
                    -1,
                    format!("You lose {}", self.catalog.hero(old.unit_id)),
                ));
                Some(Advice {
                    action: Action::Sell(old.unit_id, place, card.unit_id),
                    reasons,
                })
            })
            .max_by_key(Advice::score)
    }

    /// Cards of this hero in the shop, if buying all needed ones makes two stars and there is gold for them.
    fn completes(&self, hero: i64) -> Option<usize> {
        let single = self
            .me
            .units
            .iter()
            .filter(|u| u.unit_id == hero && u.stars() == 1)
            .count();
        let needed = 3_usize.checked_sub(single)?;
        // The last card merges; the ones before it need places.
        if self.me.bench().count() + needed > self.catalog.rules.bench + 1 {
            return None;
        }
        let prices: Vec<_> = self
            .mine
            .shop_units
            .iter()
            .filter(|c| c.unit_id == hero)
            .map(|c| c.gold_cost)
            .take(needed)
            .collect();
        (needed > 1 && prices.len() == needed && prices.iter().sum::<i32>() <= self.me.gold)
            .then_some(needed)
    }

    fn why_buy(&self, hero: &Hero, card: &ShopUnit) -> Vec<Reason> {
        let mut out = Vec::new();
        let owned = self.me.copies(hero.id);
        let copies = self.weights.copies;
        if card.will_combine_three_stars {
            out.push(reason(copies * 14 / 10, "Makes a 3-star hero"));
        } else if card.will_combine_two_stars {
            out.push(reason(copies * 8 / 10, "Makes a 2-star hero"));
        } else if let Some(cards) = self.completes(hero.id) {
            out.push(reason(
                copies * 6 / 10,
                format!("Buy all {cards} cards for a 2-star hero"),
            ));
        } else if owned > 0 {
            let goal = if owned < 3 { 3 } else { 9 };
            if owned < 9 {
                out.push(reason(
                    copies * 3 / 10,
                    format!("Copy {} of {goal}", owned + 1),
                ));
            }
        }
        let after = self.after_buying(card);
        // Only heroes on the board count for an alliance.
        if owned == 0 {
            let after = after.board().map(|u| u.unit_id).collect();
            out.extend(self.alliances(&self.fielded(), &after));
        }
        let leaves = self
            .me
            .board()
            .find(|u| after.units.iter().all(|a| a.entindex != u.entindex));
        if !card.will_combine_two_stars
            && !card.will_combine_three_stars
            && let Some(old) = leaves
        {
            out.push(reason(
                ((hero.cost - self.worth(old) + 1) / 2).clamp(1, 3),
                format!("Swap out {} (board fit)", self.catalog.hero(old.unit_id)),
            ));
        }
        if self.army() < self.me.board_unit_limit {
            out.push(reason(4, "Your board has room"));
        }
        if self.danger {
            out.push(reason(
                1,
                format!("Only {} HP left: get strong now", self.me.health),
            ));
        }
        let rivals: Vec<_> = self
            .foes
            .iter()
            .filter(|p| p.copies(hero.id) > 0)
            .map(|p| p.copies(hero.id))
            .collect();
        if !rivals.is_empty() {
            out.push(reason(
                -(rivals.iter().sum::<i32>() / 3).clamp(1, 3),
                match rivals.iter().sum::<i32>() {
                    1 => "Others have 1 copy".into(),
                    n => format!("Others have {n} copies"),
                },
            ));
        }
        out.extend(self.spending(card.gold_cost));
        out
    }

    fn level(&self) -> Option<Advice> {
        let rules = &self.catalog.rules;
        let missing = self.me.next_level_xp - self.me.xp;
        if self.me.next_level_xp <= 0 || missing <= 0 || self.me.level < ROOM_FROM {
            return None;
        }
        let buys = (missing + rules.xp - 1) / rules.xp;
        let cost = buys * rules.xp_gold;
        if cost > self.me.gold {
            return None;
        }
        let mut reasons = vec![reason(
            4 * self.weights.level / 10,
            format!("Level {} gives room for 1 more hero", self.me.level + 1),
        )];
        if self.army() > self.me.board_unit_limit {
            reasons.push(reason(2, "You have a hero ready for it"));
        } else {
            reasons.push(reason(-3, "No hero ready for it yet"));
        }
        if self.spare(cost) {
            reasons.push(reason(2, "Extra gold gives no more interest"));
        } else if buys > 2 {
            reasons.push(reason(
                -(buys - 2) * 2,
                format!("Costly: {missing} XP to go"),
            ));
        }
        reasons.extend(self.spending(cost));
        Some(Advice {
            action: Action::BuyXp(cost),
            reasons,
        })
    }

    fn reroll(&self, wanted: bool) -> Option<Advice> {
        let rules = &self.catalog.rules;
        let cost = self.mine.reroll_cost.unwrap_or(rules.reroll).max(0);
        if cost > self.me.gold {
            return None;
        }
        let pairs: Vec<_> = self
            .me
            .owned()
            .into_iter()
            .filter(|h| {
                let copies = self.me.copies(*h);
                copies == 2 || copies == 8
            })
            .filter_map(|h| Some(self.hero(h)?.name.clone()))
            .collect();
        let mut reasons = Vec::new();
        if !pairs.is_empty() {
            let n = i32::try_from(pairs.len()).unwrap_or(1).min(3);
            reasons.push(reason(
                (n + 1) * self.weights.copies / 10,
                format!("Close to a new star: {}", pairs.join(", ")),
            ));
        }
        if cost == 0 {
            reasons.push(reason(6, "Free"));
        } else if self.spare(cost)
            && !(self.army() > self.me.board_unit_limit && self.me.next_level_xp > 0)
        {
            // With a hero waiting for a place, the extra gold is for the next level.
            reasons.push(reason(2, "Extra gold gives no more interest"));
        } else if self.danger {
            reasons.push(reason(
                3,
                format!("Only {} HP left: look for power", self.me.health),
            ));
        }
        if wanted {
            reasons.push(reason(-6, "Buy the good card first"));
        }
        reasons.push(reason(-1, "Depends on luck"));
        reasons.extend(self.spending(cost));
        Some(Advice {
            action: Action::Reroll,
            reasons,
        })
    }

    fn save(&self) -> Option<Advice> {
        let rules = &self.catalog.rules;
        let now = rules.interest(self.me.gold);
        if self.weights.saving == 0 || now >= rules.interest_max {
            return None;
        }
        let missing = (now + 1) * rules.interest_step - self.me.gold;
        let mut reasons = Vec::new();
        if now > 0 {
            reasons.push(reason(
                (now * self.weights.saving / 10).max(1),
                format!("Interest this round: {now} gold"),
            ));
        }
        if missing <= 5 {
            reasons.push(reason(
                self.weights.saving / 10,
                format!("{missing} gold to the next interest"),
            ));
        }
        (!reasons.is_empty()).then_some(Advice {
            action: Action::Save,
            reasons,
        })
    }

    fn field(&self) -> Option<Advice> {
        let on_board = self.fielded();
        let known = |u: &&Unit| self.hero(u.unit_id).is_some();
        let bench = self.me.bench().filter(known);
        let free = self.me.board_unit_limit - self.heroes(self.me);
        if free > 0 {
            return bench
                .map(|unit| self.why_field(unit, None, &on_board, free))
                .max_by_key(|a| (a.score(), self.fielded_worth(&a.action)));
        }
        // Every weaker hero is tried: the one that costs least gold can be the one that holds an alliance.
        bench
            .flat_map(|unit| {
                let double = on_board.contains(&unit.unit_id);
                let board = self.me.board().filter(known);
                board
                    // A second copy only takes the place of the first one; anything else weakens the alliances.
                    .filter(move |old| !double || old.unit_id == unit.unit_id)
                    .filter(|old| self.worth(old) < self.worth(unit))
                    .map(move |old| (unit, old))
            })
            .map(|(unit, old)| (old, self.why_field(unit, Some(old), &on_board, 0)))
            .max_by_key(|(old, a)| {
                let worth = self.fielded_worth(&a.action);
                (a.score(), Reverse(self.worth(old)), worth)
            })
            .map(|(_, advice)| advice)
    }

    /// Worth of the hero that the advice brings in, to decide between equal scores.
    fn fielded_worth(&self, action: &Action) -> i32 {
        let (Action::Field(id) | Action::Swap(id, _)) = action else {
            return 0;
        };
        let bench = self.me.bench().filter(|u| u.unit_id == *id);
        bench.map(|u| self.worth(u)).max().unwrap_or(0)
    }

    fn why_field(
        &self,
        unit: &Unit,
        out: Option<&Unit>,
        on_board: &BTreeSet<i64>,
        free: i32,
    ) -> Advice {
        let mut reasons = Vec::new();
        if free > 0 {
            reasons.push(reason(8, format!("Free places on the board: {free}")));
            if on_board.contains(&unit.unit_id) {
                reasons.push(reason(-3, "The same hero is on the board already"));
            }
        }
        let stars = unit.stars();
        if let Some(weak) = out {
            let gain = (self.worth(unit) - self.worth(weak)).min(6);
            reasons.push(reason(gain, format!("{stars}-star, board value {gain:+}")));
        } else if stars > 1 {
            reasons.push(reason(2, format!("Already {stars}-star")));
        }
        let mut after = on_board.clone();
        if let Some(weak) = out
            && self
                .me
                .board()
                .filter(|u| u.unit_id == weak.unit_id)
                .count()
                == 1
        {
            after.remove(&weak.unit_id);
        }
        after.insert(unit.unit_id);
        reasons.extend(self.alliances(on_board, &after));
        reasons.extend(self.chance(|side| {
            if let Some(weak) = out
                && let Some(i) = side
                    .heroes
                    .iter()
                    .position(|h| *h == (weak.unit_id, weak.stars()))
            {
                side.heroes.remove(i);
            }
            side.heroes.push((unit.unit_id, stars));
        }));
        Advice {
            action: out.map_or(Action::Field(unit.unit_id), |weak| {
                Action::Swap(unit.unit_id, weak.unit_id)
            }),
            reasons,
        }
    }

    /// Opponents to prepare for: the next one if known, else all.
    fn threat(&self, style: Style) -> Option<Reason> {
        let (heroes, who) = match self.next {
            Some(next) => (next.board().collect::<Vec<_>>(), "The next opponent".into()),
            None => (
                self.foes.iter().flat_map(|p| p.board()).collect(),
                format!("The {} opponents left", self.foes.len()),
            ),
        };
        let known: Vec<_> = heroes.iter().filter_map(|u| self.hero(u.unit_id)).collect();
        let n = known
            .iter()
            .filter(|h| self.catalog.deals(h, style))
            .count();
        let kind = match style {
            Style::Magic => "magic",
            Style::Physical => "physical",
        };
        (n > 0 && n * 2 >= known.len())
            .then(|| reason(3, format!("Much {kind} damage: {who} ({n} heroes)")))
    }

    /// How well an item suits a hero; `None` if the hero cannot carry it.
    fn suits(&self, item: &Item, unit: &Unit) -> Option<Vec<Reason>> {
        let hero = self.hero(unit.unit_id)?;
        let allowed = match item.only {
            Some(Only::Melee) => hero.melee(),
            Some(Only::Ranged) => !hero.melee(),
            None => true,
        };
        if !allowed || item.wants == Wants::None {
            return None;
        }
        let mut out = vec![reason(
            (self.worth(unit) / 3).clamp(0, 5),
            format!("{}, {}-star", hero.name, unit.stars()),
        )];
        out.push(match item.wants {
            Wants::Attack if self.catalog.deals(hero, Style::Physical) => {
                reason(4, "Good fit: hits hard with normal attacks")
            }
            Wants::Ability if self.catalog.deals(hero, Style::Magic) => {
                reason(4, "Good fit: strong ability")
            }
            Wants::Front if hero.melee() => reason(4, "Good fit: stands in front"),
            Wants::Any => reason(2, "Good on any hero"),
            _ => reason(-2, "Not a good fit"),
        });
        if let Some(id) = item.alliance.filter(|a| !hero.alliances.contains(a))
            && let Some(alliance) = self.catalog.alliances.get(&id)
        {
            let n = self
                .catalog
                .count(&self.fielded())
                .get(&id)
                .copied()
                .unwrap_or(0);
            if alliance.level(n + 1) > alliance.level(n) {
                out.push(reason(5, format!("{} alliance is active", alliance.name)));
            }
        }
        Some(out)
    }

    fn slot(&self, unit: &Unit) -> Option<&ItemSlot> {
        let mut slots = self.me.item_slots.iter();
        slots.find(|s| s.assigned_unit_entindex == Some(unit.entindex))
    }

    fn carries(&self, unit: &Unit) -> bool {
        self.slot(unit).is_some()
    }

    /// Item that this hero carries, if it is a known one.
    fn held(&self, unit: &Unit) -> Option<&Item> {
        self.catalog.items.get(&self.slot(unit)?.item_id)
    }

    /// Best carrier without an item, else one whose item is of a lower tier. Heroes in `given` get no second one.
    fn carrier<'u>(
        &self,
        item: &Item,
        board: &[&'u Unit],
        given: &BTreeSet<i64>,
    ) -> Option<(&'u Unit, Vec<Reason>)> {
        let sum = |why: &[Reason]| why.iter().map(|r| r.points).sum::<i32>();
        let fits: Vec<_> = board
            .iter()
            .filter(|u| !given.contains(&u.entindex))
            .filter_map(|u| Some((*u, self.suits(item, u)?)))
            .collect();
        let free = fits.iter().filter(|(u, _)| !self.carries(u));
        if let Some(best) = free.max_by_key(|(_, why)| sum(why)) {
            return Some(best.clone());
        }
        // Only a higher tier, so that two items never take turns.
        fits.into_iter()
            .filter(|(_, why)| sum(why) > 0)
            .filter_map(|(u, mut why)| {
                let old = self.held(u)?;
                why.push(reason(1, format!("Better than {}", old.name)));
                (old.tier < item.tier).then_some((u, why, old.tier))
            })
            .max_by_key(|(_, why, tier)| (sum(why), Reverse(*tier)))
            .map(|(u, why, _)| (u, why))
    }

    /// Items for the heroes that will fight. Items of heroes who sit out are free to move.
    fn equip(&self, board: &[&Unit]) -> Vec<Advice> {
        let idle = |entindex: i64| {
            let mut mine = self.me.units.iter();
            mine.find(|u| u.entindex == entindex)
                .filter(|_| board.iter().all(|u| u.entindex != entindex))
        };
        // A hero who is still on the bench gets its item once it is in: until then a copy of the same name on the board
        // would be mistaken for it.
        let here: Vec<_> = board
            .iter()
            .copied()
            .filter(|u| u.position.y >= 0)
            .collect();
        let mut given = BTreeSet::new();
        let mut free: Vec<_> = self
            .me
            .item_slots
            .iter()
            .filter_map(|s| {
                let owner = match s.assigned_unit_entindex {
                    Some(entindex) => Some(idle(entindex)?),
                    None => None,
                };
                Some((self.catalog.items.get(&s.item_id)?, owner))
            })
            .collect();
        free.sort_by_key(|(item, _)| Reverse(item.tier));
        let mut out = Vec::new();
        for (item, owner) in free {
            let Some((unit, mut reasons)) = self.carrier(item, &here, &given) else {
                continue;
            };
            reasons.extend(item.against.and_then(|s| self.threat(s)));
            if let Some(owner) = owner {
                let name = self.catalog.hero(owner.unit_id);
                reasons.push(reason(1, format!("{name} sits out and does not use it")));
            }
            // Even a hero it does not suit is better than nobody.
            let sum: i32 = reasons.iter().map(|r| r.points).sum();
            if sum <= 0 {
                reasons.push(reason(1 - sum, "Nobody uses it yet"));
            }
            given.insert(unit.entindex);
            out.push(Advice {
                action: Action::Equip(item.id, unit.unit_id),
                reasons,
            });
        }
        out
    }

    /// Heroes on the board and the bench, without an Underlord.
    fn army(&self) -> i32 {
        let mine = self.me.units.iter();
        let n = mine.filter(|u| self.hero(u.unit_id).is_some()).count();
        i32::try_from(n).unwrap_or(i32::MAX)
    }

    /// Heroes on the board. An Underlord or a barricade takes no place of a hero.
    fn heroes(&self, player: &Player) -> i32 {
        let n = player
            .board()
            .filter(|u| self.hero(u.unit_id).is_some())
            .count();
        i32::try_from(n).unwrap_or(i32::MAX)
    }

    fn lead(&self) -> Vec<Advice> {
        if !self.mine.can_select_underlord {
            return Vec::new();
        }
        let front = self
            .me
            .board()
            .filter_map(|u| self.hero(u.unit_id))
            .filter(|h| h.melee())
            .count();
        let back = usize::try_from(self.heroes(self.me)).unwrap_or(0) - front;
        let offers = self.mine.underlord_picker_offering.iter();
        offers
            .filter_map(|o| Some((o, self.catalog.underlords.get(&o.underlord_id)?)))
            .map(|(offer, lord)| {
                let mut reasons = vec![match lord.role {
                    Role::Front if front <= back => {
                        reason(5, format!("Weak front row (only {front}): takes the hits"))
                    }
                    Role::Front => reason(-1, format!("Front row already has {front}")),
                    Role::Back if front > back => {
                        reason(5, format!("Strong front row ({front}): adds damage"))
                    }
                    Role::Back => reason(-1, format!("You need a front row first (only {front})")),
                    Role::Support => reason(3, "Helps any team"),
                }];
                if lord.builds.get(offer.build_id).is_some_and(|b| b.heals) {
                    reasons.push(if self.me.health <= 2 * DANGER {
                        reason(3, format!("Heals, and you have {} HP left", self.me.health))
                    } else {
                        reason(1, "Heals")
                    });
                }
                Advice {
                    action: Action::Lead(offer.underlord_id, offer.build_id),
                    reasons,
                }
            })
            .collect()
    }

    fn take(&self) -> Vec<Advice> {
        let Some(reward) = &self.mine.oldest_unclaimed_reward else {
            return Vec::new();
        };
        let board: Vec<_> = self.me.board().collect();
        let have: BTreeSet<_> = self.me.item_slots.iter().map(|s| s.item_id).collect();
        reward
            .choices
            .iter()
            .filter(|c| c.available != Some(false))
            .filter_map(|c| self.catalog.items.get(&c.item_id))
            .map(|item| {
                let mut reasons = vec![reason(item.tier * 2, format!("Tier {} item", item.tier))];
                if let Some((unit, why)) = self.carrier(item, &board, &BTreeSet::new()) {
                    let points = why.iter().map(|r| r.points).sum::<i32>();
                    reasons.push(reason(
                        points,
                        format!("Best on: {}", self.catalog.hero(unit.unit_id)),
                    ));
                } else if item.wants == Wants::None {
                    reasons.push(reason(1, "Works without a hero"));
                } else {
                    reasons.push(reason(-3, "No hero can use it yet"));
                }
                reasons.extend(item.against.and_then(|s| self.threat(s)));
                if have.contains(&item.id) {
                    reasons.push(reason(-2, "You already have one"));
                }
                Advice {
                    action: Action::Take(item.id),
                    reasons,
                }
            })
            .collect()
    }

    /// The board once the recommended hero is on it.
    fn board_after(&self, field: Option<&Advice>) -> Vec<&Unit> {
        let (new, old) = match field.map(|a| &a.action) {
            Some(Action::Field(new)) => (Some(*new), None),
            Some(Action::Swap(new, old)) => (Some(*new), Some(*old)),
            _ => (None, None),
        };
        let mut units: Vec<_> = self.me.board().collect();
        if let Some(i) = old.and_then(|o| {
            let same = units.iter().enumerate().filter(|(_, u)| u.unit_id == o);
            // Of two equal ones, the one with the weaker item leaves.
            same.min_by_key(|(_, u)| (u.stars(), self.held(u).map_or(0, |i| i.tier)))
                .map(|(i, _)| i)
        }) {
            units.remove(i);
        }
        units.extend(
            self.me
                .bench()
                .filter(|u| Some(u.unit_id) == new)
                .max_by_key(|u| u.stars()),
        );
        units
    }

    /// The own state once the recommended hero is on the board.
    fn ready(&self, field: Option<&Advice>) -> Player {
        let board: BTreeSet<_> = self.board_after(field).iter().map(|u| u.entindex).collect();
        let mut ready = self.me.clone();
        for unit in &mut ready.units {
            if !board.contains(&unit.entindex) {
                unit.position.y = -1;
            } else if unit.position.y < 0 {
                unit.position.y = 0;
            }
        }
        ready
    }

    /// Best cells for these heroes.
    fn place(&self, units: &[&Unit]) -> Option<Advice> {
        let plan = plan(self.catalog, units, self.rival())?;
        if !plan.spots.iter().any(Spot::moves) {
            return None;
        }
        let first = (plan.gain / 15).clamp(1, 7);
        let reasons = (0..)
            .zip(plan.why)
            .map(|(i, text)| reason(if i == 0 { first } else { 1 }, text))
            .collect();
        Some(Advice {
            action: Action::Place(plan.spots),
            reasons,
        })
    }
}

/// Whether a purchase develops an owned hero or introduces a new one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickKind {
    /// Develop an owned hero.
    Upgrade,
    /// Introduce a new hero.
    Pivot,
}

/// What buying a hero from the shop would do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pick {
    /// Shop place, counted from 1.
    pub place: usize,
    /// Hero.
    pub hero: i64,
    /// Price.
    pub cost: i32,
    /// There is gold for it.
    pub affordable: bool,
    /// Gold and bench capacity allow this purchase now.
    pub actionable: bool,
    /// Buying an existing hero or completing stars.
    pub kind: PickKind,
    /// Existing board hero that would move off the board, if a new hero is a better fit.
    pub replaces: Option<i64>,
    /// The hero would change the board right away.
    pub used: bool,
    /// Win chance without and with the hero in percent, against the next opponent, once the hero recommended from the
    /// bench is in. `None` without a trained model.
    pub next: Option<(i32, i32)>,
    /// The same on average against everybody still in.
    pub all: Option<(i32, i32)>,
    /// Best cell.
    pub cell: Option<Cell>,
    /// Name, heroes with this one, heroes needed for the next level, and whether it is active.
    pub alliances: Vec<(String, usize, Option<usize>, bool)>,
    /// Reasons for and against.
    pub reasons: Vec<Reason>,
}

/// Compare all heroes in the shop, for the board after the hero recommended from the bench is in.
#[must_use]
pub fn picks(
    catalog: &Catalog,
    game: &Match,
    slot: u32,
    strategy: Strategy,
    model: Option<&Model>,
) -> Vec<Pick> {
    if game.gate() != (Gate::Open { me: slot }) {
        return Vec::new();
    }
    let (Some(me), Some(mine)) = (game.player(slot), game.mine()) else {
        return Vec::new();
    };
    let Some(decision) = strategy_for(catalog, game, slot, strategy) else {
        return Vec::new();
    };
    let strategy = decision.active;
    let now = Table::new(catalog, game, me, mine, strategy, model);
    let ready = now.ready(now.field().filter(|a| a.score() > 0).as_ref());
    let table = Table::new(catalog, game, &ready, mine, strategy, model);
    (1..)
        .zip(&mine.shop_units)
        .filter_map(|(place, card)| table.pick(place, card))
        .collect()
}

/// Chance to win the next fight in percent, once there is a trained model.
#[must_use]
pub fn next_fight(catalog: &Catalog, game: &Match, slot: u32, model: &Model) -> Option<i32> {
    if game.gate() != (Gate::Open { me: slot }) {
        return None;
    }
    let me = game.player(slot)?;
    let next = game.player(me.opponent_player_slot?)?;
    let table = Table::new(catalog, game, me, game.mine()?, Strategy::default(), None);
    table.win(model, &Lineup::of(me), &[next])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::feed::{ItemSlot, Payload};
    use crate::sample;

    fn cards(payload: &Payload, strategy: Strategy) -> Vec<Advice> {
        let catalog = Catalog::shipped().unwrap();
        let mut game = Match::default();
        game.update(payload);
        advise(&catalog, &game, 1, strategy, None)
    }

    fn me(payload: &mut Payload) -> &mut Player {
        payload.block[0].data[0]
            .public_player_state
            .as_mut()
            .unwrap()
    }

    fn mine(payload: &mut Payload) -> &mut Private {
        payload.block[0].data[8]
            .private_player_state
            .as_mut()
            .unwrap()
    }

    fn find(cards: &[Advice], want: impl Fn(&Action) -> bool) -> Option<&Advice> {
        cards.iter().find(|a| want(&a.action))
    }

    #[test]
    fn preparing_covers_the_board_the_items_and_the_shop() {
        let cards = cards(&sample::shop(), Strategy::Balanced);
        assert!(find(&cards, |a| *a == Action::Field(4)).is_some());
        assert!(find(&cards, |a| *a == Action::Buy(1, 20)).is_some());
        let place = find(&cards, |a| matches!(a, Action::Place(_))).unwrap();
        let Action::Place(spots) = &place.action else {
            unreachable!()
        };
        // The hero from the bench is part of the plan, and the mage leaves the front.
        assert!(spots.iter().any(|s| s.hero == 4 && s.from.is_none()));
        assert!(spots.iter().any(|s| s.hero == 13 && s.to.1 <= 1));
        assert!(find(&cards, |a| matches!(a, Action::Equip(10103, 20 | 81))).is_some());
        assert!(cards.is_sorted_by_key(|a| Reverse(a.score())));
        assert!(cards.iter().all(|a| !a.reasons.is_empty()));
    }

    #[test]
    fn during_the_fight_only_the_shop_and_the_gold_matter() {
        let cards = cards(&sample::fight(), Strategy::Balanced);
        assert_ne!(cards, []);
        assert!(cards.iter().all(|a| matches!(
            a.action,
            Action::Buy(..) | Action::BuyXp(_) | Action::Reroll | Action::Save
        )));
    }

    #[test]
    fn a_reward_comes_first_and_every_option_is_compared() {
        let cards = cards(&sample::after_fight(), Strategy::Balanced);
        assert_eq!(cards.len(), 3);
        assert!(cards.iter().all(|a| matches!(a.action, Action::Take(_))));
    }

    #[test]
    fn nothing_unaffordable_is_recommended_and_a_full_bench_only_takes_upgrades() {
        let mut poor = sample::shop();
        me(&mut poor).gold = 0;
        assert!(cards(&poor, Strategy::Tempo).iter().all(|a| !matches!(
            a.action,
            Action::Buy(..) | Action::BuyXp(_) | Action::Reroll
        )));

        let mut full = sample::shop();
        let extra = me(&mut full).units[5].clone();
        me(&mut full).units.extend(vec![extra; 6]);
        for card in cards(&full, Strategy::Tempo) {
            assert!(!matches!(card.action, Action::Buy(place, _) if place != 1));
        }
    }

    /// A board of `on` and a bench of `off`: hero and stars.
    fn army(payload: &mut Payload, on: &[(i64, u32)], off: &[(i64, u32)]) {
        let me = me(payload);
        let unit = me.units[0].clone();
        let all = on.iter().map(|u| (u, 0)).chain(off.iter().map(|u| (u, -1)));
        me.units = (0..)
            .zip(all)
            .map(|(x, ((unit_id, rank), y))| Unit {
                entindex: i64::from(x) + 1,
                unit_id: *unit_id,
                position: Position { x: x % 8, y },
                rank: *rank,
                ..unit.clone()
            })
            .collect();
        me.item_slots.clear();
    }

    #[test]
    fn auto_priority_reacts_to_state_and_manual_override() {
        let catalog = Catalog::shipped().unwrap();
        let mut payload = sample::shop();
        let check = |payload: &Payload, requested| {
            let mut game = Match::default();
            game.update(payload);
            strategy_for(&catalog, &game, 1, requested).unwrap().active
        };
        assert_eq!(check(&payload, Strategy::Auto), Strategy::Upgrades);
        me(&mut payload).health = 25;
        assert_eq!(check(&payload, Strategy::Auto), Strategy::Tempo);
        assert_eq!(check(&payload, Strategy::Economy), Strategy::Economy);
        me(&mut payload).health = 94;
        mine(&mut payload).shop_units.clear();
        me(&mut payload).board_unit_limit = 6;
        assert_eq!(check(&payload, Strategy::Auto), Strategy::Tempo);
        army(
            &mut payload,
            &[(20, 1), (81, 1), (13, 1), (27, 1), (52, 1)],
            &[],
        );
        me(&mut payload).board_unit_limit = 5;
        me(&mut payload).gold = 20;
        assert_eq!(check(&payload, Strategy::Auto), Strategy::Economy);
        me(&mut payload).health = 45;
        me(&mut payload).lose_streak = 2;
        assert_eq!(check(&payload, Strategy::Auto), Strategy::Tempo);
        me(&mut payload).lose_streak = 0;
        assert_eq!(check(&payload, Strategy::Auto), Strategy::Balanced);
        let mut game = Match::default();
        assert!(strategy_for(&catalog, &game, 1, Strategy::Auto).is_none());
        for e in &mut payload.block[0].data {
            if let Some(p) = &mut e.public_player_state
                && p.player_slot == 2
            {
                p.is_human_player = Some(true);
            }
        }
        game.update(&payload);
        assert!(strategy_for(&catalog, &game, 1, Strategy::Auto).is_none());
        assert!(strategy_for(&catalog, &game, 1, Strategy::Tempo).is_none());
    }

    #[test]
    fn a_full_bench_names_what_to_sell_for_a_better_hero() {
        let sale = |bench: &[(i64, u32)], gold: i32| {
            let mut payload = sample::shop();
            let board = [(125, 1), (81, 3), (13, 3), (27, 3), (5, 3)];
            army(&mut payload, &board, bench);
            me(&mut payload).gold = gold;
            mine(&mut payload).shop_units.drain(..3);
            cards(&payload, Strategy::Tempo)
                .into_iter()
                .find(|a| matches!(a.action, Action::Sell(..)))
                .map(|a| a.action)
        };
        // Pairs that are being collected. Axe costs five and beats the 1-star Snapfire on the board.
        let mut bench = [4, 4, 9, 9, 31, 31, 2, 2].map(|id| (id, 1));
        assert_eq!(sale(&bench, 35), None);
        // Now one of them is single.
        bench[7] = (4, 1);
        assert_eq!(sale(&bench, 35), Some(Action::Sell(2, 1, 1)));
        // With a place on the bench, or without the gold, nothing is sold.
        assert_eq!(sale(&bench[1..], 35), None);
        assert_eq!(sale(&bench, 3), None);
    }

    #[test]
    fn selling_can_pay_for_a_star() {
        let mut payload = sample::shop();
        me(&mut payload).gold = 0;
        mine(&mut payload).shop_units.truncate(1);
        // Slardar costs one, and Tidehunter is the only hero nobody needs.
        let board = [(20, 1), (81, 1), (13, 1), (27, 1), (1, 1)];
        army(&mut payload, &board, &[(20, 1), (52, 1)]);
        let sale = |p: &Payload| {
            find(&cards(p, Strategy::Balanced), |a| {
                *a == Action::Sell(52, 1, 20)
            })
            .is_some()
        };
        assert!(sale(&payload));
        me(&mut payload).units[6].can_be_sold = false;
        assert!(!sale(&payload));
    }

    #[test]
    fn a_level_is_only_advised_when_it_gives_a_place() {
        let level = |level: i32, limit: i32| {
            let mut payload = sample::shop();
            let me = me(&mut payload);
            (me.level, me.board_unit_limit, me.xp, me.next_level_xp) = (level, limit, 0, 1);
            mine(&mut payload).shop_units.clear();
            find(&cards(&payload, Strategy::Tempo), |a| {
                matches!(a, Action::BuyXp(_))
            })
            .is_some()
        };
        assert!(!level(1, 3) && !level(2, 3));
        assert!(level(3, 3));
        // An extra place, as seen in a recording.
        assert!(level(4, 5));
    }

    #[test]
    fn alliances_count_what_will_be_on_the_board() {
        // Five strong heroes: a single Axe would stay on the bench.
        let mut payload = sample::shop();
        let board = [(20, 3), (81, 3), (13, 3), (27, 3), (52, 3)];
        army(&mut payload, &board, &[]);
        let catalog = Catalog::shipped().unwrap();
        let mut game = Match::default();
        game.update(&payload);
        let all = picks(&catalog, &game, 1, Strategy::Balanced, None);
        for pick in all.iter().filter(|p| p.hero != 20) {
            assert!(!pick.used);
            let texts = pick.reasons.iter().map(|r| &r.text);
            assert_eq!(texts.filter(|t| t.contains("alliance")).count(), 0);
        }
    }

    #[test]
    fn second_copies_fill_free_places_and_better_ones_replace() {
        let fielded = |on: &[(i64, u32)], off: &[(i64, u32)]| {
            let mut payload = sample::shop();
            army(&mut payload, on, off);
            cards(&payload, Strategy::Balanced)
                .into_iter()
                .map(|a| a.action)
                .find(|a| matches!(a, Action::Field(_) | Action::Swap(..)))
        };
        let four = [(20, 1), (81, 1), (13, 1), (27, 1)];
        assert_eq!(fielded(&four, &[(20, 1)]), Some(Action::Field(20)));
        // Another hero is better than a second copy.
        assert_eq!(fielded(&four, &[(20, 1), (52, 1)]), Some(Action::Field(52)));
        let five = [(20, 1), (81, 1), (13, 1), (27, 1), (52, 1)];
        assert_eq!(fielded(&five, &[(20, 1)]), None);
        assert_eq!(fielded(&five, &[(20, 2)]), Some(Action::Swap(20, 20)));
    }

    #[test]
    fn the_order_of_the_heroes_does_not_hide_a_swap() {
        // Legion Commander and Storm Spirit cost the same; with Dragon Knight only one of them makes an alliance.
        let mut board = [(5, 1), (10, 1), (16, 1)];
        let catalog = Catalog::shipped().unwrap();
        let id = |name: &str| {
            *catalog
                .heroes
                .iter()
                .find(|(_, h)| h.name == name)
                .unwrap()
                .0
        };
        let names = ["Legion Commander", "Lifestealer", "Storm Spirit"];
        for (place, name) in board.iter_mut().zip(names) {
            place.0 = id(name);
        }
        let new = id("Dragon Knight");
        let storm = board[2].0;
        for _ in 0..3 {
            board.rotate_left(1);
            let mut payload = sample::shop();
            army(&mut payload, &board, &[(new, 1)]);
            me(&mut payload).board_unit_limit = 3;
            let cards = cards(&payload, Strategy::Tempo);
            assert!(find(&cards, |a| *a == Action::Swap(new, storm)).is_some());
        }
    }

    #[test]
    fn shop_pivot_considers_all_board_replacements_instead_of_only_cheapest() {
        let catalog = Catalog::shipped().unwrap();
        let id = |name: &str| {
            *catalog
                .heroes
                .iter()
                .find(|(_, h)| h.name == name)
                .unwrap()
                .0
        };
        let new = id("Dragon Knight");
        let storm = id("Storm Spirit");
        let mut board = [
            (id("Legion Commander"), 1),
            (id("Lifestealer"), 1),
            (storm, 1),
        ];
        for _ in 0..3 {
            let mut payload = sample::shop();
            army(&mut payload, &board, &[]);
            me(&mut payload).board_unit_limit = 3;
            mine(&mut payload).shop_units = vec![ShopUnit {
                unit_id: new,
                gold_cost: catalog.heroes[&new].cost,
                ..ShopUnit::default()
            }];
            let mut game = Match::default();
            game.update(&payload);
            let options = picks(&catalog, &game, 1, Strategy::Tempo, None);
            let pick = &options[0];
            assert!(pick.actionable && pick.used && pick.kind == PickKind::Pivot);
            assert_eq!(pick.replaces, Some(storm));
            assert!(pick.cell.is_some());
            board.rotate_left(1);
        }
    }

    #[test]
    fn the_shop_is_judged_after_the_recommended_swap() {
        // A 3-star hero comes in for the only weak one, so a single Axe would beat nobody.
        let mut payload = sample::shop();
        let board = [(125, 1), (81, 3), (13, 3), (27, 3), (5, 3)];
        army(&mut payload, &board, &[(4, 3)]);
        let catalog = Catalog::shipped().unwrap();
        let mut game = Match::default();
        game.update(&payload);
        let axe = |game: &Match| {
            let all = picks(&catalog, game, 1, Strategy::Balanced, None);
            all.into_iter().find(|p| p.hero == 1).unwrap().used
        };
        assert!(!axe(&game));
        me(&mut payload).units.pop();
        let mut game = Match::default();
        game.update(&payload);
        assert!(axe(&game));
    }

    #[test]
    fn the_cell_of_a_second_copy_is_its_own() {
        let mut payload = sample::shop();
        army(&mut payload, &[(20, 1), (1, 1)], &[]);
        mine(&mut payload).shop_units.drain(..3);
        let catalog = Catalog::shipped().unwrap();
        let mut game = Match::default();
        game.update(&payload);
        let pick = picks(&catalog, &game, 1, Strategy::Balanced, None).remove(0);
        let two = Unit {
            unit_id: 1,
            position: Position { x: 0, y: -1 },
            ..Unit::default()
        };
        let mut units: Vec<_> = game.player(1).unwrap().board().collect();
        units.push(&two);
        let plan = plan(&catalog, &units, game.player(2)).unwrap();
        let own = plan.spots.iter().find(|s| s.from.is_none()).unwrap();
        assert_eq!((pick.hero, pick.cell), (1, Some(own.to)));
    }

    #[test]
    fn a_free_reroll_waits_for_the_cards_that_make_a_star() {
        let mut payload = sample::fight();
        let mut card = mine(&mut payload).shop_units[1].clone();
        card.unit_id = 52;
        mine(&mut payload).shop_units = vec![card.clone(), card];
        mine(&mut payload).reroll_cost = Some(0);
        for strategy in Strategy::ALL {
            let cards = cards(&payload, strategy);
            let at = |want: fn(&Action) -> bool| cards.iter().position(|a| want(&a.action));
            let buy = at(|a| matches!(a, Action::Buy(_, 52))).unwrap();
            assert!(at(|a| *a == Action::Reroll).is_none_or(|reroll| reroll > buy));
        }
    }

    #[test]
    fn cards_that_need_more_bench_places_than_there_are_get_no_promise() {
        let promised = |bench: &[(i64, u32)]| {
            let mut payload = sample::fight();
            let board = [(20, 1), (81, 1), (13, 1), (27, 1), (5, 1)];
            army(&mut payload, &board, bench);
            let mut card = mine(&mut payload).shop_units[1].clone();
            card.unit_id = 52;
            mine(&mut payload).shop_units = vec![card; 3];
            let cards = cards(&payload, Strategy::Balanced);
            let mut reasons = cards.iter().flat_map(|a| &a.reasons);
            reasons.any(|r| r.text.contains("all 3 cards"))
        };
        let bench = [4, 4, 9, 9, 31, 31, 2].map(|id| (id, 1));
        assert!(!promised(&bench));
        assert!(promised(&bench[..6]));
    }

    #[test]
    fn a_reroll_does_not_throw_away_a_wanted_card() {
        let reroll = |card: i64, copies: &[(i64, u32)], health: i32| {
            let mut payload = sample::fight();
            let board = [(81, 3), (13, 3), (27, 3), (5, 3), (125, 3)];
            army(&mut payload, &board, copies);
            me(&mut payload).health = health;
            let mut shown = mine(&mut payload).shop_units[1].clone();
            (shown.unit_id, shown.gold_cost) = (card, 1);
            mine(&mut payload).shop_units = vec![shown];
            let cards = cards(&payload, Strategy::Upgrades);
            find(&cards, |a| *a == Action::Reroll).cloned()
        };
        let blocked = |a: Option<Advice>| {
            a.is_none_or(|a| a.reasons.iter().any(|r| r.text.contains("good card first")))
        };
        // The seventh copy of Slardar, while two copies of Tusk would make the reroll look good.
        let bench = [(20, 2), (20, 2), (4, 1), (4, 1)];
        assert!(blocked(reroll(20, &bench, 90)));
        // A hero who helps nothing but gets the point for low health.
        let catalog = Catalog::shipped().unwrap();
        let useless: Vec<_> = catalog
            .heroes
            .keys()
            .filter(|id| !blocked(reroll(**id, &bench, 90)))
            .collect();
        assert_ne!(useless, Vec::<&i64>::new());
        for id in useless {
            assert!(!blocked(reroll(*id, &bench, 10)), "{}", catalog.hero(*id));
        }
        // Lich would only sit on the bench, also when every card gets a point for low health.
        assert!(!blocked(reroll(52, &bench, 90)));
        assert!(!blocked(reroll(52, &bench, 10)));
    }

    #[test]
    fn close_to_a_star_means_one_card() {
        let close = |bench: &[(i64, u32)]| {
            let mut payload = sample::fight();
            army(&mut payload, &[(81, 1)], bench);
            mine(&mut payload).shop_units.clear();
            let cards = cards(&payload, Strategy::Upgrades);
            let mut reasons = cards.iter().flat_map(|a| &a.reasons);
            reasons.any(|r| r.text.contains("Close to a new star"))
        };
        assert!(close(&[(20, 1), (20, 1)]));
        assert!(!close(&[(20, 2), (20, 2)]));
        assert!(!close(&[(20, 2), (20, 2), (20, 1)]));
        assert!(close(&[(20, 2), (20, 2), (20, 1), (20, 1)]));
    }

    #[test]
    fn savings_above_the_most_interest_go_into_a_level() {
        let mut payload = sample::fight();
        let board = [(81, 1), (13, 1), (27, 1), (5, 1), (125, 1)];
        army(&mut payload, &board, &[(20, 1), (4, 1)]);
        mine(&mut payload).shop_units.clear();
        let me = me(&mut payload);
        (me.gold, me.xp, me.next_level_xp) = (50, 0, 20);
        let first = |p: &Payload| {
            cards(p, Strategy::Economy)
                .first()
                .map(|a| a.action.clone())
        };
        assert_eq!(first(&payload), Some(Action::BuyXp(20)));
        let level = cards(&payload, Strategy::Economy).swap_remove(0);
        assert!(
            level
                .reasons
                .iter()
                .any(|r| r.points == 2 && r.text.starts_with("Extra gold"))
        );
        assert!(level.reasons.iter().all(|r| r.points >= 0), "{level:?}");
        // Not at the cost of interest.
        super::tests::me(&mut payload).gold = 39;
        assert_ne!(first(&payload), Some(Action::BuyXp(20)));
    }

    #[test]
    fn following_the_tips_comes_to_an_end() {
        let catalog = Catalog::shipped().unwrap();
        let heroes: Vec<_> = catalog.heroes.keys().copied().collect();
        let items: Vec<_> = catalog.items.keys().copied().collect();
        let mut seed = 7_u64;
        let mut roll = |sides: usize| {
            seed = seed
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695);
            usize::try_from((seed >> 33) % sides as u64).unwrap()
        };
        for state in 0..150 {
            let mut payload = sample::shop();
            mine(&mut payload).shop_units.clear();
            // Few kinds of heroes, so that copies are common.
            let kinds = [(); 6].map(|()| heroes[roll(heroes.len())]);
            let mut some = |n: usize| -> Vec<(i64, u32)> {
                (0..n)
                    .map(|_| {
                        (
                            kinds[roll(6)],
                            1 + u32::from(roll(3) == 0) + u32::from(roll(9) == 0),
                        )
                    })
                    .collect()
            };
            let (on, off) = (some(1 + state % 6), some(state % 8));
            army(&mut payload, &on, &off);
            let me = me(&mut payload);
            (me.gold, me.board_unit_limit) = (0, 6);
            let units: Vec<_> = me.units.iter().map(|u| u.entindex).collect();
            me.item_slots = (0..5)
                .map(|_| ItemSlot {
                    item_id: items[roll(items.len())],
                    assigned_unit_entindex: units.get(roll(units.len() * 2)).copied(),
                })
                .collect();
            let me = super::tests::me;
            let mut steps = 0;
            loop {
                let next = cards(&payload, Strategy::ALL[state % 4])
                    .into_iter()
                    .find(|a| {
                        matches!(
                            a.action,
                            Action::Field(_) | Action::Swap(..) | Action::Equip(..)
                        )
                    });
                let Some(next) = next else { break };
                steps += 1;
                assert!(steps < 40, "state {state} never settles: {next:?}");
                follow(me(&mut payload), &next, &catalog);
            }
        }
    }

    /// Do what a tip about the own heroes says.
    fn follow(me: &mut Player, tip: &Advice, catalog: &Catalog) {
        let find = |me: &Player, id: i64, bench: bool, best: bool| {
            let units = me.units.iter().enumerate();
            let there = units.filter(|(_, u)| u.unit_id == id && (u.position.y < 0) == bench);
            let stars = |(_, u): &(usize, &Unit)| if best { u.rank } else { 9 - u.rank };
            there.max_by_key(stars).unwrap().0
        };
        match tip.action {
            Action::Field(new) => {
                let new = find(me, new, true, true);
                me.units[new].position.y = 0;
            }
            Action::Swap(new, old) => {
                let (new, old) = (find(me, new, true, true), find(me, old, false, false));
                me.units[new].position.y = 0;
                me.units[old].position.y = -1;
            }
            Action::Equip(item, hero) => {
                // Of two copies, the one without an item or with the weaker one; the tip names the old item.
                let holds = |u: &&Unit| {
                    let mut slots = me.item_slots.iter();
                    let slot = slots.find(|s| s.assigned_unit_entindex == Some(u.entindex));
                    slot.map_or(0, |s| catalog.items[&s.item_id].tier)
                };
                let on_board = |u: &&Unit| u.unit_id == hero && u.position.y >= 0;
                let to = me.units.iter().filter(on_board).min_by_key(holds);
                let to = to.unwrap().entindex;
                let fights = |e: Option<i64>| me.board().any(|u| Some(u.entindex) == e);
                // One that nobody on the board carries, else the one of the hero that the tip names.
                let named = |e: Option<i64>| {
                    let owner = me.units.iter().find(|u| Some(u.entindex) == e);
                    owner.is_some_and(|u| {
                        let text = format!("{} sits out", catalog.hero(u.unit_id));
                        tip.reasons.iter().any(|r| r.text.starts_with(&text))
                    })
                };
                let slots = me.item_slots.iter().enumerate();
                let (from, _) = slots
                    .filter(|(_, s)| s.item_id == item)
                    .min_by_key(|(_, s)| {
                        let e = s.assigned_unit_entindex;
                        (!named(e), fights(e))
                    })
                    .unwrap();
                for slot in &mut me.item_slots {
                    if slot.assigned_unit_entindex == Some(to) {
                        slot.assigned_unit_entindex = None;
                    }
                }
                me.item_slots[from].assigned_unit_entindex = Some(to);
            }
            _ => unreachable!(),
        }
    }

    #[test]
    fn a_better_item_replaces_a_weaker_one() {
        let catalog = Catalog::shipped().unwrap();
        let of = |tier: i32| {
            let mut items = catalog.items.values();
            let any = |i: &&Item| i.tier == tier && i.wants == Wants::Any && i.only.is_none();
            let fits = |i: &&Item| i.tier == tier && i.wants == Wants::Front && i.only.is_none();
            items
                .clone()
                .find(any)
                .or_else(|| items.find(fits))
                .unwrap()
                .id
        };
        let given = |new: u32, old: u32| {
            let mut payload = sample::shop();
            army(&mut payload, &[(20, 2)], &[]);
            mine(&mut payload).shop_units.clear();
            let slot = |item_id, assigned_unit_entindex| ItemSlot {
                item_id,
                assigned_unit_entindex,
            };
            me(&mut payload).item_slots = vec![slot(new, None), slot(old, Some(1))];
            let cards = cards(&payload, Strategy::Balanced);
            find(&cards, |a| matches!(a, Action::Equip(..))).map(|a| a.action.clone())
        };
        let (strong, weak) = (of(4), of(1));
        assert_eq!(given(strong, weak), Some(Action::Equip(strong, 20)));
        assert_eq!(given(weak, strong), None);
        assert_eq!(given(weak, weak), None);
    }

    #[test]
    fn an_item_nobody_uses_goes_to_somebody() {
        let mut payload = sample::shop();
        army(&mut payload, &[(20, 1), (4, 1)], &[]);
        let catalog = Catalog::shipped().unwrap();
        let item = catalog
            .items
            .values()
            .find(|i| i.name == "Void Stone")
            .unwrap()
            .id;
        me(&mut payload).item_slots = vec![ItemSlot {
            item_id: item,
            assigned_unit_entindex: None,
        }];
        let cards = cards(&payload, Strategy::Balanced);
        assert!(find(&cards, |a| matches!(a, Action::Equip(..))).is_some());
    }

    #[test]
    fn items_go_to_heroes_who_fight() {
        let mut payload = sample::shop();
        // Heroes 1 to 5 on the board, hero 6 on the bench: it comes in for the weakest.
        let board = [(20, 2), (81, 2), (13, 2), (27, 2), (52, 1)];
        army(&mut payload, &board, &[(4, 3), (9, 1)]);
        let slot = |entindex| ItemSlot {
            item_id: 10103,
            assigned_unit_entindex: entindex,
        };
        me(&mut payload).item_slots = vec![slot(None), slot(Some(7)), slot(Some(5))];
        mine(&mut payload).shop_units.clear();
        let cards = cards(&payload, Strategy::Balanced);
        assert!(find(&cards, |a| *a == Action::Swap(4, 52)).is_some());
        let equipped: Vec<_> = cards
            .iter()
            .filter_map(|a| match a.action {
                Action::Equip(_, hero) => Some(hero),
                _ => None,
            })
            .collect();
        // The one on the bench and the one that leaves give theirs up, and nobody gets two.
        assert_eq!(equipped.len(), 3);
        assert!(!equipped.contains(&52) && !equipped.contains(&9));
        assert_eq!(equipped.iter().collect::<BTreeSet<_>>().len(), 3);
    }

    #[test]
    fn the_last_opponent_does_not_have_to_be_named() {
        let mut payload = sample::shop();
        for entry in &mut payload.block[0].data {
            if let Some(p) = &mut entry.public_player_state {
                p.opponent_player_slot = None;
                p.final_place = u32::from(p.player_slot > 2) * p.player_slot;
            }
        }
        let place = |p: &Payload| {
            let cards = cards(p, Strategy::Balanced);
            find(&cards, |a| matches!(a, Action::Place(_))).cloned()
        };
        let unnamed = place(&payload);
        me(&mut payload).opponent_player_slot = Some(2);
        assert!(unnamed.is_some());
        assert_eq!(unnamed, place(&payload));
    }

    #[test]
    fn an_upgrade_in_the_shop_is_bought_before_rerolling() {
        let mut payload = sample::fight();
        let reroll = |p: &Payload| {
            find(&cards(p, Strategy::Upgrades), |a| *a == Action::Reroll).map_or(0, Advice::score)
        };
        assert_eq!(reroll(&payload), 0);
        mine(&mut payload).shop_units.clear();
        assert!(reroll(&payload) > 0);
    }

    #[test]
    fn two_cards_that_complete_a_hero_together_are_named() {
        let mut payload = sample::fight();
        let mut card = mine(&mut payload).shop_units[1].clone();
        card.unit_id = 52;
        mine(&mut payload).shop_units = vec![card.clone(), card];
        let named = |p: &Payload| {
            cards(p, Strategy::Balanced)
                .iter()
                .flat_map(|a| &a.reasons)
                .filter(|r| r.text.contains("all 2 cards"))
                .count()
        };
        assert_eq!(named(&payload), 2);
        me(&mut payload).gold = 3;
        assert_eq!(named(&payload), 0);
    }

    #[test]
    fn picks_show_a_percentage_only_with_a_model_and_only_for_what_changes_the_board() {
        let catalog = Catalog::shipped().unwrap();
        let mut game = Match::default();
        game.update(&sample::shop());
        let all = picks(&catalog, &game, 1, Strategy::Balanced, None);
        assert_eq!(all.len(), 4);
        assert!(all.iter().all(|p| p.next.is_none() && p.all.is_none()));

        // A model that only looks at what the board is worth.
        let mut weights = vec![0.0; 4 + catalog.alliances.len() + catalog.heroes.len()];
        weights[0] = 1.0;
        let model = Model {
            build: catalog.build.clone(),
            weights,
            matches: 4,
            fights: 1,
            right: 1.0,
            simple: 0.0,
        };
        let all = picks(&catalog, &game, 1, Strategy::Balanced, Some(&model));
        for pick in &all {
            let ((before, after), (b, a)) = (pick.next.unwrap(), pick.all.unwrap());
            assert!(pick.used && after >= before && a >= b, "{pick:?}");
            // Equal board value can still activate an alliance; this test model only sees value.
            if after == before && a == b {
                assert!(
                    pick.reasons
                        .iter()
                        .any(|r| r.points > 0 && r.text.contains("alliance active")),
                    "{pick:?}"
                );
            }
            assert!(pick.cell.is_some());
        }
        // Slardar merges to two stars in its place; Axe costs five and joins.
        assert_eq!((all[0].hero, all[3].hero), (20, 1));
        assert!(all[3].next.unwrap().1 > all[0].next.unwrap().1);

        // A guess from four matches is shown but does not move the cards.
        let chances = |matches| {
            let model = Model {
                matches,
                ..model.clone()
            };
            let cards = advise(&catalog, &game, 1, Strategy::Balanced, Some(&model));
            let reasons = cards.into_iter().flat_map(|a| a.reasons);
            let chances = reasons.filter(|r| r.text.contains("Win chance"));
            chances.map(|r| r.points).collect::<Vec<_>>()
        };
        assert!(!chances(4).is_empty() && chances(4).iter().all(|p| *p == 0));
        assert!(chances(20).iter().any(|p| *p > 0));
    }

    #[test]
    fn an_underlord_fills_the_gap_and_takes_no_place_of_a_hero() {
        let mut payload = sample::underlord();
        let options = cards(&payload, Strategy::Balanced);
        assert_eq!(options.len(), 4);
        // Two in front, two at the back: somebody has to hold the line.
        assert_eq!(options[0].action, Action::Lead(2, 0));
        // The ones that need a front row say so as a reason against them.
        let hobgen = find(&options, |a| *a == Action::Lead(4, 0)).unwrap();
        assert!(hobgen.reasons[0].points < 0);

        payload = sample::shop();
        let mut lord = me(&mut payload).units[0].clone();
        (lord.entindex, lord.unit_id, lord.position.x) = (9, 1002, 0);
        me(&mut payload).units.push(lord);
        let cards = cards(&payload, Strategy::Balanced);
        assert!(find(&cards, |a| *a == Action::Field(4)).is_some());
    }

    #[test]
    fn strategies_change_what_comes_first() {
        let mut payload = sample::shop();
        me(&mut payload).units.truncate(4);
        me(&mut payload).board_unit_limit = 4;
        me(&mut payload).xp = 10;
        me(&mut payload).item_slots.clear();
        mine(&mut payload).shop_units.clear();
        let score = |strategy, want: fn(&Action) -> bool| {
            find(&cards(&payload, strategy), want).map_or(0, Advice::score)
        };
        let xp = |a: &Action| matches!(a, Action::BuyXp(_));
        let save = |a: &Action| *a == Action::Save;
        assert!(score(Strategy::Tempo, xp) > score(Strategy::Economy, xp));
        assert!(score(Strategy::Economy, save) > score(Strategy::Tempo, save));
    }

    #[test]
    fn low_health_stops_saving() {
        let mut payload = sample::shop();
        me(&mut payload).health = 12;
        let cards = cards(&payload, Strategy::Economy);
        assert!(find(&cards, |a| *a == Action::Save).is_none());
        assert!(
            cards
                .iter()
                .flat_map(|a| &a.reasons)
                .all(|r| !r.text.contains("nterest"))
        );
    }

    #[test]
    fn the_range_rule_of_an_item_is_respected() {
        let mut payload = sample::shop();
        me(&mut payload).item_slots[0].item_id = 10174;
        let cards = cards(&payload, Strategy::Balanced);
        let card = find(&cards, |a| matches!(a, Action::Equip(10174, _)));
        assert!(card.is_none_or(|a| matches!(a.action, Action::Equip(_, 13 | 27))));
    }
}
