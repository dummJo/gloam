# Agent rules for this workspace

- Before using `rust-anything` or REA (`morluto/rea`), run `cargo xtask upstream`. If it reports CHECK,
  read the upstream changelog, upgrade, and bump the pin. Do not rely on remembered flags or tool names; read
  `rust-anything --help` and the upstream docs of the installed version.
- Before finishing a change: `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`,
  `cargo xtask license`, `cargo xtask guard`.
- Repository tooling is Rust and lives in `xtask/` (`cargo xtask --help`). Do not add scripts in other languages.
- Keep logic in `gloam-core`; keep the CLI a thin shell. No `unsafe` (forbidden by workspace lint), no `unwrap`/`expect` outside tests.
- REA is for software you own or are authorized to analyze. See `docs/TOOLS.md`.
- Do not commit secrets. `.env` is ignored; commit `.env.example` only.
- gloam only advises, and only in matches against bots. Do not add input to the game, reading of its memory, support for
  matches with people, or anything that hides gloam from detection.
- Facts about the game go into `crates/gloam-core/data/underlords.toml` with their source in `docs/GAME-DATA.md`. Never fill in
  numbers from memory.
- Account numbers and names of players are never written to disk.
