# Where the game data comes from

All numbers are in `crates/gloam-core/data/underlords.toml`, for build 543 (7 December 2021).

| Data | Source |
| --- | --- |
| Heroes, alliances, items, prices, economy, Underlords, bots | `SteamDatabase/GameTracking-Underlords`, commit 5243942 |
| Names and meaning of the state fields | `johannes-t-e/dota-underlords_game-state-interface`, commit ed98e94 |

The second repository has no license. Only facts about the format were used; no code was copied.

## Record of a finished match

`gloam review` reads `CMsgIndividualPostMatchStats` in `console.log`. The meaning of its fields was worked out from 13 ranked
Turbo matches of one player (119 rounds, client version 552), not from a description by Valve:

- `victory`: after 1 the health never went down in the next round (55 of 55), after 2 it always did (38 of 38). 0 only in the
  first round, without a fight.
- `interest_gold_earned` was 0 in every round of Turbo.
- `position` is taken as the final place, because it fits the change of the rating.
- Matches in other modes and against bots have not been seen yet.

## gloam's own judgement, not game data

- `wants`, `against` and `style` of items and heroes, and `role` of the Underlords.
- All weights in `advise.rs` and `board.rs`. They are rules of thumb, not measured in the real game.
- The icons in `crates/gloam-desktop/data/icons.toml`: original drawings, not Valve artwork.

When the game is updated, update the data and the `build`. A model from another build is not used.
