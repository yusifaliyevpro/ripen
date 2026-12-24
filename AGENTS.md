# AGENTS.md

This file provides guidance to AI coding agents when working with code in this repository.

## Commands

```bash
pnpm build        # Bundle with tsdown → dist/cli.js
pnpm start        # Run the built dist/cli.js
pnpm test         # Run the vitest suite (tests/**)
pnpm test:watch   # Vitest in watch mode
pnpm fmt          # Auto-format with oxfmt
pnpm fmt:check    # Check formatting without writing
pnpm lint         # Lint with oxlint
pnpm lint:fix     # Auto-fix lint issues
pnpm check        # Run all checks via greenly (supports non-TTY and CI terminals) (see below)
```

Tests live in `tests/**` and run with **vitest** (`pnpm test`). Note there is no `pnpm dev` and no `pnpm typecheck` script.

### Verifying a change

`pnpm check` runs [greenly](greenly.config.ts), which executes every check non-interactively in
the same order as CI — safe for both humans and agents:

```bash
pnpm check
```

The individual steps, if you want to run them directly:

```bash
pnpm tsc --noEmit   # 1. TypeScript — type check
pnpm fmt:check      # 2. Oxfmt — format check   (on failure: pnpm fmt)
pnpm lint           # 3. Oxlint — lint check    (on failure: pnpm lint:fix)
pnpm test           # 4. Vitest — run the test suite
pnpm build          # 5. tsdown — build errors
```

### Fixing bugs & regressions (test-first)

**Always write a failing test that reproduces the bug or regression _before_ fixing it.** For
every reported issue:

1. Add a test in `tests/**` that captures the broken behavior, and run it to confirm it **fails**
   for the right reason (it reproduces the actual bug, not a typo in the test).
2. Apply the fix, then run the test to confirm it now **passes**.
3. Run `pnpm check` so the rest of the suite and the other checks stay green.

This applies to all bug fixes, not just obvious regressions — the test is what stops the issue
from silently coming back. For terminal-height / layout behavior, control the viewport by mocking
ink's `useWindowSize` (see `tests/ui/package-list-layout.test.tsx`) rather than mocking
`terminal-size`, which pnpm resolves to ink's own copy.

### The Rust version

`rust/` holds the same app in Rust, on [`ink-tui-rs`](https://github.com/yusifaliyevpro/ink-tui-rs). It isn't part of the
npm package. After changing something in `src/` that users can see, make the same change there:

```bash
node rust/oracle/record.mjs              # record the screens of the TypeScript version again
cargo test --manifest-path rust/Cargo.toml    # shows what the Rust version is missing
```

See [rust/README.md](rust/README.md) for how it works and how it is measured. CI runs its tests on Linux, macOS and
Windows.

## Releases

Releases are fully automated — there is **no changelog file to maintain**.

1. Bump `version` in `package.json` and push to `main`.
2. `.github/workflows/publish.yml` detects the version change, publishes to npm, creates a `v<version>` git tag, and creates a GitHub Release with **auto-generated notes** (`gh release create --generate-notes`).
3. The docs changelog page (`docs/src/app/changelog/page.tsx`) fetches GitHub Releases at runtime (cached hourly), so published releases appear there automatically — no manual entry.

## Architecture

`ripen` is a CLI tool built with **Ink** (React for terminal UIs). Source lives in `src/`, bundled to `dist/cli.js` via tsdown (ESM, Node platform). Dependencies (`ink`, `react`, `nano-spawn`) are **bundled into `dist/cli.js`** — they live in `devDependencies` and tsdown inlines them, so the published package ships a single self-contained file with no runtime `node_modules` to install.

### Data flow

```
cli.tsx  →  detector.ts  →  fetcher.ts  →  app.tsx  →  build-commands.ts
           (pnpm|npm|bun    (outdated)      (TUI)     (build cmd strings)
            |yarn)                        registry.ts
                                       (versions/changelog)
```

1. **`src/cli.tsx`** — Parses argv (`-g`, `--help`, `--version`), calls `getProjectInfo`, renders `<App>`.
2. **`src/detector.ts`** — Detects `pnpm`, `npm`, `bun`, or `yarn` by checking for `bun.lock` / `pnpm-lock.yaml` / `pnpm-workspace.yaml` / `package-lock.json` / `yarn.lock`. Reads project name from `package.json`.
3. **`src/fetcher.ts`** — Reads `package.json` and checks each dependency against the npm registry directly (local mode), or queries package managers for global mode. Handles normalising formats into `OutdatedPackage[]`. See [How the scan works](#how-the-scan-works).
4. **`src/build-commands.ts`** — `buildUpdateCommands` groups selected packages by type (`dependencies`, `devDependencies`, `global`) and returns one `pnpm/npm/bun/yarn add` command **string** per group. It does **not** spawn anything — the commands are copied to the clipboard on confirm (see UI flow below). Actual subprocesses (registry/global queries, `gh auth token`) are spawned via `src/lib/run.ts`, a thin `nano-spawn` wrapper.
5. **`src/registry.ts`** — Fetches version lists from the npm registry and GitHub Releases API for changelogs. Pre-release versions are filtered out unless they carry a dist-tag. Version lists and `/latest` manifests are requested once per package and run (`oncePerPackage`).
6. **`src/config.ts`** — Persists settings (`config.json`), update-frequency tracking (`frequency.json`), the self-update cache (`update-check.json`), and what npm answered about each package (`registry.json`) under `~/.config/ripen/`. The self-update cache holds the latest ripen version seen on npm; a fire-and-forget check refreshes it each run so startup never blocks on the network.
7. **`src/lib/packument.ts`** — Reads npm package documents while they arrive (`PackumentReader`) and picks the version and publish date for a dependency (`findVersion`).
8. **`src/lib/versions.ts`** — Semver parsing, version comparison, range prefix parsing (`^`, `~`, etc.).
9. **`src/lib/utils.ts`** — Cross-platform browser opener, spawned without a shell and only for http(s) URLs (Windows: `rundll32`, macOS: `open`, Linux: `xdg-open`).
10. **`src/types.ts`** — All shared TypeScript types: `PackageManager`, `ProjectInfo`, `OutdatedPackage`, `RipenConfig`, `Screen`, `RegistryVersion`.

### How the scan works

A package's document on npm can be 40 MB of JSON, and ripen needs three short strings of it.

- **Remembered answers.** `registry.json` maps `name`, `name@<channel>` or `name@<major>` to `{ etag, version, published_at }`. The ETag is sent along, and the answer is only used when npm replies 304. `published_at` is `null` when nobody needed the date (then the document is requested in full once somebody does) and `""` when npm has none.
- **Documents are read while they arrive** and never kept. `dist-tags` comes first, so reading stops there when the installed version is up to date.
- **A race for the date.** `time` is at the end of the document. After 1 MB, ripen also asks for `/<pkg>/<version>`, whose undocumented `_npmOperationalInternal.tmp` has the upload time (less than a second off), and uses whatever arrives first.

Don't send the abbreviated-metadata `Accept` header: that format has no `time`, and `/<pkg>/latest` answers it with 406.

### UI / screen state machine

`src/ui/app.tsx` owns a `Screen` union type and drives all screen transitions:

```
(self-update) → loading → list ←→ version-picker
                               ←→ changelog
                               ←→ settings
```

The self-update decision is made synchronously at startup from the cached latest version (see `config.ts`), so the app opens directly on `self-update` (when the cache is newer than the running version) or straight on `loading` — there is no blocking "checking for updates" screen. Skipping the prompt goes to `loading`.

On confirm, the selected install command is copied to the clipboard and the app exits (there is no in-app `updating`/`results` screen).

**Important:** `PackageList` stays mounted even when other screens are active — it is hidden with `display="none"` rather than unmounted, preserving scroll position and selection state.

### UI components

| File                         | Role                                                                                              |
| ---------------------------- | ------------------------------------------------------------------------------------------------- |
| `ui/app.tsx`                 | Screen state machine, all data-fetching side-effects                                              |
| `ui/package-list.tsx`        | Main interactive list with keyboard navigation, scope collapsing                                  |
| `lib/build-rows.ts`          | Row building (grouping by scope/type, filtering, frequency sorting) + row types & color constants |
| `ui/version-picker.tsx`      | Scrollable version picker (fetches from npm registry)                                             |
| `ui/changelog-panel.tsx`     | GitHub release notes viewer                                                                       |
| `ui/settings.tsx`            | Settings screen with toggles                                                                      |
| `ui/settings-toggle.tsx`     | Reusable toggle component                                                                         |
| `ui/self-update-prompt.tsx`  | Prompts user to update ripen itself                                                               |
| `ui/terminal-output-box.tsx` | Displays terminal output during loading                                                           |
| `ui/markdown-line.tsx`       | Minimal inline markdown renderer for changelog bodies                                             |

### Hooks (`src/hooks/`)

| File                     | Role                                                       |
| ------------------------ | ---------------------------------------------------------- |
| `use-packages.ts`        | Package selection, toggling, version picking state         |
| `use-self-update.ts`     | Self-update decision (from cache) + background npm refresh |
| `use-terminal-output.ts` | Terminal output buffer and line handling                   |
