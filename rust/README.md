# ripen in Rust

The same program as in [`../src`](../src), written with [ink-tui-rs](https://github.com/yusifaliyevpro/ink-tui-rs), a port of Ink. It has the same
screens, keys and options, and uses the same files in `~/.config/ripen`, so both can be used side by side.

```bash
cargo run --release           # check the project in the current directory
cargo test                    # ripen's test suite, ported
cargo clippy --all-targets
```

To work on `ink-tui-rs` at the same time, point `rust/.cargo/config.toml` (ignored by git) to a local copy:

```toml
[patch.crates-io]
ink-tui-rs = { path = "../../../ink-tui-rs/crates/ink-tui-rs" }
```

## How it is checked against the TypeScript version

`node rust/oracle/record.mjs` runs the TypeScript version and records 45 screens with colors, 4,000 lines of Markdown and
the order of 1,500 package names into `tests/fixtures`. The tests compare all of it. Run it again after changing `../src`,
and the tests show what the Rust version is missing.

`SCANS=20 node rust/bench/compare.mjs <folder with node-pty>` measures both versions in a real terminal,
`node rust/assets/generate.mjs` draws the chart in the main readme from that, and
`node rust/bench/scan.mjs <project> <name>=<build of examples/scan>` compares only the scans of several builds.

## How the scan works

A package's document on npm can be 40 MB of JSON, and ripen needs three short strings of it.

- **Remembered answers.** `registry.json` in ripen's folder keeps the ETag and the result of every package. When nothing
  has changed since, npm says so in about 15 ms and sends nothing.
- **Documents are read while they arrive** and never kept (`json.rs`, `packument.rs`). The tags come first, so reading
  stops right there when the installed version is up to date.
- **A race for the date.** It is at the end of the document. After 1 MB, ripen also asks for the entry of that one version,
  which has the time of its upload, and uses whatever arrives first.

## Measurements

Medians on Windows 11 with an i7-12700H and Node.js 26, in a real terminal, on ripen's own project with live data. Both
versions are 1.6.0 and ran in turns.

|                                     | TypeScript | Rust    |
| ----------------------------------- | ---------- | ------- |
| `ripen --version`                   | 158 ms     | 11 ms   |
| First screen                        | 250 ms     | 62 ms   |
| List with live data, checked before | 406 ms     | 173 ms  |
| Key press to updated screen         | 16 ms      | 2 ms    |
| Peak memory                         | 113 MB     | 14 MB   |
| Processor time of the whole run     | 0.70 s     | 0.13 s  |
| Size                                | 933 KB     | 1679 KB |
| Size compressed, as downloaded      | 217 KB     | 901 KB  |

ripen itself takes about 4 ms to its first frame, and the rest is the terminal starting. The list then waits for npm:
about 65 ms for a secure connection and 15 to 25 ms per answer. npm's cache forgets each package after five minutes, and
whoever asks next waits 250 ms or more.

Only the scan of 40 of the biggest packages on npm, compared with the first Rust version, which loaded whole documents:

|                | First version | Now          |
| -------------- | ------------- | ------------ |
| First scan     | 4.0 s, 164 MB | 1.4 s, 15 MB |
| The same again | 4.1 s, 164 MB | 0.2 s, 12 MB |

The TypeScript version needs Node.js, which isn't part of its size. The Rust version needs a download per platform.

## Differences

- After a panic, the program ends with a message in place of Ink's error screen. That makes it a third smaller.
- `ripen` takes the version from `Cargo.toml`, so it has to be changed there too.
- Updating itself still suggests `ripencli` from npm. The Rust version is updated with `cargo install`.
