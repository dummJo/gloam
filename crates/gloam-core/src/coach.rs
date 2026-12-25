// Copyright (c) 2026 dummJo / DummVinci. All rights reserved. See LICENSE and NOTICE.
//! Everything a window shows, and nothing about how it looks.

use crate::advise::{Advice, Pick, Strategy, advise, next_fight, picks};
use crate::catalog::Catalog;
use crate::feed::{Payload, Player};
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
        /// What the player is doing.
        phase: Phase,
        /// Own state.
        me: Me,
        /// Chance to win the next fight in percent, if the model knows.
        chance: Option<i32>,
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
    /// Chosen strategy.
    pub strategy: Strategy,
    model: Option<Model>,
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
    }

    /// Model in use.
    #[must_use]
    pub fn model(&self) -> Option<&Model> {
        self.model.as_ref()
    }

    /// Take in a message of the game. Returns whether a new match began, and the fights that ended.
    pub fn update(&mut self, payload: &Payload) -> (bool, Vec<Fight>) {
        let news = self.game.update(payload);
        (news.new_match, news.fights)
    }

    /// What to show now.
    #[must_use]
    pub fn view(&self) -> View {
        let quiet = |title: &str, text: String| View::Quiet {
            title: title.into(),
            text,
            silent: self.game.gate() == Gate::Waiting { seen: 0 },
        };
        let me = match self.game.gate() {
            Gate::Waiting { seen: 0 } => {
                return quiet(
                    "Menunggu Underlords",
                    "Buka gamenya dan mulai match lawan bot.".into(),
                );
            }
            Gate::Waiting { seen } => {
                return quiet(
                    "Mengenali lawan",
                    format!(
                        "{seen} dari 8 pemain terbaca. Saran muncul kalau semua lawan pasti bot."
                    ),
                );
            }
            Gate::Refused => {
                return quiet(
                    "Ada orang lain di match ini",
                    "gloam hanya membantu lawan bot. Selamat main sendiri dulu.".into(),
                );
            }
            Gate::Open { me } => me,
        };
        let Some(player) = self.game.player(me) else {
            return quiet("Mengenali lawan", String::new());
        };
        if player.final_place != 0 {
            return quiet(
                &format!("Selesai di posisi {}", player.final_place),
                "Mulai match lawan bot lagi kapan saja.".into(),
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
        View::Playing {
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
        assert!(matches!(coach.view(), View::Quiet { .. }));
        coach.update(&sample::shop());
        let View::Playing { cards, foes, .. } = coach.view() else {
            panic!("no advice");
        };
        assert_ne!(cards, []);
        assert_eq!(foes.len(), 7);
        assert!(foes[0].next && foes.iter().skip(1).all(|f| !f.next));

        let mut other = sample::shop();
        if let Some(p) = &mut other.block[0].data[3].public_player_state {
            p.is_human_player = Some(true);
        }
        coach.update(&other);
        assert!(matches!(coach.view(), View::Quiet { .. }));
    }
}
