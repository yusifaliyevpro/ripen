// Compares ripen 2 with ripen 1.6.0, which was written in TypeScript, in a real terminal. Both run as npm installs them.
// Usage: cargo build --release
//        node bench/compare.mjs <folder where node-pty and ripencli@1.6.0 are installed>
// Writes the medians to results.json. `node assets/generate.mjs` draws the chart in the readme from it.
import { execFileSync, spawnSync } from "node:child_process";
import { copyFileSync, cpSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { gzipSync } from "node:zlib";

const tools = resolve(process.argv[2] ?? ".");
const pty = createRequire(join(tools, "package.json"))("node-pty");
const root = join(import.meta.dirname, "..");
/** The project that ripen checks. */
const project = join(root, "docs");
const program = process.platform === "win32" ? "ripen.exe" : "ripen";
const binary = join(root, "target/release", program);
const bundle = join(tools, "node_modules/ripencli/dist/cli.js");

const home = mkdtempSync(join(tmpdir(), "ripen-bench-"));
// The same folders as after `npm install`.
const modules = join(home, "node_modules");
const system = join(modules, `ripencli-${process.platform}-${process.arch}`);
mkdirSync(system, { recursive: true });
copyFileSync(binary, join(system, program));
writeFileSync(join(system, "package.json"), "{}");
cpSync(join(root, "npm"), join(modules, "ripencli"), { recursive: true });

const programs = {
  typescript: [process.execPath, [bundle]],
  rust: [process.execPath, [join(modules, "ripencli/bin/ripen.js")]],
  "without Node.js": [binary, []],
};

const STARTS = 15;
/** Terminals and npm vary a lot. The numbers in the readme are from 20. */
const SCANS = Number(process.env.SCANS ?? 6);
const KEYS = 14;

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

/** Memory and processor time so far, together with the program that a launcher started. */
function usage(pid) {
  if (process.platform !== "win32") return null;
  const command = `$ids = @(${pid}) + @((Get-CimInstance Win32_Process -Filter "ParentProcessId=${pid}" | Where-Object Name -ne "conhost.exe").ProcessId)
    $p = Get-Process -Id $ids; "$(($p | Measure-Object PeakWorkingSet64 -Sum).Sum) $(($p | ForEach-Object { $_.TotalProcessorTime.TotalMilliseconds } | Measure-Object -Sum).Sum)"`;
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
  // Or older versions open with the question about an update.
  rmSync(join(home, ".config/ripen/update-check.json"), { force: true });
  const start = performance.now();
  const terminal = pty.spawn(file, args.concat("-a"), { cols: 100, rows: 30, cwd: project, env });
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
  size("rust", binary);
  size("without Node.js", binary);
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
  const version = spawnSync(binary, ["--version"], { encoding: "utf8" }).stdout.trim();
  writeFileSync(join(root, "bench/results.json"), `${JSON.stringify({ version, ...table }, null, 2)}\n`);
  for (const metric of ["first screen (ms)", "list with live data (ms)", "key to screen (ms)"]) {
    const ranges = Object.entries(results).map(([name, result]) => `${name} ${range(result[metric])}`);
    console.log(`${metric}: ${ranges.join(", ")}`);
  }
} finally {
  rmSync(home, { recursive: true, force: true });
}
process.exit(0);
