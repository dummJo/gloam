# Known issues and decisions

Things found in review that are not fixed, or fixed only in part, with the reason. Each says what is proven and what
is only suspected.


## Never run with the real game

Fact: the live feed, the tips and the win chance have only run with made-up matches. Parts have run on Windows 11 with an
NVIDIA card: `gloam gpu` finds the card, the listener starts on `127.0.0.1` and survives empty and broken messages, and
`gloam review` reads a real `console.log` (reported in [PR #3](https://github.com/dummJo/gloam/pull/3) with 13 matches; an independent
check of the same log folder later found 8 Ranked Turbo matches, probably because old logs rotate away). Not proven: a real Underlords match with the game sending data to gloam, and any
match against bots. These points can fail first:

- The cfg file follows the format of other Valve games. That Underlords accepts it as written is an assumption, and so is
  whether the launch option `-gamestateintegration` is needed.
- `rank` is read as stars 1 to 3. The two sources disagree on whether it starts at 0.
- Whether matches against bots can still be started. Recordings from October 2025 show that they could then.
- `gloam review` and its "rating": the format of the post-match record is known only from Ranked Turbo matches. That the
  `initial_level_score` and `final_level_score` fields are a rating, and that `position` is the final place, is inferred from
  log data (see `docs/GAME-DATA.md`), not from anything Valve wrote. Matches against bots and other modes have not been seen.
- Always on top is a normal Windows window level. Over exclusive fullscreen it is up to Windows.

## Advice and percentages are estimates

- The suggested moves, the suggested cells and the win chance are suggestions and estimates, not facts about the game.
  Scores of the cards and of the board are rules of thumb. Nobody has measured that they win more often.
- The model is a logistic regression on heroes, stars, price, alliances, level and item tiers. It ignores places and what an
  item does, so moving a hero does not change the percentage. Below 20 matches the percentage is marked as rough and gives
  no points. The limit of 20 is a judgment, backed by simulated matches only.
- The training is small. A faster card does not make the advice better; more recorded matches do.

## A new match that looks like the old one

gloam sees a new match when an opponent changes, the score or the level goes back, or an older message shows 0-0. One case is
left: a match is left before the first result, the next one gives the player the same place, and its messages count on from the
old ones at the same level. Then the tips of the old match stay until the first message about another player.

## A restart in the middle of a match splits its recording

The two halves count as two matches, so one of them may be used to check a model that learned from the other.

## The guards need a build

Fact: the license and language guards are Rust, so `cargo xtask` compiles `xtask/` and its dependencies before it can
check anything, and it cannot run while `xtask/` does not build. A broken `crates/` does not block it, a broken root
manifest does. The upstream check also needs `curl` on the `PATH` (part of Windows 10 and later, macOS and the GitHub
runners): an HTTP client crate would bring C or assembly code into `Cargo.lock`, which the language guard refuses.

## Third-party actions are pinned by tag, not by commit SHA

Fact: `actions/checkout`, `Swatinem/rust-cache`, `EmbarkStudios/cargo-deny-action` are pinned to version tags;
`dtolnay/rust-toolchain` follows a branch (`stable`, `master`) by design. A moved tag or compromised branch would run
in CI with `contents: read` (upstream watch: `issues: write`). Not changed: pinning SHAs without being able to run the
workflows risks breaking CI for a hardening gain that is moderate. To do later: resolve each tag to a commit SHA with
`gh api`, pin, keep the tag in a comment, and let Dependabot update them.

## Floating `stable` toolchain with `-D warnings`

Opinion/probability: a new stable Rust release can add lints that turn a green CI red without any code change, and
`pedantic` clippy makes that more likely. This is intended (early signal), and the weekly CI schedule surfaces it
within a week instead of at the next push. If it becomes noise, pin the toolchain in `rust-toolchain.toml` and bump
it deliberately.

## `rea` install command is not version-pinned

`docs/TOOLS.md` and `upstream.json` use `npx rea-agents@latest setup`. `cargo xtask upstream` verifies that the npm
package's repository URL and license still match the pinned project, but running `@latest` still installs whatever is
published at that moment, including a version you have not reviewed. To do later: install `rea-agents@<pinned>`.

## Registry-only fallback never reports OK

By design. When the GitHub API is unavailable, `cargo xtask upstream` can verify the version, the registry's repository
URL and license, but not archived/fork/rename. The tool then stays `UNKNOWN`, and `--bump` refuses (use `--force`
only after checking by hand).

## Version comparison ignores pre-releases

`1.0.0-rc.1` compares equal to `1.0.0`. Harmless today (crates.io `max_stable_version` and npm `latest` are stable
releases) but wrong if a pin is ever set to a pre-release.
