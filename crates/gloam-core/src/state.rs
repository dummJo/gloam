// Copyright (c) 2026 dummJo / DummVinci. MIT licensed, see LICENSE and NOTICE.
//! The match as far as the game has told it, and who gloam may advise.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::feed::{Block, Payload, Player, Private, Unit};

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
    other: u32,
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

    /// Whether this update belongs to another match than `old`.
    ///
    /// A message can arrive late, and then shows an older score. Only a score of 0-0 tells that apart from a new match
    /// whose numbers start again; in the first round of a match that is too careful, which is the safe side.
    fn starts_new_match(&self, old: &Self) -> bool {
        let rounds = self.wins + self.losses;
        self.identity() != old.identity()
            || if self.sequence_number < old.sequence_number {
                rounds == 0
            } else {
                rounds < old.wins + old.losses
                    || self.level < old.level
                    || (self.final_place == 0 && old.final_place != 0)
            }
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
    // No trusted match identifier exists. Once another human is observed, the session stays closed.
    refused: bool,
}

impl Match {
    /// Take in a message.
    pub fn update(&mut self, payload: &Payload) -> News {
        if self.quarantine(payload) {
            return News::default();
        }
        let mut all = News::default();
        for block in &payload.block {
            let news = self.step(block);
            all.new_match |= news.new_match;
            all.fights.extend(news.fights);
        }
        all
    }

    /// Check all blocks before issuing advice or recording fights. Ambiguous resets cannot clear a refusal.
    pub fn quarantine(&mut self, payload: &Payload) -> bool {
        self.observe_people(payload.block.iter().flat_map(|block| {
            block
                .data
                .iter()
                .filter_map(|entry| entry.public_player_state.as_ref())
        }))
    }

    fn observe_people<'a>(&mut self, incoming: impl Iterator<Item = &'a Player>) -> bool {
        if self.refused {
            return true;
        }
        let people: BTreeSet<_> = self
            .players
            .values()
            .filter(|p| p.is_human_player == Some(true) || p.account_id.unwrap_or(0) != 0)
            .map(|p| p.player_slot)
            .chain(
                incoming
                    .filter(|p| p.is_human_player == Some(true) || p.account_id.unwrap_or(0) != 0)
                    .map(|p| p.player_slot),
            )
            .collect();
        if people.len() > 1 {
            self.refused = true;
            self.discard_live_state();
        }
        self.refused
    }

    /// Clear state after an interrupted feed; do not clear a refusal.
    pub fn discard_live_state(&mut self) {
        self.players.clear();
        self.mine = None;
        self.pending.clear();
    }

    /// Take in one block. A message can hold several, oldest first, each with its own state of the players.
    pub fn step(&mut self, block: &Block) -> News {
        let mut news = News::default();
        if self.observe_people(
            block
                .data
                .iter()
                .filter_map(|entry| entry.public_player_state.as_ref()),
        ) {
            return news;
        }
        let entries = || block.data.iter();
        let players = || entries().filter_map(|e| e.public_player_state.as_ref());
        if players().any(|p| {
            self.players
                .get(&p.player_slot)
                .is_some_and(|old| p.starts_new_match(old))
        }) {
            self.discard_live_state();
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
            // More than one result at once: messages were missed, and it is not known which one belongs to this fight.
            if player.wins + player.losses == fight.score.0 + fight.score.1 + 1 {
                done.push(Fight {
                    ours: std::mem::take(&mut fight.ours),
                    theirs: std::mem::take(&mut fight.theirs),
                    won: player.wins > fight.score.0,
                });
            }
            false
        });
    }

    fn start_fights(&mut self, started: &BTreeSet<u32>) {
        // The opponent can start one message after us, with a change made at the last second.
        for fight in self.pending.values_mut() {
            if let Some(other) = started
                .get(&fight.other)
                .and_then(|slot| self.players.get(slot))
            {
                fight.theirs = Lineup::of(other);
            }
        }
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
                other: other.player_slot,
                ours: Lineup::of(player),
                theirs: Lineup::of(other),
                score: (player.wins, player.losses),
            };
            if !fight.ours.heroes.is_empty() && !fight.theirs.heroes.is_empty() {
                self.pending.insert(*slot, fight);
            }
        }
    }

    /// Whether gloam gives advice. Evidence of a second person closes the gate for the session.
    #[must_use]
    pub fn gate(&self) -> Gate {
        if self.refused {
            return Gate::Refused;
        }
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

    /// Everybody known.
    pub fn players(&self) -> impl Iterator<Item = &Player> {
        self.players.values()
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
    fn refusal_survives_an_ambiguous_reset_and_fresh_bot_snapshot() {
        let mut m = open();
        let mut human = sample::shop();
        edit(&mut human, 6, |p| {
            p.is_human_player = Some(true);
            p.account_id = Some(99);
        });
        m.update(&human);
        assert_eq!(m.gate(), Gate::Refused);
        // The same match may now present a bot replacement or an ambiguous replay.
        m.update(&sample::shop());
        assert_eq!(m.gate(), Gate::Refused);
        assert_eq!(m.update(&sample::after_fight()).fights, []);
        assert_eq!(m.gate(), Gate::Refused);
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
    fn a_late_message_does_not_end_the_match() {
        let mut m = open();
        for change in [(|p: &mut Player| p.wins -= 1) as fn(&mut Player), |p| {
            p.level -= 1;
        }] {
            let mut late = sample::shop();
            late.block[0].data.truncate(1);
            edit(&mut late, 1, |p| {
                p.sequence_number = 1;
                change(p);
            });
            assert!(!m.update(&late).new_match);
            assert_eq!(m.gate(), Gate::Open { me: 1 });
        }

        // A bot that is out, and an older message about it from before.
        let mut out = sample::shop();
        edit(&mut out, 4, |p| {
            p.sequence_number = 30;
            p.final_place = 8;
        });
        m.update(&out);
        assert!(!m.update(&sample::shop()).new_match);
        assert_eq!(m.player(4).unwrap().final_place, 8);
    }

    #[test]
    fn a_match_left_early_does_not_vouch_for_the_next_one() {
        // Both matches have no result yet, so the score says nothing.
        let start = |sequence: u64, level: i32| {
            let mut payload = sample::shop();
            for slot in 1..=8 {
                edit(&mut payload, slot, |p| {
                    (p.wins, p.losses) = (0, 0);
                    (p.sequence_number, p.level) = (sequence, level);
                });
            }
            payload
        };
        for sequence in [5, 81] {
            let mut m = Match::default();
            m.update(&start(80, 2));
            assert_eq!(m.gate(), Gate::Open { me: 1 });
            let mut next = start(sequence, 1);
            next.block[0].data.truncate(1);
            assert!(m.update(&next).new_match);
            assert_eq!(m.gate(), Gate::Waiting { seen: 1 });
        }
    }

    #[test]
    fn a_mixed_payload_is_quarantined_before_any_block_is_processed() {
        let mut both = sample::after_fight();
        let mut next = sample::shop();
        for slot in 1..=8 {
            edit(&mut next, slot, |p| {
                (p.wins, p.losses, p.sequence_number) = (0, 0, 5);
                p.is_human_player = Some(true);
            });
        }
        both.block.extend(next.block);
        let mut primed = open();
        primed.update(&sample::fight());
        for mut m in [Match::default(), primed] {
            let news = m.update(&both);
            assert!(!news.new_match);
            assert_eq!(news.fights, []);
            assert_eq!(m.gate(), Gate::Refused);
            assert_eq!(m.players().count(), 0);
        }
    }

    #[test]
    fn a_fight_whose_result_was_missed_is_not_guessed() {
        let mut m = open();
        m.update(&sample::fight());
        // Two rounds later: who won the first one is not known.
        let mut later = sample::after_fight();
        for entry in &mut later.block[0].data {
            if let Some(p) = &mut entry.public_player_state {
                let before = m.player(p.player_slot).unwrap();
                (p.wins, p.losses) = (before.wins + 1, before.losses + 1);
            }
        }
        assert_eq!(m.update(&later).fights, []);
    }

    #[test]
    fn an_opponent_who_starts_later_is_recorded_as_it_fights() {
        let mut m = open();
        let mut first = sample::fight();
        first.block[0].data.truncate(1);
        m.update(&first);
        let mut second = sample::fight();
        edit(&mut second, 2, |p| p.units[1].rank = 3);
        m.update(&second);
        let theirs = Lineup::of(m.player(2).unwrap());
        let fights = m.update(&sample::after_fight()).fights;
        let ours = Lineup::of(
            sample::fight().block[0].data[0]
                .public_player_state
                .as_ref()
                .unwrap(),
        );
        let mine = fights.iter().find(|f| f.ours == ours).unwrap();
        assert_eq!(mine.theirs, theirs);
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
