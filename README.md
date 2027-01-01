<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/hero-dark.svg">
  <img src="docs/images/hero-light.svg" alt="Gloam by DummVinci. Dota Underlords match review and experimental live advice for matches against bots. An illustrated board shows a suggested move." width="100%">
</picture>

# Gloam

Gloam is an independent companion for Dota Underlords. The integrated build summarizes finished matches from `console.log`. The post-match record format has been checked only on Ranked Turbo logs. Live advice is designed for matches against bots and has not been tested with the real game.

> [!IMPORTANT]
> This integration branch contains advisor, post-match review and the Windows desktop app. The demo uses synthetic data; real-game integration and win-rate improvement are not established. The upstream main branch is not changed by this local work.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/flow-dark.svg">
  <img src="docs/images/flow-light.svg" alt="During a match, Gloam is designed to advise only against bots; the player makes every move. After the match, review reads supported log records without talking to the running game." width="100%">
</picture>

[![Three Gloam demo windows showing the shop and board, an Underlord pick, and the battle phase.](docs/images/gloam.png)](docs/images/gloam.png)

*Screenshot from `gloam demo`. The match is synthetic, not a recording of a real game. The names shown are bots, not real players, and no account IDs appear. Demo mode does not train a model or show a win chance.*

## Quickstart

Build the development branch on 64-bit Windows with [Rust](https://rustup.rs) 1.97 or newer:

```powershell
# Run from the integrated checkout.
cargo build --release --locked -p gloam-cli
```

The executable is `target\release\gloam.exe`. Try the demo without installing or running the game. For visual QA, `gloam demo --screenshot demo.ppm` captures only the synthetic app viewport and closes; it never reads the desktop or a live match. Choose another sample with `--scene underlord`, `fight`, or `after-fight`:

```powershell
.\target\release\gloam.exe demo
```

To review finished matches:

```powershell
.\target\release\gloam.exe review
.\target\release\gloam.exe review --last 3
```

Review reads `console.log` and up to three rotated copies in Underlords' `game\dac` folder. It writes nothing, counts only supported complete post-match records and does not estimate MMR. If it cannot find the game, pass the game folder with `--game`. On Windows, redirect CLI output to a file because the graphical executable does not open a console.

Run `gloam.exe install` to copy the executable and create a desktop shortcut; no install is required for the demo. `gloam.exe setup --remove` removes only Gloam's game-state configuration. Live tips are hidden after a 25-second feed gap or a damaged message until fresh match data is verified.

## Startup update check

The main Gloam window checks the public GitHub branch used to build the app
once at launch, asynchronously. It reads the exact branch from the public
Git ref advertisement over HTTPS, then falls back to the GitHub API if
necessary. Each curl request is bounded to eight seconds and uses no Git
credential helper. The installed binary includes its upstream revision,
build revision and channel. The status names the compared channel. If the
published revision differs, the status links to GitHub for review; Gloam
does not download or install anything automatically. Offline or invalid
responses display an unavailable status; builds without verified metadata
show that no channel is configured. The synthetic demo and Notes & Checklist
do not perform this request. Run `gloam.exe check-update` to show the result,
or use `gloam.exe --no-window check-update > status.txt` for scripts.

## Workspace

On startup, a short, skippable codex introduction reports the local
workspace and GitHub status without blocking on the network. The waiting
screen offers **Notes & Checklist** and **Review finished matches**. These
run separately from bot practice. For a synthetic introduction capture,
use gloam.exe demo --scene startup --screenshot startup.ppm.

## Companion for ranked or casual matches

Open **Notes & Checklist** from the Gloam workspace. It runs in an isolated window containing only a player-written scratchpad, checklist and links; it never reads game state, opens a listener, predicts outcomes, or sends inputs. Use the pin toggle to move it behind the game. Unsaved drafts and conflicting saves are retained for editing or copying, not silently discarded. The Prepare tab offers an opt-in checklist and personal reflection prompts; the Notes, Checklist and References tabs keep player-managed material local. Review completed matches afterward with `gloam.exe review --window --last 3`. In exclusive fullscreen, window placement is controlled by Windows and the game.

![Synthetic Companion preview](docs/images/companion.png)

For a specific synthetic tab capture, use `gloam.exe companion --preview notes.ppm --preview-tab notes` (also `prepare`, `checklist`, `references`).

## Account risk

> [!CAUTION]
> Valve has not said that a helper like Gloam is allowed. Gloam cannot promise your account is safe. Read sections 4.B (Cheating) and 4.C (Automation) of the [Steam Subscriber Agreement](https://store.steampowered.com/subscriber_agreement/).

Gloam does not send inputs to the game, read its memory, or hide itself. Live advice could still be judged an unfair advantage. The live window is intended only for matches against bots. Its human-player check has not been tested with the real game. Observed evidence of a second human now disables live advice for the remainder of the process; ambiguous resets cannot re-enable it. Reopen only after the match has ended and a new bot match is started. See [known issues](docs/KNOWN-ISSUES.md) and [first live test plan](docs/TESTING.md).

## Working on the integrated build

`crates/gloam-core` holds game logic and review, `gloam-learn` contains training, `gloam-desktop` handles the Windows interface and local feed, `gloam-cli` is the thin CLI, and `xtask/` contains repo tooling that does not ship. `upstream.json` records the reviewed tool versions. The workspace is Rust; see the [language policy](docs/LANGUAGE-POLICY.md) for what the guard checks and how exceptions work.

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo test --workspace --locked
cargo deny check        # cargo install cargo-deny --locked
cargo xtask license
cargo xtask guard
cargo xtask upstream
```

`cargo xtask package` builds, scans, and zips a release locally without publishing. See [distribution](docs/DISTRIBUTION.md), [developer tools](docs/TOOLS.md), and [security reporting](SECURITY.md). `rust-version` in `Cargo.toml` is the oldest compiler CI checks. The release profile uses `panic = "abort"` and strips symbols; adjust it if you need backtraces. Do not commit private data or credentials.

## License and trademarks

Gloam uses the [MIT License](LICENSE). Keep the copyright and license text in copies; dependencies retain their own licenses. Gloam is not made, endorsed, or sponsored by Valve. Dota Underlords and Steam are Valve trademarks.
