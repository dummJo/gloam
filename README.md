# gloam

TODO: one sentence on what gloam does.

## Layout

```text
crates/gloam-core   library with the logic (unit tests)
crates/gloam-cli    thin binary `gloam` (integration test against the built binary)
xtask/               repository tooling, run as `cargo xtask`; never shipped
upstream.json        versions the developer tools were last reviewed against
```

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

Created from `dummJo/ferrule`.
