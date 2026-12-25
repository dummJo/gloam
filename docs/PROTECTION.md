# Distribution controls and limits

Public source can be viewed, cloned and forked. A recipient can still analyze a compiled binary. The
[license](../LICENSE) sets legal terms, not a technical barrier. Section 1 requires prior written permission
subject to sections 5 to 8. Section 4 prohibits reverse engineering to the extent permitted by applicable law.
See [Requesting written permission](PERMISSION.md).

Control repository access and who receives the package. Never put secrets or private source in a public
repository, including its history. Keep private source in a restricted repository, run logic that must remain
private on the server side, and keep credentials in a secret manager. Removing a file from an archive does not
remove it from a repository.

## Binary package

Run `cargo xtask package`. It needs nothing but the Rust toolchain and works locally. It does not upload files, create
tags or publish a release.

1. `cargo metadata --format-version 1 --no-deps --locked` identifies the package, version and binary targets.
   The tool expects one package with binaries in `crates/`. It checks the native executables reported by the locked release
   build against those targets. It does not copy the release directory.
2. `dist/release-manifest.toml` permits those executables and the listed documents. Denied names and directories
   take precedence. The tool checks each candidate before copying it to temporary staging. Links, unexpected
   entries, missing files and byte changes after scanning stop packaging. Files elsewhere in the checkout and
   build side files are not candidates.
3. The scanner reads each document as UTF-8 in full. It checks for private key headers, token prefixes, access
   key identifiers and password assignments. It checks local paths in documents and executable bytes, including
   UTF-16LE. It checks account references in text and counts the account name in binary bytes. Ordinary words
   in prose are not necessarily account references. In binaries, complete compiler and linker identification
   strings (GCC, Clang, LLD) do not count, because they name the distribution, which can equal the account name. These patterns can miss secrets or flag harmless data.
4. `dist-out/<package>-<version>-<target>.zip` contains the checked bytes in path order with fixed timestamps
   and file modes. `contents.json` lists each member's path, byte size and SHA-256. `SHA256SUMS` covers the ZIP
   and the JSON file. These checksums detect changes against a trusted copy, not who supplied it. Fixed ZIP
   metadata does not make independently compiled binaries identical.

Use `--root DIR` for another workspace and `--out DIR` for a dedicated output directory. A rejected scan
does not replace earlier outputs. Use a fresh directory and check the exit status. `--skip-build` checks an
existing build for testing. It does not establish that the binary corresponds to the current source.

## Release profile and paths

`strip = "symbols"` asks the linker to strip symbols where supported. `debug = false` disables Rust debug
information for this profile. Neither setting guarantees the absence of readable names or a separate MSVC
PDB. Keep PDBs, dSYM bundles, debug files, linker maps and Cargo intermediates out of the package.
Thin LTO and one code generation unit affect optimization. `panic = "abort"` terminates on panic rather than
unwinding. These settings do not control access.

The build maps the workspace, `CARGO_HOME` (default: `.cargo` under the home directory) and `rustc --print sysroot`
to `/workspace`, `/cargo` and `/toolchain`. The tool computes the prefixes at runtime and appends
`--remap-path-prefix` options to `RUSTFLAGS`, including both slash styles on Windows. It uses
`CARGO_ENCODED_RUSTFLAGS` for paths with spaces or an existing encoded flag list. Environment flags take
precedence over Cargo configuration flags. Remapping does not cover every path a linker or build script can add.


## Source archives

For `git archive`, `.gitattributes` marks four entries `export-ignore`:

- `.github/` contains hosted automation and dependency update settings.
- `AGENTS.md` contains local coding instructions.
- `CLAUDE.md` points to those instructions.
- `upstream.json` records developer tool pins for the upstream check, not Cargo dependencies.

The source archive supports `cargo build --locked`. Use a checkout for repository checks that read the omitted
files and for the program generator. `export-ignore` does not limit `git clone`, GitHub's web view, the API or
forks. Whether GitHub's source ZIP and tarball downloads honor these rules is **not verified**.

## Pre-release checklist

- Confirm the intended revision, recipients, license scope and repository access. Review dependency licenses
  and required notices. This package does not collect third-party notices. Resolve any missing notices before
  distribution.
- Use a clean checkout. Run formatting, Clippy, workspace tests and the license and language guards. Review the manifest, documents and build environment for private data.
- Run the packager without `--skip-build`. Stop on a nonzero exit. Review the path counts and package inventory.
- Verify both checksums, extract in a new directory and compare each file against `contents.json`. Check the
  extracted executable's help, version if supported, argument errors and normal operation.
- Review the final files and the [reporting policy](../SECURITY.md) before deciding whether to distribute.
