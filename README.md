<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/banner-dark.svg">
  <img src="docs/images/banner-light.svg" alt="gloam: live tips for Dota Underlords matches against bots, next to the 8x4 board with one hero moved to a better cell" width="100%">
</picture>

# gloam

[![CI](https://github.com/dummJo/gloam/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/dummJo/gloam/actions/workflows/ci.yml)
![Rust 2024](https://img.shields.io/badge/Rust-2024-D97757)
![Windows 10 and 11](https://img.shields.io/badge/Windows-10%20%7C%2011-2A5E90)
[![MIT License](https://img.shields.io/badge/license-MIT-8A6F52)](LICENSE)

Live tips for Dota Underlords matches against bots. You play, gloam explains: a small window on top of the game shows the
best move, the best cell for every hero, your win chance, and why.

[Start](#start) · [What you see](#what-you-see) · [How it works](#how-it-works) · [Account risk](#account-risk) ·
[After a match](#after-a-match) · [Commands](#commands) · [Contributing](CONTRIBUTING.md)

> [!IMPORTANT]
> In development. Live tips have not been tested with the real game yet, and there is no release to download.
> See [known issues](docs/KNOWN-ISSUES.md).

![Three gloam windows: tips and board plan, win chance per hero, Underlord pick](docs/images/gloam.png)

*Made-up matches, not real ones.*

## Start

gloam is one file, `gloam.exe`, for 64-bit Windows 10 and 11. Until there is a release, build it with
[Rust](https://rustup.rs) 1.97 or newer:

```powershell
git clone https://github.com/dummJo/gloam
cd gloam
cargo build --release --locked -p gloam-cli
.\target\release\gloam.exe demo
```

`demo` opens the window with a made-up match, so you can look at it without the game. To use it with Underlords:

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

```mermaid
flowchart LR
    game["Dota Underlords"] -- "match state, 127.0.0.1" --> gloam
    gloam --> window["Window: tips, board plan, win chance"]
    gloam --> saved["Saved matches on your PC"]
    saved -- "training on your GPU" --> gloam
```

Underlords can send its match state to a program on the same PC. This is an official feature called Game State Integration.
gloam only listens to it, on `127.0.0.1`. It does not click, read game memory or change game code.

Training runs in the background after every match, on the GPU of the PC that runs gloam: a separate card if there is one,
else the built-in one. Matches are saved in `%LOCALAPPDATA%\gloam`. They stay on your PC and hold no names or account numbers.

## Account risk

> [!CAUTION]
> Section 4.C of the Steam Subscriber Agreement bans bots and automation. gloam automates nothing, but Valve has not said
> that a helper like this is allowed. **There is no promise that your account is safe.**

So gloam has these limits:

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

## More

| Document | What is in it |
| --- | --- |
| [Game data](docs/GAME-DATA.md) | Where the numbers about heroes, items and alliances come from |
| [Testing](docs/TESTING.md) | How to test gloam with the real game, step by step |
| [Known issues](docs/KNOWN-ISSUES.md) | What is not proven or not fixed, and why |
| [Contributing](CONTRIBUTING.md) | Folder layout, local checks, language rule |
| [Security](SECURITY.md) | How to report a problem privately |

## License

MIT License, see [LICENSE](LICENSE). You may use, copy, change, share and sell the code. Copies keep the line
"Copyright (c) 2026 dummJo" and the license text. There is no warranty. Third-party dependencies keep their own licenses.

gloam is not made or endorsed by Valve. Dota Underlords and Steam are trademarks of Valve.

Created from `dummJo/ferrule`.
