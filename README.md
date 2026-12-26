<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/hero-dark.svg">
  <img src="docs/images/hero-light.svg" alt="Gloam by DummVinci. Dota Underlords match review. Live advice for matches against bots is designed but not yet tested with the real game. An 8 by 4 board shows one hero moving to a better cell." width="100%">
</picture>

*Illustration, not a screenshot. Gloam is not affiliated with Valve.*

# Gloam

by DummVinci

Gloam reads the post-match records in the Dota Underlords log and summarizes finished matches. It is also designed to advise live while you play a match against bots. That live part has not been tested with the real game.

> [!IMPORTANT]
> Development build, no release yet. Live advice has not been run against the real game. `gloam review` has been run on real logs of Ranked Turbo matches only, never on a bot match. Gloam is not affiliated with Valve. See [known issues](docs/KNOWN-ISSUES.md).

[![Three windows of gloam demo, each labelled demo with the footer Training is off: a shop with a tip and a board, four Underlord choices with reasons, and three item choices.](docs/images/gloam.png)](docs/images/gloam.png)

*Three moments of `gloam demo`: a shop, an Underlord pick and an item pick. The match is invented, not a recording of the game. The demo runs no training and shows no win chance.*

## Two ways to use it

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/flow-dark.svg">
  <img src="docs/images/flow-light.svg" alt="How Gloam treats a match, as designed and not yet tested live. While you play: if every opponent is a bot, Gloam is designed to give live advice and you make every move; if a real player is in the match, Gloam is built to give no advice. After the match: gloam review reads the supported post-match records in console.log and shows place and fights. That format has been checked on Ranked Turbo logs only." width="100%">
</picture>

| Question | Live window | Review |
| --- | --- | --- |
| When | During a match against bots (designed, not game-tested) | After a match, for the records Gloam recognizes |
| Reads | Match state the game is meant to send | The game's `console.log` files |
| Command | `gloam` | `gloam review` |
| Writes | Settings and saved fights | Nothing |
| Tested | Not with the real game | On real Ranked Turbo logs only |

Live advice needs you to play the match yourself against seven bots. Gloam is built to stop advising when it sees another human player, which has not been tested with the real game. Review never talks to the running game: it reads files after the match. It lists only the post-match records it recognizes, and so far that format is known from Ranked Turbo logs. A record in another format, or from another match type, may be left out.

## Quickstart

Gloam builds from source for 64-bit Windows. You need [Rust](https://rustup.rs) 1.97 or newer.

> [!NOTE]
> At the time of writing, the default branch `main` is not Gloam yet. It holds a placeholder program that prints a greeting and has no `review` command. Until pull requests #1, #3 and #4 are merged, clone the review branch as shown below. After they are merged, a plain `git clone https://github.com/dummJo/gloam` is enough and `--branch` can go. If you already have a reviewed checkout, skip the clone and run the other commands in it.

### Build

```powershell
git clone --branch dummvinci/awesome-einstein-13br4s https://github.com/dummJo/gloam
cd gloam
cargo build --release --locked -p gloam-cli
```

The program is `target\release\gloam.exe`.

### Try the demo

```powershell
.\target\release\gloam.exe demo
```

The window opens with an invented match that cycles through a shop, an Underlord pick, a fight and an item pick. No game is needed, nothing is saved, nothing is trained and no win chance is shown.

### Review a finished match

```powershell
.\target\release\gloam.exe review
.\target\release\gloam.exe review --last 3
```

`review` reads `console.log` and up to three older copies from the `game\dac` folder of Underlords. It prints your final place, fight results, gold left and your last line-up for the newest match (or for the last N with `--last N`), then a summary of every match still in the log. It saves nothing. If it cannot find the game, pass the folder with `--game`.

### Use it live against bots

> [!WARNING]
> Not tested with the real game. Read [Account risk](#account-risk) first.

1. Close Underlords and run `.\target\release\gloam.exe setup`. It adds `gamestate_integration_gloam.cfg` to the `game\dac\cfg\gamestate_integration\` folder of the game. `gloam setup --remove` deletes the file again.
2. Run `.\target\release\gloam.exe`. The window opens and waits for match data. Gloam listens on `127.0.0.1:3737`.
3. Start Underlords in borderless or windowed mode, then start a match against bots yourself. In exclusive fullscreen, Windows may hide the window even with Always on top on.
4. If the window keeps waiting, add the Steam launch option `-gamestateintegration` and restart the game.

Two things are not confirmed: whether bot matches can still be started, and whether the game needs that launch option. [TESTING.md](docs/TESTING.md) describes the first run with the real game.

`.\target\release\gloam.exe --help` lists the other commands, including `gpu` and `train`.

## Account risk

> [!CAUTION]
> Gloam gives no promise that your account is safe. Valve has not said that a helper like this is allowed.

Section 4.B (Cheating) of the Steam Subscriber Agreement describes software that "may give a player an unfair competitive advantage" in multiplayer games, and bars "Cheats, mods, hacks, or any other unauthorized third-party software" that interact with or control Steam content and services. Section 4.C (Automation) bars "scripts, bots, macros, or other non-human-controlled systems". Gloam sends no input to the game and does not read its memory, but live advice during a match could still be judged an advantage. Valve makes that call, under the public [agreement](https://store.steampowered.com/subscriber_agreement/).

Gloam keeps three limits:

- Live advice is built for matches against bots only, and stops while it sees another human player (untested with the game).
- `gloam review` reads files of matches that are over.
- Nothing in Gloam hides it from detection.

## What the window shows

These parts have only been seen in demo mode, with an invented match. The win chance is not among them: it needs a trained model, and the demo has none.

| Part | What it does |
| --- | --- |
| Strategy | Balanced, Economy, Tempo or Upgrades. Changes the order of the tips. |
| Shop | Click a hero to compare buying it: its win chance before and after (only when a model exists; the demo says there is none yet), a suggested cell and its alliances. |
| Tips | Strongest first. Each has reasons: a ticked box is a reason for the tip, a crossed box a reason against it, a dash is information only. |
| Board | The 8 by 4 grid, columns A to H, rows 1 (back) to 4 (front), with lines for suggested moves. |
| Opponents | Heroes, alliances, items and the heroes each bot wants, next opponent first. |
| Window | Always on top by default, A- and A+ to change the size of everything, light or dark theme. Gloam remembers these. |

The win chance is an estimate, not a measurement on the real game. It comes from a small model that Gloam trains on your own saved matches while it runs live. `gloam demo` trains nothing. Training needs a usable GPU, runs at start and after each finished match, and needs at least 4 saved matches. The model is shown only when its lead over the rule "the more expensive board wins" holds on matches it did not train on. Otherwise it is not used. With fewer than 20 matches the figures are marked rough (~). The training code has only been run on made-up matches, and the limit of 20 is a judgment backed by simulated matches only. The model does not see where heroes stand or what items do. The scores behind the tips are hand-set rules, and nobody has measured whether following them wins more games.

## Implementation notes

Each row starts with how far it has been checked. Tested live means run with the real game in a match, and nothing is at that level yet. A passing CI run uses made-up data and says nothing about the game.

| Part | Notes |
| --- | --- |
| Input | Not tested. `gloam setup` writes a config file that points at a listener on `127.0.0.1:3737`. Gloam expects the game to read that file and POST its match state to the listener, and the listener refuses requests that carry an `Origin` header (unit-tested). Whether Underlords reads the file and posts anything has not been tried. |
| Bot check | Not tested, and open. Advice needs 8 players seen, 7 of them flagged as bots, and you as the human. Gloam recomputes this from the player states it holds, so a reset of the match state, for example when a slot changes between human and bot, makes it forget an earlier human. |
| Review | Inferred from the log. Gloam reads the post-match statistics records in `console.log`. Field meanings were worked out from real logs, not from Valve documentation, and the format is only known from Ranked Turbo. A record that is cut off, or has no valid place or no rounds, is left out (covered by a unit test on made-up log text). Other cut-off shapes have not been tried. |
| Rating line | Inferred from the log. Review prints the change in a score field of the log. It is not MMR: MMR is not available to Gloam. A match without a usable score pair adds nothing to the summed change, and its own line leaves out the rating. The summary prints +0 when no match in it has a score pair, and also when the changes add up to zero. |
| Model | Not tested on real matches. Logistic regression on heroes, stars, price, alliances, level and item tiers. It trains on the GPU at start and after each finished match once enough matches are saved. Without a usable GPU, training stays off. |
| Game data | Possibly out of date. Heroes, items and alliances for build 543 (7 December 2021) from public data repositories. The source repositories declare no license, so Gloam took numbers and names from them, no code. |
| Privacy | Account numbers are not written to disk. Saved fights hold line-ups, not names. |

## Roadmap

| Item | Status | Basis |
| --- | --- | --- |
| First run against the real game in a bot match | Needs a live test | Not tested |
| Remember a human player for the whole match | Open | Not tested |
| Review: show "not available" instead of +0 when no match has a score pair | Open | Inferred from the log |
| Release binary with checksums | Not started | n/a |
| Check game data against the current client build | Not started | Not tested |

## Docs

| Document | Contents |
| --- | --- |
| [Game data](docs/GAME-DATA.md) | Where the numbers about heroes, items and alliances come from |
| [Testing](docs/TESTING.md) | The first test with the real game, step by step |
| [Known issues](docs/KNOWN-ISSUES.md) | What is unproven or unfixed, and why |
| [Contributing](CONTRIBUTING.md) | Folder layout, local checks, language rule |
| [Security](SECURITY.md) | How to report a problem privately |

## License and trademarks

MIT License, see [LICENSE](LICENSE). Copies keep the line "Copyright (c) 2026 dummJo" and the license text. There is no warranty. Dependencies keep their own licenses.

Gloam is an independent project. It is not made, endorsed or sponsored by Valve. Dota Underlords and Steam are trademarks of Valve. The hero icons in the window are original drawings, not Valve artwork.
