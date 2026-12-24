# Contributing to ripen

Thanks for your interest in contributing!

## Setup

You need [Rust](https://rustup.rs) 1.89 or newer.

```bash
git clone https://github.com/yusifaliyevpro/ripen.git
cd ripen
cargo run
```

## Development

```bash
cargo run -- -g                              # run it, here for global packages
cargo test                                   # run the tests
cargo fmt                                    # format the code
cargo clippy --all-targets -- -D warnings    # find common mistakes
```

See [`AGENTS.md`](./AGENTS.md) for how the code is organized, how the npm packages are built, and how releases work. The
website is in `docs/` and needs Node.js and pnpm.

## Submitting a PR

1. Fork the repo and create a branch from `main`.
2. For a bug, add a test that fails without your fix.
3. Run the commands above before opening a PR.
4. Keep PRs focused. One feature or fix per PR.
5. Write a clear PR title, because it appears in the release notes, and explain what changed and why.

## Reporting bugs

Open an issue at [github.com/yusifaliyevpro/ripen/issues](https://github.com/yusifaliyevpro/ripen/issues). Include your
operating system, terminal, package manager and version, and steps to reproduce.

## Dependencies

ripen is one small program. Do not add new dependencies without discussion.
