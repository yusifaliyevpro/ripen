<h1>
  <img src="https://raw.githubusercontent.com/yusifaliyevpro/ripen/main/docs/public/icon.svg" alt="" height="34" align="center" />
  ripen
</h1>

> Security-first interactive dependency updater for npm, pnpm, yarn, and bun

[![npm version](https://img.shields.io/npm/v/ripencli?color=3fb950&label=npm)](https://www.npmjs.com/package/ripencli)
[![npm downloads](https://img.shields.io/npm/dm/ripencli?color=3fb950)](https://www.npmjs.com/package/ripencli)
[![node](https://img.shields.io/node/v/ripencli?color=3fb950)](https://www.npmjs.com/package/ripencli)
[![Socket Badge](https://badge.socket.dev/npm/package/ripencli/1.4.0)](https://socket.dev/npm/package/ripencli)
[![CI](https://github.com/yusifaliyevpro/ripen/actions/workflows/ci.yml/badge.svg)](https://github.com/yusifaliyevpro/ripen/actions/workflows/ci.yml)
[![license](https://img.shields.io/npm/l/ripencli?color=3fb950)](https://github.com/yusifaliyevpro/ripen/blob/main/LICENSE)

![ripen banner](https://raw.githubusercontent.com/yusifaliyevpro/ripen/main/docs/public/og.svg)

## Install

```bash
npm install -g ripencli@latest
# or
pnpm add -g ripencli@latest
# or
yarn global add ripencli@latest
# or
bun add -g ripencli@latest
```

npm downloads only the program for your system: Windows, macOS or Linux, on x64 or arm64. No install scripts run. On other
systems, use `ripencli@1`.

### Without Node.js

This starts even faster. The scripts download the program from the
[latest release](https://github.com/yusifaliyevpro/ripen/releases/latest), check it, and can be read there first.

```bash
# macOS and Linux
curl -fsSL https://github.com/yusifaliyevpro/ripen/releases/latest/download/install.sh | sh
```

```powershell
# Windows
irm https://github.com/yusifaliyevpro/ripen/releases/latest/download/install.ps1 | iex
```

Or with pnpm 12.28 or newer:

```bash
pnpm add -g ripen@gh-release:yusifaliyevpro/ripen   # downloads the finished program
pnpm add -g crate:ripencli                          # builds it on your computer
```

Building takes a minute or two, and pnpm downloads its own Rust for it, about 1 GB. Use the first one unless you want to
build ripen yourself.

Or with Rust:

```bash
cargo binstall ripencli   # downloads it, needs cargo-binstall
cargo install ripencli    # builds it
```

## Now in Rust

Version 2 is the same ripen, rewritten in Rust: same screens, keys, options and settings. It shows up twice as fast, and four
times as fast without Node.js.

<p>
  <img src="https://raw.githubusercontent.com/yusifaliyevpro/ripen/main/assets/compare.svg" alt="ripen 2 compared with ripen 1.6.0">
</p>

## Features

- **Security first** — ripen never executes commands. Everything goes to your clipboard; you review and run it yourself
- **Interactive TUI** — navigate packages with arrow keys, select with space
- **Publish age** — shows how long ago the latest version was published (yellow if < 1 day, useful for spotting freshly published packages before trusting them)
- **Version picker** — choose any specific version from the npm registry, not just latest
- **Changelog viewer** — see GitHub release notes before you update
- **npm, pnpm, yarn & bun** — auto-detects your package manager
- **Global packages** — check global installs across all\* package managers
- **Show all packages** — `ripen --all` lists every dependency, not just outdated ones (great for checking changelogs or downgrading)
- **Self-update** — notifies you when a new version of ripen is available
- **Major bump warnings** — highlights potentially breaking updates
- **Scope grouping** — optionally group scoped packages (e.g. `@heroui/*`) together
- **Frequency sorting** — packages you update often can be surfaced to the top

## Usage

```bash
# Check current project
ripen

# Check global packages (scans npm, pnpm, and yarn)
ripen -g

# Show all packages, not just outdated ones
ripen --all

# Show all global packages, not just outdated ones
ripen -g -a

# Help
ripen --help
```

## Controls

| Key         | Action                         |
| ----------- | ------------------------------ |
| `↑ ↓`       | Navigate packages              |
| `PgUp PgDn` | Scroll a full page             |
| `Tab`       | Jump between groups            |
| `← →`       | Collapse / expand scope groups |
| `space`     | Toggle select                  |
| `v`         | Pick specific version          |
| `c`         | View changelog / release notes |
| `enter`     | Copy update command & exit     |
| `s`         | Open settings                  |
| `esc`       | Cancel / go back               |

## How it works

1. Reads your `package.json` and checks each dependency against the npm registry directly
2. Detects your package manager from the lock file (`bun.lock`, `pnpm-lock.yaml`, `package-lock.json`, or `yarn.lock`)
3. Shows outdated packages in a colorful interactive list (use `--all` to show every package, including up-to-date ones)
4. Press `v` on any package to pick a specific version from the npm registry
5. Press `c` to see GitHub release notes between your current and target version
6. Select the ones you want and press `enter` — ripen copies the exact update command to your clipboard and exits

## Settings

Press `s` to open the settings screen. Settings are persisted at `~/.config/ripen/config.json`.

| Setting                    | Default | Description                                                                                          |
| -------------------------- | ------- | ---------------------------------------------------------------------------------------------------- |
| Sort by update frequency   | Off     | Packages you update often appear at the top                                                          |
| Separate dev dependencies  | On      | Show dependencies and devDependencies in separate groups                                             |
| Enable scope grouping      | Off     | Group scoped packages under their scope prefix                                                       |
| Show grouped scopes on top | Off     | Grouped scopes appear before ungrouped packages                                                      |
| Grouped scopes             | —       | List of scopes to group (e.g. `@heroui`, `@radix-ui`)                                                |
| SFW Firewall               | Off     | Prepend `sfw` before every generated command (requires [sfw](https://github.com/SocketDev/sfw-free)) |

When using `ripen -g`, all available package managers (npm, pnpm, yarn) (except bun) are checked in parallel so you see every global package in one place. Bun is not included in global checking because it doesn't provide a JSON output for its outdated command.

## Rewritten by AI

Most of version 2 was rewritten from TypeScript by Claude Opus 5.6, in its High and Extra High modes, and directed by me. Its
tests include ripen's own test suite, and 45 screens that were recorded from version 1.6.0 and have to look the same, down to
the colors. The user interface runs on [`ink-tui-rs`](https://github.com/yusifaliyevpro/ink-tui-rs), a port of
[Ink](https://github.com/vadimdemedes/ink) that was made for this.

## License

LGPL-2.1-or-later © [Yusif Aliyev](https://yusifaliyevpro.com)
