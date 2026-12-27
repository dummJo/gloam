<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/hero-dark.svg">
  <img src="docs/images/hero-light.svg" alt="Gloam by DummVinci. Dota Underlords match review and experimental live advice for matches against bots. An illustrated board shows a suggested move." width="100%">
</picture>

# Gloam

Gloam is an independent companion for Dota Underlords. The development build summarizes finished matches from `console.log`. The post-match record format has been checked only on Ranked Turbo logs. Live advice is designed for matches against bots and has not been tested with the real game.

> [!IMPORTANT]
> `main` still builds a placeholder that prints a greeting. It does not include the demo, match review, or live advice. There is no release binary yet; use the development branch below to build the app.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/flow-dark.svg">
  <img src="docs/images/flow-light.svg" alt="During a match, Gloam is designed to advise only against bots; the player makes every move. After the match, review reads supported log records without talking to the running game." width="100%">
</picture>

[![Three Gloam demo windows showing the shop and board, an Underlord pick, and an item pick.](docs/images/gloam.png)](docs/images/gloam.png)

*Screenshot from `gloam demo`. The match is synthetic, not a recording of a real game. The names shown are bots, not real players, and no account IDs appear. Demo mode does not train a model or show a win chance.*

## Quickstart

Build the development branch on 64-bit Windows with [Rust](https://rustup.rs) 1.97 or newer:

```powershell
git clone --branch dummvinci/awesome-einstein-13br4s https://github.com/dummJo/gloam
cd gloam
cargo build --release --locked -p gloam-cli
```

The executable is `target\release\gloam.exe`. Try the demo without installing or running the game:

```powershell
.\target\release\gloam.exe demo
```

To review finished matches:

```powershell
.\target\release\gloam.exe review
.\target\release\gloam.exe review --last 3
```

Review reads `console.log` and up to three rotated copies in Underlords' `game\dac` folder. It writes nothing and skips records it does not recognize. If it cannot find the game, pass the game folder with `--game`.

## Account risk

> [!CAUTION]
> Valve has not said that a helper like Gloam is allowed. Gloam cannot promise your account is safe. Read sections 4.B (Cheating) and 4.C (Automation) of the [Steam Subscriber Agreement](https://store.steampowered.com/subscriber_agreement/).

Gloam does not send inputs to the game, read its memory, or hide itself. Live advice could still be judged an unfair advantage. The live window is intended only for matches against bots. Its human-player check has not been tested with the game and has a known gap: a match-state reset can make it forget a human it saw earlier. See the development snapshot's [known issues](https://github.com/dummJo/gloam/blob/2001ecff67fa9ff7c4b0b7e5fa64c171f57f358b/docs/KNOWN-ISSUES.md) and [first live test plan](https://github.com/dummJo/gloam/blob/2001ecff67fa9ff7c4b0b7e5fa64c171f57f358b/docs/TESTING.md).

## Working on `main`

`crates/gloam-core` holds the library, `crates/gloam-cli` is the thin CLI, and `xtask/` contains repo tooling that does not ship. `upstream.json` records the reviewed tool versions. The workspace is Rust; see the [language policy](docs/LANGUAGE-POLICY.md) for what the guard checks and how exceptions work.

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
