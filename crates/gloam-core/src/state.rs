// Copyright (c) 2026 dummJo / DummVinci. All rights reserved. See LICENSE and NOTICE.
//! The match as far as the game has told it, and who gloam may advise.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::feed::{Payload, Player, Private, Unit};

/// Players in a match.
pub const PLAYERS: usize = 8;

/// Whether gloam gives advice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gate {
    /// Not everybody is known yet.
    Waiting {
        /// Players known so far.
        seen: usize,
    },
    /// Another person is playing. No advice.
    Refused,
    /// One person against seven AI opponents.
    Open {
        /// The person.
        me: u32,
    },
}

/// What the player is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    /// Buying and placing.
    Prepare,
    /// Choosing a reward or an Underlord.
    Choose,
    /// Watching the fight. The shop stays open.
    Fight,
}

/// Heroes and items on a board when a fight starts.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lineup {
    /// Level of the player.
    pub level: i32,
    /// Hero and stars.
    pub heroes: Vec<(i64, u32)>,
    /// Items carried.
    pub items: Vec<u32>,
}

impl Lineup {
    /// Line-up of a player now.
    #[must_use]
    pub fn of(player: &Player) -> Self {
        let board: BTreeSet<_> = player.board().map(|u| u.entindex).collect();
        Self {
            level: player.level,
            heroes: player.board().map(|u| (u.unit_id, u.stars())).collect(),
            items: player
                .item_slots
                .iter()
                .filter(|s| s.assigned_unit_entindex.is_some_and(|e| board.contains(&e)))
                .map(|s| s.item_id)
                .collect(),
        }
    }
}

/// A fight that has ended, for learning.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fight {
    /// Line-up of one side.
    pub ours: Lineup,
    /// Line-up of the other side.
    pub theirs: Lineup,
    /// The first side won.
    pub won: bool,
}

#[derive(Debug, Clone)]
struct Pending {
    ours: Lineup,
    theirs: Lineup,
    score: (u32, u32),
}

impl Player {
    /// An AI for certain. Anything unclear is not.
    #[must_use]
    pub fn is_bot(&self) -> bool {
        self.is_human_player == Some(false) && self.account_id.unwrap_or(0) == 0
    }

    /// Heroes on the board.
    pub fn board(&self) -> impl Iterator<Item = &Unit> {
        self.units.iter().filter(|u| u.position.y >= 0)
    }

    /// Heroes on the bench.
    pub fn bench(&self) -> impl Iterator<Item = &Unit> {
        self.units.iter().filter(|u| u.position.y < 0)
    }

    /// Different heroes owned.
    #[must_use]
    pub fn owned(&self) -> BTreeSet<i64> {
        self.units.iter().map(|u| u.unit_id).collect()
    }

    /// Copies of a hero, counted in single stars.
    #[must_use]
    pub fn copies(&self, hero: i64) -> i32 {
        self.units
            .iter()
            .filter(|u| u.unit_id == hero)
            .map(Unit::copies)
            .sum()
    }

    fn identity(&self) -> (Option<bool>, Option<&str>) {
        (self.is_human_player, self.bot_persona_name.as_deref())
    }

    fn starts_new_match(&self, old: &Self) -> bool {
        self.identity() != old.identity()
            || self.wins + self.losses < old.wins + old.losses
            || (self.final_place == 0 && old.final_place != 0)
    }
}

/// What an update brought.
#[derive(Debug, Clone, Default)]
pub struct News {
    /// Another match has begun.
    pub new_match: bool,
    /// Fights that ended.
    pub fights: Vec<Fight>,
}

/// The current match.
#[derive(Debug, Clone, Default)]
pub struct Match {
    players: BTreeMap<u32, Player>,
    mine: Option<Private>,
    pending: BTreeMap<u32, Pending>,
}

impl Match {
    /// Take in a message.
    pub fn update(&mut self, payload: &Payload) -> News {
        let mut news = News::default();
        let entries = || payload.block.iter().flat_map(|b| &b.data);
        let players = || entries().filter_map(|e| e.public_player_state.as_ref());
        if players().any(|p| {
            self.players
                .get(&p.player_slot)
                .is_some_and(|old| p.starts_new_match(old))
        }) {
            *self = Self::default();
            news.new_match = true;
        }
        let mut started = BTreeSet::new();
        for player in players() {
            let old = self.players.get(&player.player_slot);
            if old.is_some_and(|o| player.sequence_number < o.sequence_number) {
                continue;
            }
            if player.combat_type != 0 && old.is_some_and(|o| o.combat_type == 0) {
                started.insert(player.player_slot);
            }
            self.players.insert(player.player_slot, player.clone());
        }
        for mine in entries().filter_map(|e| e.private_player_state.as_ref()) {
            let newer = self.mine.as_ref().is_none_or(|old| {
                old.player_slot != mine.player_slot || mine.sequence_number >= old.sequence_number
            });
            if newer {
                self.mine = Some(mine.clone());
            }
        }
        if matches!(self.gate(), Gate::Open { .. }) {
            self.finish_fights(&mut news.fights);
            self.start_fights(&started);
        } else {
            self.pending.clear();
        }
        news
    }

    fn finish_fights(&mut self, done: &mut Vec<Fight>) {
        let players = &self.players;
        self.pending.retain(|slot, fight| {
            let Some(player) = players.get(slot) else {
                return false;
            };
            if (player.wins, player.losses) == fight.score {
                return true;
            }
            done.push(Fight {
                ours: std::mem::take(&mut fight.ours),
                theirs: std::mem::take(&mut fight.theirs),
                won: player.wins > fight.score.0,
            });
            false
        });
    }

    fn start_fights(&mut self, started: &BTreeSet<u32>) {
        for slot in started {
            // A fight that never got a result was a draw or against creeps.
            self.pending.remove(slot);
            let Some(player) = self.players.get(slot) else {
                continue;
            };
            let Some(other) = player
                .opponent_player_slot
                .and_then(|o| self.players.get(&o))
            else {
                continue;
            };
            let fight = Pending {
                ours: Lineup::of(player),
                theirs: Lineup::of(other),
                score: (player.wins, player.losses),
            };
            if !fight.ours.heroes.is_empty() && !fight.theirs.heroes.is_empty() {
                self.pending.insert(*slot, fight);
            }
        }
    }

    /// Whether gloam gives advice. A second person closes the gate for the whole match.
    #[must_use]
    pub fn gate(&self) -> Gate {
        let seen = self.players.len();
        let people = self
            .players
            .values()
            .filter(|p| p.is_human_player == Some(true) || p.account_id.unwrap_or(0) != 0)
            .count();
        if people > 1 {
            return Gate::Refused;
        }
        let me = self
            .mine
            .as_ref()
            .and_then(|m| self.players.get(&m.player_slot))
            .filter(|p| p.is_human_player == Some(true));
        let bots = self.players.values().filter(|p| p.is_bot()).count();
        match me {
            Some(me) if seen == PLAYERS && bots == PLAYERS - 1 => Gate::Open { me: me.player_slot },
            _ => Gate::Waiting { seen },
        }
    }

    /// A player.
    #[must_use]
    pub fn player(&self, slot: u32) -> Option<&Player> {
        self.players.get(&slot)
    }

    /// Everybody else still in the match.
    pub fn others(&self, me: u32) -> impl Iterator<Item = &Player> {
        self.players
            .values()
            .filter(move |p| p.player_slot != me && p.final_place == 0)
    }

    /// Shop and rewards of the person at this computer.
    #[must_use]
    pub fn mine(&self) -> Option<&Private> {
        self.mine.as_ref()
    }

    /// What the player is doing.
    #[must_use]
    pub fn phase(&self, me: u32) -> Phase {
        let choosing = self.mine.as_ref().is_some_and(|m| {
            m.can_select_underlord
                || m.oldest_unclaimed_reward
                    .as_ref()
                    .is_some_and(|r| !r.choices.is_empty())
        });
        if choosing {
            Phase::Choose
        } else if self.players.get(&me).is_some_and(|p| p.combat_type != 0) {
            Phase::Fight
        } else {
            Phase::Prepare
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sample;

    fn open() -> Match {
        let mut m = Match::default();
        m.update(&sample::shop());
        assert_eq!(m.gate(), Gate::Open { me: 1 });
        m
    }

    fn edit(payload: &mut Payload, slot: u32, change: impl Fn(&mut Player)) {
        payload.block[0]
            .data
            .iter_mut()
            .filter_map(|e| e.public_player_state.as_mut())
            .filter(|p| p.player_slot == slot)
            .for_each(change);
    }

    #[test]
    fn a_second_person_closes_the_gate() {
        for change in [
            (|p: &mut Player| p.is_human_player = Some(true)) as fn(&mut Player),
            |p| p.account_id = Some(5),
        ] {
            let mut payload = sample::shop();
            edit(&mut payload, 6, change);
            let mut m = Match::default();
            m.update(&payload);
            assert_eq!(m.gate(), Gate::Refused);
        }
    }

    #[test]
    fn unknown_or_missing_players_keep_the_gate_shut() {
        let mut payload = sample::shop();
        edit(&mut payload, 6, |p| p.is_human_player = None);
        let mut m = Match::default();
        m.update(&payload);
        assert_eq!(m.gate(), Gate::Waiting { seen: 8 });

        let mut payload = sample::shop();
        payload.block[0].data.retain(|e| {
            e.public_player_state
                .as_ref()
                .is_none_or(|p| p.player_slot != 6)
        });
        let mut m = Match::default();
        m.update(&payload);
        assert_eq!(m.gate(), Gate::Waiting { seen: 7 });

        let mut payload = sample::shop();
        payload.block[0]
            .data
            .retain(|e| e.private_player_state.is_none());
        let mut m = Match::default();
        m.update(&payload);
        assert_eq!(m.gate(), Gate::Waiting { seen: 8 });
    }

    #[test]
    fn old_updates_are_ignored_and_other_opponents_mean_a_new_match() {
        let mut m = open();
        let mut late = sample::shop();
        edit(&mut late, 1, |p| {
            p.sequence_number = 1;
            p.gold = 99;
        });
        assert!(!m.update(&late).new_match);
        assert_ne!(m.player(1).unwrap().gold, 99);

        let mut next = sample::shop();
        edit(&mut next, 2, |p| {
            p.bot_persona_name = Some("#DAC_BotName_44".into());
        });
        assert!(m.update(&next).new_match);
    }

    #[test]
    fn a_fight_is_recorded_with_the_line_ups_it_started_with() {
        let mut m = open();
        let before = Lineup::of(m.player(1).unwrap());
        assert_eq!(m.update(&sample::fight()).fights, []);
        assert_eq!(m.phase(1), Phase::Fight);
        let fights = m.update(&sample::after_fight()).fights;
        assert_ne!(fights, []);
        let mine = fights.iter().find(|f| f.ours == before).unwrap();
        assert!(mine.won);
        assert_eq!(m.update(&sample::after_fight()).fights, []);
    }
}
