# gloam

![Rust](https://img.shields.io/badge/Rust-2024-D97757) ![Windows 10/11](https://img.shields.io/badge/Windows-10%20%7C%2011-2A5E90) ![License](https://img.shields.io/badge/license-MIT-8A6F52)

Live tips for Dota Underlords matches against bots. You play, gloam explains: a small window on top of the game shows the
best move, the best cell for every hero, your win chance, and why.

![The gloam window: tips and board plan, win chance per hero, Underlord pick](docs/images/gloam.png)

*Made-up matches, not real ones.*

> **Status:** not yet run with the real game, on Windows, or on an NVIDIA card. See `docs/KNOWN-ISSUES.md`.

## Start

No installer. One file, `gloam.exe`, for 64-bit Windows 10 and 11.

1. Run `gloam.exe`. SmartScreen will warn you, because the file is not signed.
2. Click **Connect Underlords**. This adds one file, `gamestate_integration_gloam.cfg`, to the game's cfg folder.
   `gloam setup --remove` takes it out again.
3. Restart Underlords in **borderless** or windowed mode. In exclusive fullscreen, Windows may hide other windows even with
   "Always on top" switched on.
4. Start a match against bots.

If the window keeps waiting, add the Steam launch option `-gamestateintegration`.

## System requirements

| | Minimum | Recommended |
| --- | --- | --- |
| System | Windows 10, 64-bit | Windows 11, 64-bit |
| Processor | Intel Core i5, 2.4 GHz, or similar | 6 cores, 2018 or newer |
| Memory | 8 GB | 16 GB |
| Graphics | Built-in, with DirectX 12 or Vulkan | NVIDIA GTX 1650 4 GB or similar |
| Storage | 7 GB for the game, 100 MB for gloam | SSD |
| Screen | 1920x1080 | 2560x1440, or a second screen |

Minimum processor and game storage come from the
[Underlords page on Steam](https://store.steampowered.com/app/1046930/Dota_Underlords/). The rest is an estimate, not tested on
different PCs. gloam itself used about 160 MB of memory (measured on Linux with a software GPU). The 8 GB are for Windows,
Steam and the game running together.

## What you see

| Part | What it does |
| --- | --- |
| Always on top | On or off. gloam remembers it, and also the size (A-, A+), theme and strategy. |
| Strategy | Balanced, Economy, Tempo or Upgrades. Changes the order of the tips. |
| Shop | Click a hero: win chance before and after buying it, best cell, and alliances. |
| Tips | Best one first. A tick is a reason for it, a cross is a reason against it, a dash is only for info. |
| Move your heroes | The 8x4 board, A to H and 1 (back) to 4 (front). Lines show the moves. |
| Opponents | Heroes, alliances, items and wishes of every bot. The next opponent comes first. |

**Win chance** shows up after 4 saved matches, and only if the model clearly beats the simple rule "the more expensive board
wins" on matches it did not learn from. With less than 20 matches it is marked as rough (~) and does not change the order of the
tips. It looks at heroes, stars, price, alliances, level and the tier of carried items, not at places or at what an item does.

## How it works

Underlords can send its match state to a program on the same PC. This is an official feature called Game State Integration.
gloam only listens to it, on `127.0.0.1`. It does not click, read game memory or change game code.

Training runs in the background after every match, on the GPU of the PC that runs gloam: a separate card if there is one,
else the built-in one. Matches are saved in `%LOCALAPPDATA%\gloam`. They stay on your PC and hold no names or account numbers.

## Account risk

Section 4.C of the Steam Subscriber Agreement bans bots and automation. gloam automates nothing, but Valve has not said that
a helper like this is allowed. **There is no promise that your account is safe.** So gloam has these limits:

- Live tips only in matches against bots. With another real player in the match, gloam gives no tips.
- `gloam review` works for every match, but only after it is over for you.
- Nothing in it hides from detection.

## After a match

`gloam review` reads `console.log`, the log Underlords writes itself, and shows place, rating, every fight, gold left and your
last line-up. Below that it sums up all matches still in the log. The game keeps only a few logs, so old matches disappear.
It changes and saves nothing, and does not read names or account numbers. The remarks say what happened, not why.

## Commands

```text
gloam                 open the window and wait for the game
gloam demo            made-up match, no game needed, nothing saved
gloam setup           same as the Connect button (--remove to undo)
gloam gpu             list the GPUs, their speed, and the one in use
gloam train           train now on the saved matches
gloam review          look back at finished matches of every kind, ranked too (--last 3 for three in detail)
```

## Layout

```text
crates/gloam-core     game data, match state, tips, board plan, win chance
crates/gloam-learn    GPU choice, saved matches, training
crates/gloam-desktop  window, icons, listener, setup
crates/gloam-cli      the program `gloam`
xtask/                repository tooling, run as `cargo xtask`; never shipped
```

Where the game numbers come from: `docs/GAME-DATA.md`. How to test with the real game: `docs/TESTING.md`.

## Local checks (same as CI)

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo test --workspace --locked
cargo deny check        # cargo install cargo-deny --locked
cargo xtask license
cargo xtask guard
cargo xtask upstream
```

`cargo xtask package` builds, scans and zips a release locally. It publishes nothing.

## Language

The program in `crates/` and the tooling in `xtask/` are Rust. `cargo xtask guard` fails on other-language sources,
build scripts that call compilers, `-sys` dependencies and C bindings (a heuristic, not proof). An exception needs
written approval from the copyright holder and goes into `rust-guard-allow.toml`. See `docs/LANGUAGE-POLICY.md`.

## Notes

- `rust-version` in `Cargo.toml` is the oldest compiler CI checks; raise it only when you need to.
- `panic = "abort"` and `strip` in the release profile make smaller binaries but remove backtraces; change them
  if you need to debug release builds.
- Do not commit prices or rates, personal data of clients, or credentials: this repository is public.
- See `docs/TOOLS.md` before using rust-anything or REA, `docs/DISTRIBUTION.md` before publishing a release, and
  `docs/LANGUAGE-POLICY.md` before adding anything that is not Rust.

## License

MIT License, see `LICENSE`. You may use, copy, change, share and sell the code. Copies keep the line
"Copyright (c) 2026 dummJo" and the license text. There is no warranty. Third-party dependencies keep their own licenses.

gloam is not made or endorsed by Valve. Dota Underlords and Steam are trademarks of Valve.

Created from `dummJo/ferrule`.
