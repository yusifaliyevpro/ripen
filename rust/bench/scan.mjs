// Measures only the scan: time, peak memory and processor time.
// Usage: cargo build --release --example scan
//        node rust/bench/scan.mjs <folder of the project to check> <name>=<path of a build> ...
import { execFileSync, spawn } from "node:child_process";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";

const RUNS = Number(process.env.RUNS ?? 5);
const [project, ...builds] = process.argv.slice(2);
const programs = builds.map((build) => build.split("="));
const homes = programs.map(() => mkdtempSync(join(tmpdir(), "ripen-scan-")));
const median = (values) => values.toSorted((a, b) => a - b)[Math.floor(values.length / 2)];

const parse = (line) => {
  const [name, version, date] = line.split(" ");
  return { name, version, time: Date.parse(date) };
};
/** The time of the upload can be up to a second before the official one. */
const isSame = (a, b) => a.name === b.name && a.version === b.version && Math.abs(a.time - b.time) < 1000;

function usage(pid) {
  const command = `$p = Get-Process -Id ${pid}; "$($p.PeakWorkingSet64) $($p.TotalProcessorTime.TotalMilliseconds)"`;
  const output = execFileSync("powershell", ["-NoProfile", "-Command", command], { encoding: "utf8" });
  const [memory, time] = output.trim().replaceAll(",", ".").split(" ").map(Number);
  return { memory: memory / 1024 / 1024, time };
}

async function scan(path, home) {
  const env = { ...process.env, USERPROFILE: home, HOME: home };
  const child = spawn(resolve(path), [], { cwd: project, env, stdio: ["pipe", "pipe", "inherit"] });
  let output = "";
  await new Promise((done, fail) => {
    child.on("exit", () => fail(new Error(`${path} stopped`)));
    child.stdout.on("data", (data) => {
      output += data;
      if (/^done/m.test(output)) done();
    });
  });
  const used = usage(child.pid);
  child.removeAllListeners("exit");
  child.stdin.end();
  const [time, ...packages] = output.trim().split(/\r?\n/);
  return { "scan (ms)": Number(time), "peak memory (MB)": used.memory, "processor (ms)": used.time, packages };
}

const results = programs.map(() => []);
try {
  for (let run = 0; run < RUNS; run++) {
    for (const [i, [, path]] of programs.entries()) results[i].push(await scan(path, homes[i]));
  }
  const table = {};
  for (const [i, [name]] of programs.entries()) {
    const [first, ...others] = results[i];
    for (const metric of ["scan (ms)", "peak memory (MB)", "processor (ms)"]) {
      const row = (table[metric] ??= {});
      row[`${name}, first`] = Math.round(first[metric]);
      row[`${name}, again`] = Math.round(median(others.map((result) => result[metric])));
    }
  }
  console.table(table);
  const [expected, ...answers] = results.map((runs) => runs.at(-1).packages.slice(0, -1).map(parse));
  for (const [i, answer] of answers.entries()) {
    const others = expected.filter((entry, j) => !answer[j] || !isSame(entry, answer[j]));
    console.log(`${programs[i + 1][0]}: ${expected.length - others.length} of ${expected.length} answers are the same`);
    for (const { name, version, time } of others) console.log(`  ${name} ${version} ${new Date(time).toISOString()}`);
  }
} finally {
  for (const home of homes) rmSync(home, { recursive: true, force: true });
}
