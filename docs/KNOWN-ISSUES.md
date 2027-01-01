# Known issues and decisions

Things found in review that are not fixed, or fixed only in part, with the reason. Each says what is proven and what
is only suspected.


## Real-game validation remains open

Earlier development tests ran on Linux with made-up matches and a software GPU. Real Underlords integration remains unverified. These points can fail first:

- The cfg file follows the format of other Valve games. That Underlords accepts it as written is an assumption, and so is
  whether the launch option `-gamestateintegration` is needed.
- `rank` is read as stars 1 to 3. The two sources disagree on whether it starts at 0.
- Whether matches against bots can still be started. Recordings from October 2025 show that they could then.
- Always on top is a normal Windows window level. Over exclusive fullscreen it is up to Windows.

## Advice and percentages are estimates

- Scores of the cards and of the board are rules of thumb. Nobody has measured that they win more often.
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

## Integration hardening (2027-01-01)

- Evidence of multiple humans in the current state or incoming payload quarantines the entire payload and closes
  the live gate for the process. A guessed match boundary is not proof of a new match. This intentionally favors
  false refusal over advice during a human match; only reopen Gloam after the match is over and a bot match begins.
- A damaged message or 25-second gap hides old advice. Reconnection requires a fresh roster before tips return.
  Empty heartbeats do not refresh advice. The threshold is a design choice based on the configured 10-second
  heartbeat; real-game cadence has not been verified.
- Review skips incomplete records missing either mode field or a complete line. The final log format is not an
  authenticated end marker; a truncated record that already contains all required fields may still be indistinguishable.
- The logged level score is not a verified MMR metric. No MMR estimate is shown.

## Manual Companion and desktop visual QA

The separate Companion crate contains manual notes, a checklist and copied reference links. It does not consume the
game-state feed, connect to the game, open a listener, or send input. The user can pin or unpin the window. Its
synthetic preview reads no notes file and opens no game. Ranked support means this manual mode and post-match review,
not live recommendations. Exclusive fullscreen may still hide other windows.

System fonts are used to avoid missing glyphs in the Windows build. Advisor screenshot mode renders only synthetic
views, and the palette test checks text contrast (at least 4.5:1) and key control borders (at least 3:1).
The verified screenshots show the Windows renderer, not real-match behavior.

## Bot-only quick choices

Upgrade and Pivot are evaluated independently against affordable purchases and available bench space.
Pivot compares valid board replacements rather than presuming that the cheapest unit should leave;
it will not displace a higher-value unit solely for a new alliance. Cell suggestions are planner
heuristics, not guaranteed optimal moves. Lobby frequencies summarize the observed active bot alliances,
not live online meta. Model estimates are not guarantees; a rough model contributes zero ranking weight.

Auto is the default priority for new settings and can be overridden manually by choosing any of the four
strategies. It prioritizes low HP, an affordable immediate star upgrade, filling an empty board slot,
a low-HP losing streak, or healthy-player interest building, in that order. These thresholds are design
heuristics, not measured optimal policies. The resolved priority is shared by the action and shop lists;
no recommendation or automatic strategy selection is available without the verified bot gate.
