// Compares the TypeScript and the Rust version of ripen in a real terminal, on ripen's own project.
// Usage: pnpm build && cargo build --release --manifest-path rust/Cargo.toml
//        node rust/bench/compare.mjs <folder of a package that has node-pty installed>
// Writes the medians to results.json. `node rust/assets/generate.mjs` draws the chart from it.
import { execFileSync, spawnSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { gzipSync } from "node:zlib";

const pty = createRequire(join(resolve(process.argv[2] ?? "."), "package.json"))("node-pty");
const root = join(import.meta.dirname, "../..");
const binary = join(root, `rust/target/release/ripen${process.platform === "win32" ? ".exe" : ""}`);
/** `RIPEN_BUNDLE` compares with another TypeScript version than the one that was built here. */
const bundle = resolve(process.env.RIPEN_BUNDLE ?? join(root, "dist/cli.js"));
/** More builds of the Rust version can be compared with `name=path`. */
const others = process.argv.slice(3).map((argument) => argument.split("="));
const binaries = [["rust", binary], ...others.map(([name, path]) => [name, resolve(path)])];
const programs = {
  typescript: [process.execPath, [bundle]],
  ...Object.fromEntries(binaries.map(([name, path]) => [name, [path, []]])),
};

const STARTS = 15;
/** Terminals and npm vary a lot. The numbers in the readme are from 20. */
const SCANS = Number(process.env.SCANS ?? 6);
const KEYS = 14;

const home = mkdtempSync(join(tmpdir(), "ripen-bench-"));
const env = { ...process.env, USERPROFILE: home, HOME: home, CI: "false" };
const sleep = (ms) => new Promise((done) => setTimeout(done, ms));
const median = (values) => values.toSorted((a, b) => a - b)[Math.floor(values.length / 2)];
const round = (value) => Number(value.toFixed(1));
const range = (values) => `${Math.min(...values).toFixed(0)}–${Math.max(...values).toFixed(0)}`;
const ignore = () => {};
const results = Object.fromEntries(Object.keys(programs).map((name) => [name, {}]));
const add = (name, metric, value) => (results[name][metric] ??= []).push(value);

function size(name, file) {
  const data = readFileSync(file);
  add(name, "size (KB)", data.length / 1024);
  add(name, "size, gzip (KB)", gzipSync(data, { level: 9 }).length / 1024);
}

/** Memory and processor time so far. */
function usage(pid) {
  if (process.platform !== "win32") return null;
  const command = `$p = Get-Process -Id ${pid}; "$($p.PeakWorkingSet64) $($p.TotalProcessorTime.TotalMilliseconds)"`;
  const [memory, time] = execFileSync("powershell", ["-NoProfile", "-Command", command], { encoding: "utf8" })
    .trim()
    .replaceAll(",", ".")
    .split(" ")
    .map(Number);
  return { memory: memory / 1024 / 1024, time };
}

async function scan(name) {
  const [file, args] = programs[name];
  let output = "";
  let onData = ignore;
  const start = performance.now();
  const terminal = pty.spawn(file, args.concat("-a"), { cols: 100, rows: 30, cwd: root, env });
  const exited = new Promise((done) => terminal.onExit(done));
  terminal.onData((data) => {
    output += data;
    onData();
  });
  const until = (text) =>
    new Promise((done, fail) => {
      const timer = setTimeout(() => fail(new Error(`${name} never showed ${text}`)), 20_000);
      onData = () => {
        if (!output.includes(text)) return;
        clearTimeout(timer);
        onData = ignore;
        done(performance.now());
      };
      onData();
    });

  add(name, "first screen (ms)", (await until("interactive")) - start);
  add(name, "list with live data (ms)", (await until("navigate")) - start);
  await sleep(300);
  for (let i = 0; i < KEYS; i++) {
    output = "";
    const pressed = performance.now();
    terminal.write(i % 2 ? "\x1b[A" : "\x1b[B");
    add(name, "key to screen (ms)", (await until("❯")) - pressed);
    await sleep(40);
  }
  const used = usage(terminal.pid);
  if (used) {
    add(name, "peak memory (MB)", used.memory);
    add(name, "processor time (ms)", used.time);
  }
  terminal.write("\x03");
  await exited;
}

try {
  size("typescript", bundle);
  for (const [name, path] of binaries) size(name, path);
  for (let i = 0; i < STARTS; i++) {
    for (const [name, [file, args]] of Object.entries(programs)) {
      const start = performance.now();
      spawnSync(file, args.concat("--version"), { env });
      if (i > 0) add(name, "ripen --version (ms)", performance.now() - start);
    }
  }
  for (let i = 0; i <= SCANS; i++) {
    const names = Object.keys(programs);
    for (const name of i % 2 ? names.toReversed() : names) await scan(name);
    // The first round only fills caches.
    if (i === 0)
      for (const result of Object.values(results))
        for (const key in result) if (/first|list|key|memory|processor/.test(key)) delete result[key];
  }
  const metrics = Object.keys(results.rust);
  const row = (metric) => {
    const medians = Object.entries(results).map(([name, result]) => [name, round(median(result[metric]))]);
    return [metric, Object.fromEntries(medians)];
  };
  const table = Object.fromEntries(metrics.map(row));
  console.table(table);
  const output = join(root, "rust/bench/results.json");
  if (others.length === 0) writeFileSync(output, `${JSON.stringify(table, null, 2)}\n`);
  for (const metric of ["first screen (ms)", "list with live data (ms)", "key to screen (ms)"]) {
    const ranges = Object.entries(results).map(([name, result]) => `${name} ${range(result[metric])}`);
    console.log(`${metric}: ${ranges.join(", ")}`);
  }
} finally {
  rmSync(home, { recursive: true, force: true });
}
process.exit(0);
