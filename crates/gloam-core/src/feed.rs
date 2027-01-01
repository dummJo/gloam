// Copyright (c) 2026 dummJo / DummVinci. MIT licensed, see LICENSE and NOTICE.
//! What the game sends. Only the fields gloam uses; no player names, and account numbers are never written back out.

use serde::{Deserialize, Serialize};

use crate::Error;

/// One message of the game.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Payload {
    /// Groups of updates.
    pub block: Vec<Block>,
}

/// A group of updates.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Block {
    /// Updates.
    pub data: Vec<Entry>,
}

/// One update.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Entry {
    /// What everybody can see of a player.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub public_player_state: Option<Player>,
    /// What only the player at this computer can see.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub private_player_state: Option<Private>,
}

/// State of a player.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Player {
    /// Number of the player.
    pub player_slot: u32,
    /// Person or AI. Missing means unknown, never "AI".
    pub is_human_player: Option<bool>,
    /// Zero for AI. Read for the gate only.
    #[serde(skip_serializing)]
    pub account_id: Option<u64>,
    /// Name of the AI.
    pub bot_persona_name: Option<String>,
    /// Order of the updates.
    pub sequence_number: u64,
    /// Health.
    pub health: i32,
    /// Gold.
    pub gold: i32,
    /// Level.
    pub level: i32,
    /// Experience in this level.
    pub xp: i32,
    /// Experience this level needs.
    pub next_level_xp: i32,
    /// Heroes allowed on the board.
    pub board_unit_limit: i32,
    /// Items.
    pub item_slots: Vec<ItemSlot>,
    /// Heroes on the board and the bench.
    pub units: Vec<Unit>,
    /// Final place, zero while playing.
    pub final_place: u32,
    /// Opponent of this round, if it is a player.
    pub opponent_player_slot: Option<u32>,
    /// Rounds won.
    pub wins: u32,
    /// Rounds lost.
    pub losses: u32,
    /// Wins in a row.
    pub win_streak: i32,
    /// Losses in a row.
    pub lose_streak: i32,
    /// Zero while preparing.
    pub combat_type: u32,
}

/// An owned item.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ItemSlot {
    /// Item.
    pub item_id: u32,
    /// Carrier.
    pub assigned_unit_entindex: Option<i64>,
}

/// A place on the board.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Position {
    /// Column.
    pub x: i32,
    /// Row: 3 faces the opponent, 0 is the back, -1 the bench.
    pub y: i32,
}

/// A hero of a player.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Unit {
    /// Number of this copy.
    pub entindex: i64,
    /// Hero.
    pub unit_id: i64,
    /// Place.
    pub position: Position,
    /// Stars.
    pub rank: u32,
    /// The game allows selling it. Missing means no.
    pub can_be_sold: bool,
    /// Gold for selling it.
    pub gold_value: i32,
}

impl Unit {
    /// Stars, 1 to 3.
    #[must_use]
    pub fn stars(&self) -> u32 {
        self.rank.clamp(1, 3)
    }

    /// Single copies this one is made of.
    #[must_use]
    pub fn copies(&self) -> i32 {
        3_i32.pow(self.stars() - 1)
    }
}

/// A card in the shop.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ShopUnit {
    /// Hero, -1 when sold.
    pub unit_id: i64,
    /// Price.
    pub gold_cost: i32,
    /// Buying completes two stars.
    pub will_combine_two_stars: bool,
    /// Buying completes three stars.
    pub will_combine_three_stars: bool,
}

/// An item on offer.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Choice {
    /// Item.
    pub item_id: u32,
    /// Can still be taken.
    pub available: Option<bool>,
}

/// A reward waiting for a decision.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Reward {
    /// Items on offer.
    pub choices: Vec<Choice>,
}

/// An Underlord on offer.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Offer {
    /// Underlord.
    pub underlord_id: u32,
    /// Version, from 0.
    pub build_id: usize,
}

/// State only the player at this computer has.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Private {
    /// Number of the player.
    pub player_slot: u32,
    /// Order of the updates.
    pub sequence_number: u64,
    /// Shop.
    pub shop_units: Vec<ShopUnit>,
    /// Price of new cards.
    pub reroll_cost: Option<i32>,
    /// Rewards waiting.
    pub unclaimed_reward_count: i32,
    /// The reward to decide on.
    pub oldest_unclaimed_reward: Option<Reward>,
    /// An Underlord can be picked now.
    pub can_select_underlord: bool,
    /// Underlords on offer.
    pub underlord_picker_offering: Vec<Offer>,
}

/// Most units, items or cards read from one list. A real board and bench hold far fewer.
const LONGEST: usize = 64;
/// Largest number read. Real ones are far smaller; without a limit, sums of odd ones could overflow.
const LARGEST: i32 = 9_999;

fn tidy(numbers: &mut [&mut i32]) {
    for n in numbers {
        **n = (**n).clamp(-LARGEST, LARGEST);
    }
}

impl Player {
    fn tidy(&mut self) {
        tidy(&mut [
            &mut self.health,
            &mut self.gold,
            &mut self.level,
            &mut self.xp,
            &mut self.next_level_xp,
            &mut self.board_unit_limit,
        ]);
        self.wins = self.wins.min(LARGEST.unsigned_abs());
        self.losses = self.losses.min(LARGEST.unsigned_abs());
        self.item_slots.truncate(LONGEST);
        self.units.truncate(LONGEST);
        for unit in &mut self.units {
            tidy(&mut [
                &mut unit.position.x,
                &mut unit.position.y,
                &mut unit.gold_value,
            ]);
        }
    }
}

impl Private {
    fn tidy(&mut self) {
        self.shop_units.truncate(LONGEST);
        for card in &mut self.shop_units {
            tidy(&mut [&mut card.gold_cost]);
        }
        if let Some(cost) = &mut self.reroll_cost {
            tidy(&mut [cost]);
        }
        if let Some(reward) = &mut self.oldest_unclaimed_reward {
            reward.choices.truncate(LONGEST);
        }
        self.underlord_picker_offering.truncate(LONGEST);
    }
}

impl Payload {
    /// Read a message. Numbers and lists far beyond a real match are cut down.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Payload`] when it is not in the expected form.
    pub fn parse(text: &[u8]) -> Result<Self, Error> {
        let mut payload: Self =
            serde_json::from_slice(text).map_err(|e| Error::Payload(e.to_string()))?;
        for entry in payload.block.iter_mut().flat_map(|b| &mut b.data) {
            if let Some(player) = &mut entry.public_player_state {
                player.tidy();
            }
            if let Some(mine) = &mut entry.private_player_state {
                mine.tidy();
            }
        }
        Ok(payload)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_and_missing_fields_are_fine_and_a_missing_human_flag_stays_unknown() {
        let text = br#"{"auth":"x","block":[{"id":1},{"data":[{"public_player_state":{"player_slot":3,"account_id":77,
            "persona_name":"someone","units":[{"entindex":4,"unit_id":5,"rank":2,"position":{"x":1,"y":-1},"keywords":[1]}],
            "item_slots":[{"slot_index":0,"item_id":10103,"assigned_unit_entindex":null}]}}]}]}"#;
        let payload = Payload::parse(text).unwrap();
        let player = payload.block[1].data[0]
            .public_player_state
            .clone()
            .unwrap();
        assert_eq!(player.is_human_player, None);
        assert_eq!((player.units[0].stars(), player.units[0].copies()), (2, 3));
        assert_eq!(player.units[0].position.y, -1);
        let again = serde_json::to_string(&payload).unwrap();
        assert!(!again.contains("someone") && !again.contains("77"));
        assert!(Payload::parse(b"[1").is_err());
    }
}
