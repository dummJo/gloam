# Where the game data comes from

All numbers are in `crates/gloam-core/data/underlords.toml`, for build 543 (7 December 2021).

| Data | Source |
| --- | --- |
| Heroes, alliances, items, prices, economy, Underlords, bots | `SteamDatabase/GameTracking-Underlords`, commit 5243942 |
| Names and meaning of the state fields | `johannes-t-e/dota-underlords_game-state-interface`, commit ed98e94 |

The second repository has no license. Only facts about the format were used; no code was copied.

## gloam's own judgement, not game data

- `wants`, `against` and `style` of items and heroes, and `role` of the Underlords.
- All weights in `advise.rs` and `board.rs`. They are rules of thumb, not measured in the real game.
- The icons in `crates/gloam-desktop/data/icons.toml`: original drawings, not Valve artwork.

When the game is updated, update the data and the `build`. A model from another build is not used.
