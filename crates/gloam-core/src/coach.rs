// Copyright (c) 2026 dummJo / DummVinci. MIT licensed, see LICENSE and NOTICE.
//! Everything a window shows, and nothing about how it looks.

use std::cell::OnceCell;
use std::sync::Arc;

use crate::advise::{
    Advice, Pick, Strategy, StrategyDecision, advise, next_fight, picks, strategy_for,
};
use crate::catalog::Catalog;
use crate::feed::{Block, Payload, Player};
use crate::predict::Model;
use crate::state::{Fight, Gate, Match, Phase};

/// What an opponent is up to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Foe {
    /// Name.
    pub name: String,
    /// Health.
    pub health: i32,
    /// Level.
    pub level: i32,
    /// This is the next opponent.
    pub next: bool,
    /// Heroes on the board with their stars.
    pub heroes: Vec<(String, u32)>,
    /// Items.
    pub items: Vec<String>,
    /// Active alliances with the number of heroes.
    pub alliances: Vec<(String, usize)>,
    /// Heroes this AI buys first and does not have yet.
    pub wants: Vec<String>,
}

/// Own state in short.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Me {
    /// Health.
    pub health: i32,
    /// Gold.
    pub gold: i32,
    /// Level.
    pub level: i32,
    /// Heroes on the board, and how many fit.
    pub board: (usize, i32),
    /// Rounds won and lost.
    pub score: (u32, u32),
}

/// Contents of the window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum View {
    /// Nothing to advise on, and why.
    Quiet {
        /// Headline.
        title: String,
        /// Explanation.
        text: String,
        /// The game has not sent anything yet.
        silent: bool,
    },
    /// A match against AI opponents.
    Playing {
        /// Active priority and its reason.
        strategy: StrategyDecision,
        /// What the player is doing.
        phase: Phase,
        /// Own state.
        me: Me,
        /// Chance to win the next fight in percent, if the model knows.
        chance: Option<i32>,
        /// Matches the model has seen, while they are too few to rely on it.
        rough: Option<usize>,
        /// Title and recommendation, best first.
        cards: Vec<(String, Advice)>,
        /// Name and comparison of the heroes in the shop.
        shop: Vec<(String, Pick)>,
        /// Opponents still in, the next one first.
        foes: Vec<Foe>,
    },
}

/// Follows a match and advises.
#[derive(Debug)]
pub struct Coach {
    catalog: Catalog,
    game: Match,
    strategy: Strategy,
    model: Option<Model>,
    /// The advice takes milliseconds and the window repaints often, so it is kept until something changes.
    seen: OnceCell<Arc<View>>,
}

impl Coach {
    /// Start without a match.
    #[must_use]
    pub fn new(catalog: Catalog) -> Self {
        Self {
            catalog,
            game: Match::default(),
            strategy: Strategy::default(),
            model: None,
            seen: OnceCell::new(),
        }
    }

    /// Facts in use.
    #[must_use]
    pub fn catalog(&self) -> &Catalog {
        &self.catalog
    }

    /// Name of a hero.
    #[must_use]
    pub fn hero(&self, id: i64) -> String {
        self.catalog.hero(id)
    }

    /// Use a trained model. One for other game data is ignored.
    pub fn learn(&mut self, model: Option<Model>) {
        self.model = model.filter(|m| m.fits(&self.catalog));
        self.seen.take();
    }

    /// Chosen strategy.
    #[must_use]
    pub fn strategy(&self) -> Strategy {
        self.strategy
    }

    /// Choose a strategy.
    pub fn follow(&mut self, strategy: Strategy) {
        self.strategy = strategy;
        self.seen.take();
    }

    /// The person at this computer is out, or has won.
    #[must_use]
    pub fn finished(&self) -> bool {
        self.place().is_some()
    }

    /// Final place of the person at this computer. The last one left has won, even if the game does not say so.
    fn place(&self) -> Option<u32> {
        let Gate::Open { me } = self.game.gate() else {
            return None;
        };
        let place = self.game.player(me)?.final_place;
        let taken = self.game.players().any(|p| p.final_place == 1);
        match place {
            0 if !taken && self.game.others(me).next().is_none() => Some(1),
            0 => None,
            place => Some(place),
        }
    }

    /// Model in use.
    #[must_use]
    pub fn model(&self) -> Option<&Model> {
        self.model.as_ref()
    }

    /// Check the whole incoming payload before processing any block.
    pub fn quarantine(&mut self, payload: &Payload) -> bool {
        let refused = self.game.quarantine(payload);
        if refused {
            self.seen.take();
        }
        refused
    }

    /// Require a fresh roster after a disconnected or damaged feed; refusal stays active.
    pub fn discard_live_state(&mut self) {
        self.game.discard_live_state();
        self.seen.take();
    }

    /// Take in a message of the game. Returns whether a new match began, and the fights that ended.
    pub fn update(&mut self, payload: &Payload) -> (bool, Vec<Fight>) {
        let news = self.game.update(payload);
        self.seen.take();
        (news.new_match, news.fights)
    }

    /// The same for one block of a message.
    pub fn step(&mut self, block: &Block) -> (bool, Vec<Fight>) {
        let news = self.game.step(block);
        self.seen.take();
        (news.new_match, news.fights)
    }

    /// What to show now.
    #[must_use]
    pub fn view(&self) -> Arc<View> {
        Arc::clone(self.seen.get_or_init(|| Arc::new(self.look())))
    }

    fn look(&self) -> View {
        let quiet = |title: &str, text: String| View::Quiet {
            title: title.into(),
            text,
            silent: self.game.gate() == Gate::Waiting { seen: 0 },
        };
        let me = match self.game.gate() {
            Gate::Waiting { seen: 0 } => {
                return quiet(
                    "Waiting for Underlords",
                    "Open the game and start a match against bots.".into(),
                );
            }
            Gate::Waiting { seen } => {
                return quiet(
                    "Checking the players",
                    format!("{seen} of 8 players seen. Tips start once all others are bots."),
                );
            }
            Gate::Refused => {
                return quiet(
                    "Live advice disabled",
                    "Another human was detected. Live advice stays off for this session. Close gloam after the match; reopen only for a new bot match.".into(),
                );
            }
            Gate::Open { me } => me,
        };
        let Some(player) = self.game.player(me) else {
            return quiet("Checking the players", String::new());
        };
        if let Some(place) = self.place() {
            return quiet(
                &format!("Finished in place {place}"),
                "Start a new match against bots any time.".into(),
            );
        }
        let mut foes: Vec<_> = self
            .game
            .others(me)
            .map(|p| self.foe(p, player.opponent_player_slot == Some(p.player_slot)))
            .collect();
        foes.sort_by_key(|f| (!f.next, std::cmp::Reverse(f.health)));
        let cards = advise(
            &self.catalog,
            &self.game,
            me,
            self.strategy,
            self.model.as_ref(),
        );
        let shop = picks(
            &self.catalog,
            &self.game,
            me,
            self.strategy,
            self.model.as_ref(),
        );
        let Some(strategy) = strategy_for(&self.catalog, &self.game, me, self.strategy) else {
            return quiet("Checking the players", String::new());
        };
        View::Playing {
            strategy,
            shop: shop
                .into_iter()
                .map(|p| (self.catalog.hero(p.hero), p))
                .collect(),
            phase: self.game.phase(me),
            me: Me {
                health: player.health,
                gold: player.gold,
                level: player.level,
                board: (
                    player
                        .board()
                        .filter(|u| self.catalog.heroes.contains_key(&u.unit_id))
                        .count(),
                    player.board_unit_limit,
                ),
                score: (player.wins, player.losses),
            },
            chance: self
                .model
                .as_ref()
                .and_then(|m| next_fight(&self.catalog, &self.game, me, m)),
            rough: self.model.as_ref().and_then(Model::rough),
            cards: cards
                .into_iter()
                .map(|a| (a.title(&self.catalog), a))
                .collect(),
            foes,
        }
    }

    fn foe(&self, player: &Player, next: bool) -> Foe {
        let c = &self.catalog;
        let bot = player.bot_persona_name.as_ref().and_then(|n| c.bots.get(n));
        let owned = player.owned();
        let mut heroes: Vec<_> = player
            .board()
            .filter(|u| c.heroes.contains_key(&u.unit_id))
            .collect();
        heroes.sort_by_key(|u| {
            std::cmp::Reverse(c.heroes.get(&u.unit_id).map_or(0, |h| h.cost * u.copies()))
        });
        let board = heroes.iter().map(|u| u.unit_id).collect();
        Foe {
            name: bot.map_or_else(|| format!("Bot {}", player.player_slot), |b| b.name.clone()),
            health: player.health,
            level: player.level,
            next,
            alliances: c
                .count(&board)
                .into_iter()
                .filter_map(|(id, n)| Some((c.alliances.get(&id)?, n)))
                .filter(|(a, n)| a.level(*n) > 0)
                .map(|(a, n)| (a.name.clone(), n))
                .collect(),
            heroes: heroes
                .iter()
                .map(|u| (c.hero(u.unit_id), u.stars()))
                .collect(),
            items: player
                .item_slots
                .iter()
                .map(|s| c.item(s.item_id))
                .collect(),
            wants: bot
                .into_iter()
                .flat_map(|b| &b.likes)
                .filter(|h| !owned.contains(h))
                .take(4)
                .map(|h| c.hero(*h))
                .collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sample;

    #[test]
    fn a_match_goes_from_waiting_to_cards_and_other_people_get_nothing() {
        let mut coach = Coach::new(Catalog::shipped().unwrap());
        assert!(matches!(*coach.view(), View::Quiet { .. }));
        coach.update(&sample::shop());
        let view = coach.view();
        let View::Playing { cards, foes, .. } = &*view else {
            panic!("no advice");
        };
        assert_ne!(*cards, []);
        assert_eq!(foes.len(), 7);
        assert!(foes[0].next && foes.iter().skip(1).all(|f| !f.next));

        let mut other = sample::shop();
        if let Some(p) = &mut other.block[0].data[3].public_player_state {
            p.is_human_player = Some(true);
        }
        coach.update(&other);
        assert!(matches!(*coach.view(), View::Quiet { .. }));
    }
    #[test]
    fn the_kept_view_is_replaced_by_every_change() {
        let mut coach = Coach::new(Catalog::shipped().unwrap());
        let fresh = |coach: &Coach| {
            assert_eq!(*coach.view(), coach.look());
            assert!(Arc::ptr_eq(&coach.view(), &coach.view()));
            coach.view()
        };
        let empty = fresh(&coach);
        coach.update(&sample::shop());
        let playing = fresh(&coach);
        assert_ne!(empty, playing);
        coach.follow(Strategy::Economy);
        let saving = fresh(&coach);
        assert_ne!(playing, saving);
        let catalog = coach.catalog();
        let size = 4 + catalog.alliances.len() + catalog.heroes.len();
        let model = Model {
            build: catalog.build.clone(),
            weights: vec![0.1; size],
            matches: 4,
            fights: 9,
            right: 0.7,
            simple: 0.6,
        };
        coach.learn(Some(model));
        assert_ne!(saving, fresh(&coach));
        assert!(matches!(
            &*coach.view(),
            View::Playing { rough: Some(4), .. }
        ));
    }
    #[test]
    fn the_last_one_left_has_won() {
        let mut coach = Coach::new(Catalog::shipped().unwrap());
        let mut payload = sample::shop();
        for entry in &mut payload.block[0].data {
            if let Some(p) = &mut entry.public_player_state {
                p.final_place = if p.player_slot == 1 { 0 } else { p.player_slot };
            }
        }
        coach.update(&payload);
        assert!(coach.finished());
        // A bot has won and the own place is still to come.
        for entry in &mut payload.block[0].data {
            if let Some(p) = &mut entry.public_player_state
                && p.player_slot == 2
            {
                p.final_place = 1;
            }
        }
        coach.update(&payload);
        assert!(!coach.finished());
    }
}

#[cfg(test)]
mod odd_messages {
    use super::*;
    use crate::sample;
    use serde_json::Value;

    /// Small random numbers without a dependency; the same on every run.
    struct Dice(u64);

    impl Dice {
        fn roll(&mut self, sides: usize) -> usize {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            usize::try_from(self.0 % sides as u64).unwrap()
        }
    }

    fn numbers<'v>(value: &'v mut Value, all: &mut Vec<&'v mut Value>) {
        match value {
            Value::Number(_) => all.push(value),
            Value::Array(list) => list.iter_mut().for_each(|v| numbers(v, all)),
            Value::Object(map) => map.values_mut().for_each(|v| numbers(v, all)),
            _ => {}
        }
    }

    #[test]
    fn odd_numbers_never_stop_the_program() {
        const ODD: [i64; 10] = [
            0,
            1,
            -1,
            2,
            9,
            1000,
            2_147_483_647,
            -2_147_483_648,
            4_294_967_295,
            i64::MAX,
        ];
        let model = |catalog: &Catalog| Model {
            build: catalog.build.clone(),
            weights: vec![0.1; 4 + catalog.alliances.len() + catalog.heroes.len()],
            matches: 30,
            fights: 300,
            right: 0.7,
            simple: 0.6,
        };
        let catalog = Catalog::shipped().unwrap();
        let mut coach = Coach::new(catalog.clone());
        coach.learn(Some(model(&catalog)));
        let mut dice = Dice(0x9E37_79B9_7F4A_7C15);
        let samples = [
            sample::shop(),
            sample::underlord(),
            sample::fight(),
            sample::after_fight(),
        ]
        .map(|p| serde_json::to_value(p).unwrap());
        let (mut read, mut played) = (0, 0);
        for _ in 0..rounds() {
            // Independent synthetic sessions after a refusal; continue testing advice arithmetic
            // instead of exercising only the intentionally latched quiet state.
            if coach.game.gate() == Gate::Refused {
                coach = Coach::new(catalog.clone());
                coach.learn(Some(model(&catalog)));
            }
            let mut value = samples[dice.roll(4)].clone();
            let mut all = Vec::new();
            numbers(&mut value, &mut all);
            for _ in 0..=dice.roll(4) {
                let at = dice.roll(all.len());
                *all[at] = ODD[dice.roll(ODD.len())].into();
            }
            let text = value.to_string();
            let Ok(payload) = Payload::parse(text.as_bytes()) else {
                continue;
            };
            read += 1;
            let done = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                coach.update(&payload);
                let _ = coach.finished();
                matches!(*coach.view(), View::Playing { .. })
            }));
            played += usize::from(done.unwrap_or_else(|_| panic!("stopped by {text}")));
        }
        assert!(read > 100 && played > 100, "{read} read, {played} played");
    }

    fn rounds() -> usize {
        std::env::var("GLOAM_ROUNDS").map_or(2000, |n| n.parse().unwrap())
    }
}
