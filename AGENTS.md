# AGENTS.md

This file provides guidance to AI coding agents when working with code in this repository.

ripen is an interactive dependency updater for npm, pnpm, yarn and bun. It is written in Rust, with
[`ink-tui-rs`](https://github.com/yusifaliyevpro/ink-tui-rs) for the terminal, and published on npm as `ripencli`. Up to
version 1.6.0 it was written in TypeScript: look at the tag `v1.6.0` to see how something worked there.

## Commands

```bash
cargo run --release                          # run it in the current folder
cargo test                                   # the test suite
cargo fmt
cargo clippy --all-targets -- -D warnings

node npm/build.mjs <programs>                # put the npm packages together, see below
node npm/test.mjs                            # install them with npm, pnpm, yarn and bun
install/pack.sh <programs> <output>          # pack what a GitHub release offers
node install/test.mjs <output>               # try the install scripts for this system
SCANS=20 node bench/compare.mjs <folder>     # compare the speed with 1.6.0, writes bench/results.json
node assets/generate.mjs                     # draw the charts in the readme from it
```

The website is a project of its own in `docs/`, with pnpm: `pnpm install`, `pnpm dev`, `pnpm fmt`, `pnpm lint`, `pnpm build`.

### Verifying a change

Run `cargo fmt`, then Clippy and the tests. For changes in `npm/`, also run `node npm/test.mjs`. CI runs all of it on Linux,
macOS and Windows.

### Fixing bugs & regressions (test-first)

**Always write a failing test that reproduces the bug or regression _before_ fixing it.** For every reported issue:

1. Add a test in `tests/suite` that captures the broken behavior, and run it to confirm that it **fails** for the right
   reason.
2. Apply the fix, and run the test to confirm that it now **passes**.
3. Run all checks, so that everything else stays green.

## Rules

- ripen never executes commands of the user's project. It copies them to the clipboard.
- No `unsafe`. Comments are short and say why, not what.
- Commits and pull requests have no AI attribution. The readme says openly that AI wrote most of version 2.
- `tests/fixtures/screens.jsonl` holds 45 screens recorded from 1.6.0. When a screen changes on purpose, change the
  expected frame there too, and mention it in the pull request.

## Architecture

```
main.rs  →  detector.rs  →  fetcher.rs  →  ui/app.rs  →  build_commands.rs
           (pnpm|npm|bun    (outdated)      (TUI)        (commands to copy)
            |yarn)                        registry.rs
                                       (versions, changelog)
```

- `main.rs`: options, and what is printed at the end.
- `detector.rs`: finds the package manager by its lock file, the name of the project, and how ripen itself was installed.
- `fetcher.rs`: checks every dependency of `package.json` with the npm registry, or asks the package managers for global
  packages.
- `packument.rs`, `json.rs`, `answers.rs`: reading npm's documents, see below. `http.rs` does the requests.
- `registry.rs`: versions of one package, and changelogs from GitHub. `changelog_file.rs` reads `CHANGELOG.md` files.
- `config.rs`: files in `~/.config/ripen`: settings, how often packages are updated, the latest version of ripen, and what
  npm answered.
- `services.rs`: everything that touches the outside, so that tests can replace it.
- `versions.rs`: versions and ranges. `build_rows.rs`: groups, filters and sorting of the list. `markdown.rs`: changelogs.
- `ui/`: one file for each screen. `app.rs` decides which one shows. The list stays mounted behind the others, so that it
  keeps its position and selection. `hooks/`: selection, self-update and output while loading.

### How the scan works

A package's document on npm can be 40 MB of JSON, and ripen needs three short strings of it.

- **Remembered answers.** `registry.json` in ripen's folder keeps the ETag and the result of every package. When nothing
  has changed since, npm says so in about 15 ms and sends nothing.
- **Documents are read while they arrive** and never kept. The tags come first, so reading stops right there when the
  installed version is up to date.
- **A race for the date.** It is at the end of the document. After 1 MB, ripen also asks for the entry of that one version,
  which has the time of its upload, and uses whatever arrives first.
- `/latest` requests must not send npm's short `Accept` header. They fail with 406 then.

## npm packages

`ripencli` contains only a small launcher, `npm/bin/ripen.js`. The programs are versions of the same package, such as
`2.0.0-win32-x64`, and optional dependencies of it, so package managers download only the one for the system. That way, npm's
trusted publishing has to be set up only once. No install scripts: npm 12 and pnpm block them.

npm shows new versions one by one, minutes after accepting them. `npm/publish.mjs` therefore publishes `ripencli` only when
all programs can be seen. Otherwise, people would install it without its program.

`npm/targets.mjs` lists the systems. A new one has to be added there and in the matrix of `ci.yml`.

## Other ways to install

- `install/install.sh` and `install/install.ps1` are attached to every GitHub release. They aren't on the website on purpose:
  the address is part of every installed ripen (`use_self_update.rs`), and whoever owned the domain later could change what
  people run.
- `cargo install ripencli` builds ripen, and `cargo binstall ripencli` downloads it from the GitHub release. The addresses are
  in `Cargo.toml`. The crate is called `ripencli` because `ripen` is taken.
- `pnpm add -g ripen@gh-release:yusifaliyevpro/ripen` downloads ripen from the GitHub release. pnpm picks the file by its
  name, so the names from `install/pack.sh` have to contain the system and the processor. `pnpm add -g crate:ripencli` works
  as well, but builds it.
- The update prompt has to suggest the way that ripen was installed. `detect_installation` decides by the folder it is in.
  A new way to install needs a case there, with the real path in the tests.

## Releases

Raise `version` in `Cargo.toml`, run `cargo check` to update `Cargo.lock`, and open a pull request. When it is merged,
`publish.yml` runs CI, and then does three things at the same time: it publishes the programs that CI built and tested to npm,
creates the tag and the GitHub release with downloads, and publishes to crates.io. If one of them fails, repeat the failed
job of that run. A new run would see the tag and do nothing. Versions such as `2.1.0-rc.0` go to `ripencli@next`, and users aren't asked to update to them.

The release notes are generated from the pull requests, so give them titles that read well there. There is no changelog
file. The changelog page of the website shows the GitHub releases.

`publish.yml` can't be renamed: npm and crates.io trust it by its name.
