// Copyright (c) 2026 dummJo / DummVinci. All rights reserved. See LICENSE and NOTICE.
//! A made-up match against AI opponents, for the demo and the tests. Not a recording of the game.

use crate::feed::{
    Block, Choice, Entry, ItemSlot, Offer, Payload, Player, Position, Private, Reward, ShopUnit,
    Unit,
};

/// Hero, stars, column, row.
type Place = (i64, u32, i32, i32);

fn player(slot: u32, sequence: u64, places: &[Place]) -> Player {
    let units = (1..)
        .zip(places)
        .map(|(n, (unit_id, rank, x, y))| Unit {
            entindex: i64::from(slot) * 100 + n,
            unit_id: *unit_id,
            position: Position { x: *x, y: *y },
            rank: *rank,
            can_be_sold: true,
            gold_value: 1,
        })
        .collect();
    Player {
        player_slot: slot,
        is_human_player: Some(slot == 1),
        bot_persona_name: (slot != 1).then(|| format!("#DAC_BotName_{}", 28 + slot)),
        sequence_number: sequence,
        health: 100 - 6 * i32::try_from(slot).unwrap_or(0),
        gold: 14,
        level: 5,
        xp: 4,
        next_level_xp: 15,
        board_unit_limit: 5,
        units,
        opponent_player_slot: Some(if slot % 2 == 1 { slot + 1 } else { slot - 1 }),
        wins: 4,
        losses: 3,
        ..Player::default()
    }
}

fn payload(sequence: u64, private: Private, change: impl Fn(&mut Player)) -> Payload {
    // Own board: two warriors, a mage in front by mistake, a free place, and a two-star hero left on the bench.
    let boards: [&[Place]; 8] = [
        &[
            (20, 1, 3, 3),
            (81, 1, 4, 3),
            (13, 1, 2, 3),
            (27, 1, 5, 0),
            (4, 2, 0, -1),
            (52, 1, 1, -1),
            (20, 1, 2, -1),
        ],
        &[
            (13, 2, 1, 0),
            (52, 1, 2, 0),
            (121, 1, 3, 0),
            (20, 1, 3, 3),
            (1, 1, 4, 3),
        ],
        &[(9, 1, 1, 3), (21, 2, 2, 3), (32, 1, 3, 3), (24, 1, 4, 0)],
        &[(5, 2, 1, 0), (30, 1, 2, 0), (11, 1, 3, 3), (14, 1, 4, 3)],
        &[(81, 1, 2, 3), (41, 1, 3, 3), (53, 1, 4, 3), (4, 1, 5, 3)],
        &[(6, 1, 2, 3), (31, 1, 3, 3), (17, 1, 4, 0), (34, 1, 5, 3)],
        &[(2, 1, 1, 0), (22, 1, 3, 3), (25, 1, 2, 0), (112, 1, 5, 0)],
        &[(15, 1, 2, 3), (109, 1, 3, 3), (125, 1, 4, 1), (26, 1, 5, 3)],
    ];
    let mut data: Vec<_> = (1..)
        .zip(boards)
        .map(|(slot, places)| {
            let mut p = player(slot, sequence, places);
            if slot == 1 {
                p.gold = 23;
                p.item_slots = vec![
                    ItemSlot {
                        item_id: 10103,
                        assigned_unit_entindex: None,
                    },
                    ItemSlot {
                        item_id: 10101,
                        assigned_unit_entindex: None,
                    },
                ];
            }
            change(&mut p);
            Entry {
                public_player_state: Some(p),
                private_player_state: None,
            }
        })
        .collect();
    data.push(Entry {
        public_player_state: None,
        private_player_state: Some(Private {
            player_slot: 1,
            sequence_number: sequence,
            reroll_cost: Some(2),
            ..private
        }),
    });
    Payload {
        block: vec![Block { data }],
    }
}

fn cards() -> Vec<ShopUnit> {
    [(20, 1), (41, 2), (32, 3), (1, 5), (-1, 0)]
        .into_iter()
        .map(|(unit_id, gold_cost)| ShopUnit {
            unit_id,
            gold_cost,
            will_combine_two_stars: unit_id == 20,
            will_combine_three_stars: false,
        })
        .collect()
}

/// Buying and placing.
#[must_use]
pub fn shop() -> Payload {
    let private = Private {
        shop_units: cards(),
        ..Private::default()
    };
    payload(10, private, |_| {})
}

/// The fight of that round.
#[must_use]
pub fn fight() -> Payload {
    let private = Private {
        shop_units: cards(),
        ..Private::default()
    };
    payload(20, private, |p| p.combat_type = 2)
}

/// The odd players have won, and there is an item to choose.
#[must_use]
pub fn after_fight() -> Payload {
    let choices = [10143, 10114, 10107]
        .into_iter()
        .map(|item_id| Choice {
            item_id,
            available: Some(true),
        })
        .collect();
    let private = Private {
        shop_units: cards(),
        unclaimed_reward_count: 1,
        oldest_unclaimed_reward: Some(Reward { choices }),
        ..Private::default()
    };
    payload(30, private, |p| {
        if p.player_slot % 2 == 1 {
            p.wins += 1;
        } else {
            p.losses += 1;
        }
    })
}

/// Picking an Underlord.
#[must_use]
pub fn underlord() -> Payload {
    let offer = |(underlord_id, build_id)| Offer {
        underlord_id,
        build_id,
    };
    let private = Private {
        shop_units: cards(),
        can_select_underlord: true,
        underlord_picker_offering: [(1, 1), (2, 0), (3, 1), (4, 0)].map(offer).to_vec(),
        ..Private::default()
    };
    payload(15, private, |_| {})
}
