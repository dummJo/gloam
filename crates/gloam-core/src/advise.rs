// Copyright (c) 2026 dummJo / DummVinci. All rights reserved. See LICENSE and NOTICE.
//! Recommendations with their reasons. The points are rules of thumb, not measured win rates; only the reason that names
//! a win chance comes from fights gloam has seen.

use std::cmp::Reverse;
use std::collections::BTreeSet;

use crate::board::{Cell, Spot, plan};
use crate::catalog::{Catalog, Hero, Item, Only, Role, Style, Wants};
use crate::feed::{Player, Position, Private, ShopUnit, Unit};
use crate::predict::Model;
use crate::state::{Lineup, Match, Phase};

/// Most cards shown at once.
const CARDS: usize = 6;
/// Below this health a round lost can be the last one.
const DANGER: i32 = 30;

/// How the player wants to play.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Strategy {
    /// A bit of everything.
    #[default]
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
    /// All strategies, in the order they are shown.
    pub const ALL: [Self; 4] = [Self::Balanced, Self::Economy, Self::Tempo, Self::Upgrades];

    /// Name on the button.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Balanced => "Seimbang",
            Self::Economy => "Ekonomi",
            Self::Tempo => "Tempo",
            Self::Upgrades => "Upgrade",
        }
    }

    /// What it means, in one line.
    #[must_use]
    pub fn about(self) -> &'static str {
        match self {
            Self::Balanced => "Sedikit dari semuanya.",
            Self::Economy => "Jaga bunga gold, belanja belakangan.",
            Self::Tempo => "Kuat dan naik level secepatnya.",
            Self::Upgrades => "Kejar bintang dari hero yang sudah ada.",
        }
    }

    fn weights(self, danger: bool) -> Weights {
        let (copies, alliances, saving, level) = match self {
            Self::Balanced => (10, 10, 10, 10),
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

/// Something the player can do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// Pick this Underlord in this version.
    Lead(u32, usize),
    /// Take an item from the reward.
    Take(u32),
    /// Buy the hero in this shop place, counted from 1.
    Buy(usize, i64),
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
                    format!("Pilih {}: {build}", u.name)
                },
            ),
            Action::Take(item) => format!("Ambil {}", catalog.item(*item)),
            Action::Buy(place, id) => format!("Beli {} (shop {place})", hero(id)),
            Action::BuyXp(gold) => format!("Naik level, {gold} gold"),
            Action::Reroll => "Reroll shop".into(),
            Action::Save => "Simpan gold".into(),
            Action::Field(id) => format!("Turunkan {}", hero(id)),
            Action::Swap(new, old) => format!("{} gantikan {}", hero(new), hero(old)),
            Action::Equip(item, id) => format!("{} ke {}", catalog.item(*item), hero(id)),
            Action::Place(_) => "Atur posisi".into(),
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
    let (Some(me), Some(mine)) = (game.player(slot), game.mine()) else {
        return Vec::new();
    };
    let table = Table::new(catalog, game, me, mine, strategy, model);
    if me.final_place != 0 {
        return Vec::new();
    }
    // Nothing else matters until the reward is taken, and then it goes away.
    let mut take = table.lead();
    if take.is_empty() {
        take = table.take();
    }
    if !take.is_empty() {
        return Table::finish(take);
    }
    let mut cards = Vec::new();
    if game.phase(slot) != Phase::Fight {
        let field = table.field().filter(|a| a.score() > 0);
        cards.extend(table.place(field.as_ref()));
        cards.extend(field);
        cards.extend(table.equip());
    }
    let buys = table.buy();
    let combines = mine.shop_units.iter().any(|c| {
        c.gold_cost <= me.gold && (c.will_combine_two_stars || c.will_combine_three_stars)
    });
    cards.extend(buys);
    cards.extend(table.level());
    cards.extend(table.reroll(combines));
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
        if unit.position.y < 0 && !after.board().any(|u| u.unit_id == unit.unit_id) {
            let count = self.heroes(&after);
            let weakest = after
                .units
                .iter()
                .enumerate()
                .filter(|(_, u)| u.position.y >= 0 && self.hero(u.unit_id).is_some())
                .min_by_key(|(_, u)| self.worth(u))
                .map(|(i, u)| (i, self.worth(u)));
            if count < after.board_unit_limit {
                unit.position.y = 0;
            } else if let Some((i, worth)) = weakest
                && worth < self.worth(&unit)
            {
                after.units.remove(i);
                unit.position.y = 0;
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
            .then(|| plan(self.catalog, &units.iter().collect::<Vec<_>>(), self.next))
            .flatten()
            .and_then(|p| p.spots.into_iter().find(|s| s.hero == hero.id))
            .map(|s| s.to);
        let count = |p: &Player| self.catalog.count(&p.board().map(|u| u.unit_id).collect());
        let counts = count(&after);
        Some(Pick {
            place,
            hero: hero.id,
            cost: card.gold_cost,
            affordable: card.gold_cost <= self.me.gold,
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
            reasons: self.why_buy(hero, card),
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
                    format!("Aliansi {} aktif di {b} hero", alliance.name),
                ));
            } else if alliance.level(b) < alliance.level(a) {
                out.push(reason(
                    -5 * weight / 10,
                    format!("Aliansi {} turun, sisa {b} hero", alliance.name),
                ));
            } else if b > a && b > 1 && alliance.steps.contains(&(b + 1)) {
                out.push(reason(
                    weight / 10,
                    format!("Aliansi {} kurang 1 hero lagi", alliance.name),
                ));
            }
        }
        out
    }

    /// Change of the win chance against the next opponent, or on average, in percent.
    fn chance(&self, change: impl Fn(&mut Lineup)) -> Option<Reason> {
        let model = self.model?;
        let ours = Lineup::of(self.me);
        let mut changed = ours.clone();
        change(&mut changed);
        let foes = self.expected();
        let (before, after) = (
            self.win(model, &ours, &foes)?,
            self.win(model, &changed, &foes)?,
        );
        let points = (after - before) / 3;
        (points != 0).then(|| {
            reason(
                points,
                format!("Peluang menang {before}% jadi {after}% (hasil latihan)"),
            )
        })
    }

    /// The next opponent, or everybody while that is open.
    fn expected(&self) -> Vec<&Player> {
        self.next.map_or_else(|| self.foes.clone(), |n| vec![n])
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

    fn spending(&self, cost: i32) -> Option<Reason> {
        let rules = &self.catalog.rules;
        let lost = rules.interest(self.me.gold) - rules.interest(self.me.gold - cost);
        (lost > 0 && self.weights.saving > 0).then(|| {
            reason(
                -(lost * 2 * self.weights.saving / 10).max(1),
                format!("Bunga berkurang {lost} gold"),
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

    /// Cards of this hero in the shop, if buying all needed ones makes two stars and there is gold for them.
    fn completes(&self, hero: i64) -> Option<usize> {
        let single = self
            .me
            .units
            .iter()
            .filter(|u| u.unit_id == hero && u.stars() == 1)
            .count();
        let needed = 3_usize.checked_sub(single)?;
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
            out.push(reason(copies * 14 / 10, "Langsung jadi bintang 3"));
        } else if card.will_combine_two_stars {
            out.push(reason(copies * 8 / 10, "Langsung jadi bintang 2"));
        } else if let Some(cards) = self.completes(hero.id) {
            out.push(reason(
                copies * 6 / 10,
                format!("Beli {cards} kartunya sekaligus, jadi bintang 2"),
            ));
        } else if owned > 0 {
            let goal = if owned < 3 { 3 } else { 9 };
            if owned < 9 {
                out.push(reason(
                    copies * 3 / 10,
                    format!("Salinan ke-{} dari {goal}", owned + 1),
                ));
            }
        }
        let before = self.me.owned();
        if !before.contains(&hero.id) {
            let mut after = before.clone();
            after.insert(hero.id);
            out.extend(self.alliances(&before, &after));
        }
        let total = i32::try_from(self.me.units.len()).unwrap_or(i32::MAX);
        if total < self.me.board_unit_limit {
            out.push(reason(4, "Papan belum penuh"));
        }
        if self.danger {
            out.push(reason(
                1,
                format!("HP tinggal {}: butuh kuat sekarang", self.me.health),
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
                format!(
                    "{} lawan memegang {} salinannya",
                    rivals.len(),
                    rivals.iter().sum::<i32>()
                ),
            ));
        }
        out.extend(self.spending(card.gold_cost));
        out
    }

    fn level(&self) -> Option<Advice> {
        let rules = &self.catalog.rules;
        let missing = self.me.next_level_xp - self.me.xp;
        if self.me.next_level_xp <= 0 || missing <= 0 {
            return None;
        }
        let buys = (missing + rules.xp - 1) / rules.xp;
        let cost = buys * rules.xp_gold;
        if cost > self.me.gold {
            return None;
        }
        let mut reasons = vec![reason(
            4 * self.weights.level / 10,
            format!("Level {} memberi tempat 1 hero lagi", self.me.level + 1),
        )];
        let limit = usize::try_from(self.me.board_unit_limit).unwrap_or(0);
        if self.me.units.len() > limit {
            reasons.push(reason(2, "Sudah ada hero cadangan untuk mengisinya"));
        } else {
            reasons.push(reason(-3, "Belum ada hero cadangan untuk mengisinya"));
        }
        if buys > 2 {
            reasons.push(reason(-(buys - 2) * 2, format!("Mahal: {missing} XP lagi")));
        }
        reasons.extend(self.spending(cost));
        Some(Advice {
            action: Action::BuyXp(cost),
            reasons,
        })
    }

    fn reroll(&self, combines: bool) -> Option<Advice> {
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
                copies == 2 || (6..9).contains(&copies)
            })
            .filter_map(|h| Some(self.hero(h)?.name.clone()))
            .collect();
        let mut reasons = Vec::new();
        if !pairs.is_empty() {
            let n = i32::try_from(pairs.len()).unwrap_or(1).min(3);
            reasons.push(reason(
                (n + 1) * self.weights.copies / 10,
                format!("Hampir naik bintang: {}", pairs.join(", ")),
            ));
        }
        if cost == 0 {
            reasons.push(reason(6, "Gratis"));
        } else if self.me.gold - cost >= rules.interest_step * rules.interest_max {
            reasons.push(reason(2, "Gold sisa tidak menambah bunga"));
        } else if self.danger {
            reasons.push(reason(
                3,
                format!("HP tinggal {}: cari kekuatan", self.me.health),
            ));
        }
        if combines {
            reasons.push(reason(-6, "Beli dulu kartu bagus yang ada"));
        }
        reasons.push(reason(-1, "Hasilnya untung-untungan"));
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
                format!("Bunga ronde ini {now} gold"),
            ));
        }
        if missing <= 5 {
            reasons.push(reason(
                self.weights.saving / 10,
                format!("Kurang {missing} gold ke bunga berikutnya"),
            ));
        }
        (!reasons.is_empty()).then_some(Advice {
            action: Action::Save,
            reasons,
        })
    }

    fn field(&self) -> Option<Advice> {
        let on_board = self.fielded();
        let mut bench: Vec<_> = self
            .me
            .bench()
            .filter(|u| self.hero(u.unit_id).is_some() && !on_board.contains(&u.unit_id))
            .collect();
        bench.sort_by_key(|u| Reverse(self.worth(u)));
        let count = self.heroes(self.me);
        if count < self.me.board_unit_limit {
            let free = self.me.board_unit_limit - count;
            return bench
                .into_iter()
                .map(|unit| self.why_field(unit, None, &on_board, free))
                .max_by_key(Advice::score);
        }
        let weakest = self
            .me
            .board()
            .filter(|u| self.hero(u.unit_id).is_some())
            .min_by_key(|u| self.worth(u))?;
        bench
            .into_iter()
            .filter(|u| self.worth(u) > self.worth(weakest))
            .map(|unit| self.why_field(unit, Some(weakest), &on_board, 0))
            .max_by_key(Advice::score)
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
            reasons.push(reason(
                8,
                format!("Masih ada {free} tempat kosong di papan"),
            ));
        }
        let stars = unit.stars();
        if let Some(weak) = out {
            let gain = (self.worth(unit) - self.worth(weak)).min(6);
            reasons.push(reason(
                gain,
                format!("Bintang {stars}, lebih kuat dari yang diganti"),
            ));
        } else if stars > 1 {
            reasons.push(reason(2, format!("Sudah bintang {stars}")));
        }
        let mut after = on_board.clone();
        if let Some(weak) = out {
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
            Some(next) => (next.board().collect::<Vec<_>>(), "Lawan berikutnya".into()),
            None => (
                self.foes.iter().flat_map(|p| p.board()).collect(),
                format!("{} lawan tersisa", self.foes.len()),
            ),
        };
        let known: Vec<_> = heroes.iter().filter_map(|u| self.hero(u.unit_id)).collect();
        let n = known
            .iter()
            .filter(|h| self.catalog.deals(h, style))
            .count();
        let kind = match style {
            Style::Magic => "sihir",
            Style::Physical => "fisik",
        };
        (n > 0 && n * 2 >= known.len())
            .then(|| reason(3, format!("{who} banyak damage {kind} ({n} hero)")))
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
            format!("{} bintang {}", hero.name, unit.stars()),
        )];
        out.push(match item.wants {
            Wants::Attack if self.catalog.deals(hero, Style::Physical) => {
                reason(4, "Cocok: damage-nya dari serangan biasa")
            }
            Wants::Ability if self.catalog.deals(hero, Style::Magic) => {
                reason(4, "Cocok: kekuatannya di skill")
            }
            Wants::Front if hero.melee() => reason(4, "Cocok: berdiri di depan"),
            Wants::Any => reason(2, "Berguna di hero mana pun"),
            _ => reason(-2, "Kurang cocok dengan perannya"),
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
                out.push(reason(5, format!("Aliansi {} aktif", alliance.name)));
            }
        }
        Some(out)
    }

    /// Best carrier without an item.
    fn carrier(&self, item: &Item, taken: &BTreeSet<i64>) -> Option<(&Unit, Vec<Reason>)> {
        self.me
            .board()
            .filter(|u| !taken.contains(&u.entindex))
            .filter_map(|u| Some((u, self.suits(item, u)?)))
            .max_by_key(|(_, why)| why.iter().map(|r| r.points).sum::<i32>())
    }

    fn carriers(&self) -> BTreeSet<i64> {
        self.me
            .item_slots
            .iter()
            .filter_map(|s| s.assigned_unit_entindex)
            .collect()
    }

    fn equip(&self) -> Vec<Advice> {
        let mut taken = self.carriers();
        let mut free: Vec<_> = self
            .me
            .item_slots
            .iter()
            .filter(|s| s.assigned_unit_entindex.is_none())
            .filter_map(|s| self.catalog.items.get(&s.item_id))
            .collect();
        free.sort_by_key(|i| Reverse(i.tier));
        let mut out = Vec::new();
        for item in free {
            let Some((unit, mut reasons)) = self.carrier(item, &taken) else {
                continue;
            };
            reasons.extend(item.against.and_then(|s| self.threat(s)));
            taken.insert(unit.entindex);
            out.push(Advice {
                action: Action::Equip(item.id, unit.unit_id),
                reasons,
            });
        }
        out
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
                    Role::Front if front <= back => reason(
                        5,
                        format!("Baris depan lo tipis ({front} hero), dia menahan"),
                    ),
                    Role::Front => reason(1, format!("Baris depan sudah {front} hero")),
                    Role::Back if front > back => reason(
                        5,
                        format!("Baris depan sudah {front} hero, dia menambah damage"),
                    ),
                    Role::Back => reason(1, format!("Butuh baris depan, baru ada {front} hero")),
                    Role::Support => reason(3, "Membantu susunan apa pun"),
                }];
                if lord.builds.get(offer.build_id).is_some_and(|b| b.heals) {
                    reasons.push(if self.me.health <= 2 * DANGER {
                        reason(3, format!("Penyembuh, HP tinggal {}", self.me.health))
                    } else {
                        reason(1, "Penyembuh")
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
        let have: BTreeSet<_> = self.me.item_slots.iter().map(|s| s.item_id).collect();
        reward
            .choices
            .iter()
            .filter(|c| c.available != Some(false))
            .filter_map(|c| self.catalog.items.get(&c.item_id))
            .map(|item| {
                let mut reasons =
                    vec![reason(item.tier * 2, format!("Item tingkat {}", item.tier))];
                if let Some((unit, why)) = self.carrier(item, &self.carriers()) {
                    let points = why.iter().map(|r| r.points).sum::<i32>();
                    reasons.push(reason(
                        points,
                        format!("Pemakai terbaik: {}", self.catalog.hero(unit.unit_id)),
                    ));
                } else if item.wants == Wants::None {
                    reasons.push(reason(1, "Berdiri sendiri, tidak butuh hero"));
                } else {
                    reasons.push(reason(-3, "Belum ada hero yang bisa memakainya"));
                }
                reasons.extend(item.against.and_then(|s| self.threat(s)));
                if have.contains(&item.id) {
                    reasons.push(reason(-2, "Sudah punya satu"));
                }
                Advice {
                    action: Action::Take(item.id),
                    reasons,
                }
            })
            .collect()
    }

    /// Best cells, as if the recommended hero were already on the board.
    fn place(&self, field: Option<&Advice>) -> Option<Advice> {
        let (new, old) = match field.map(|a| &a.action) {
            Some(Action::Field(new)) => (Some(*new), None),
            Some(Action::Swap(new, old)) => (Some(*new), Some(*old)),
            _ => (None, None),
        };
        let mut units: Vec<_> = self.me.board().collect();
        if let Some(i) = old.and_then(|o| {
            let same = units.iter().enumerate().filter(|(_, u)| u.unit_id == o);
            same.min_by_key(|(_, u)| u.stars()).map(|(i, _)| i)
        }) {
            units.remove(i);
        }
        units.extend(
            self.me
                .bench()
                .filter(|u| Some(u.unit_id) == new)
                .max_by_key(|u| u.stars()),
        );
        let plan = plan(self.catalog, &units, self.next)?;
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
    /// The hero would change the board right away.
    pub used: bool,
    /// Win chance now and with the hero in percent, against the next opponent. `None` without a trained model.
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

/// Compare all heroes in the shop.
#[must_use]
pub fn picks(
    catalog: &Catalog,
    game: &Match,
    slot: u32,
    strategy: Strategy,
    model: Option<&Model>,
) -> Vec<Pick> {
    let (Some(me), Some(mine)) = (game.player(slot), game.mine()) else {
        return Vec::new();
    };
    let table = Table::new(catalog, game, me, mine, strategy, model);
    (1..)
        .zip(&mine.shop_units)
        .filter_map(|(place, card)| table.pick(place, card))
        .collect()
}

/// Chance to win the next fight in percent, once there is a trained model.
#[must_use]
pub fn next_fight(catalog: &Catalog, game: &Match, slot: u32, model: &Model) -> Option<i32> {
    let me = game.player(slot)?;
    let next = game.player(me.opponent_player_slot?)?;
    let table = Table::new(catalog, game, me, game.mine()?, Strategy::default(), None);
    table.win(model, &Lineup::of(me), &[next])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::feed::Payload;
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
                .filter(|r| r.text.contains("2 kartunya sekaligus"))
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
            assert!(pick.used && after > before && a > b, "{pick:?}");
            assert!(pick.cell.is_some());
        }
        // Slardar merges to two stars in its place; Axe costs five and joins.
        assert_eq!((all[0].hero, all[3].hero), (20, 1));
        assert!(all[3].next.unwrap().1 > all[0].next.unwrap().1);
    }

    #[test]
    fn an_underlord_fills_the_gap_and_takes_no_place_of_a_hero() {
        let mut payload = sample::underlord();
        let options = cards(&payload, Strategy::Balanced);
        assert_eq!(options.len(), 4);
        // Two in front, two at the back: somebody has to hold the line.
        assert_eq!(options[0].action, Action::Lead(2, 0));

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
                .all(|r| !r.text.contains("Bunga"))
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
