// Runs the install scripts for this system the way users do, with downloads from a server on this computer.
// Usage: node install/test.mjs <folder from install/pack.sh>
import { spawn, spawnSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, realpathSync, rmSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import { delimiter, join } from "node:path";

const release = process.argv[2];
const isWindows = process.platform === "win32";
const program = isWindows ? "ripen.exe" : "ripen";
const version = readFileSync(join(import.meta.dirname, "../Cargo.toml"), "utf8").match(/^version = "(.+)"$/m)[1];
const work = realpathSync(mkdtempSync(join(tmpdir(), "ripen-scripts-")));

let isDamaged = false;
/** Like GitHub: first to another address, and then without saying that it is text. */
const server = createServer((request, response) => {
  const [, kind, name] = request.url.match(/^\/(?:latest\/download|download\/v[^/]+|(files))\/([\w.-]+)$/) ?? [];
  if (!name || !existsSync(join(release, name))) return response.writeHead(404).end();
  if (!kind) return response.writeHead(302, { location: `/files/${name}` }).end();
  const data = readFileSync(join(release, name));
  if (isDamaged && /^ripen-/.test(name)) data[data.length >> 1] ^= 1;
  response.writeHead(200, { "content-type": "application/octet-stream" }).end(data);
});
await new Promise((done) => server.listen(0, done));
const releases = `http://localhost:${server.address().port}`;

const run = (command, args, env = {}) =>
  new Promise((done) => {
    // Without any other ripen, so that the scripts don't find one.
    const path = process.env.PATH.split(delimiter).filter((folder) => !existsSync(join(folder, program)));
    const all = { ...process.env, HOME: work, LOCALAPPDATA: work, RIPEN_NO_PATH: "1", RIPEN_RELEASES: releases, ...env };
    for (const key of Object.keys(all)) if (key.toLowerCase() === "path") delete all[key];
    all.PATH = [env.FIRST, ...path].filter(Boolean).join(delimiter);
    const child = spawn(command, args, { env: all });
    let output = "";
    for (const stream of [child.stdout, child.stderr]) stream.on("data", (data) => (output += data));
    child.on("close", (code) => done({ code, output: output.trim() }));
  });

const shells = isWindows
  ? { "Windows PowerShell": ["powershell", "-NoProfile", "-ExecutionPolicy", "Bypass", "-Command"], "PowerShell 7": ["pwsh", "-NoProfile", "-Command"], "Command prompt": ["cmd", "/d", "/s", "/c"] }
  : { sh: ["sh", "-c"], bash: ["bash", "-c"] };
const line = (shell) => {
  if (!isWindows) return `curl -fsSL ${releases}/latest/download/install.sh | sh`;
  const inner = `irm ${releases}/latest/download/install.ps1 | iex`;
  // The command that ripen suggests for updates.
  return shell === "Command prompt" ? `powershell -c "${inner}"` : inner;
};

let failed = false;
const check = (name, isRight, output) => {
  console.log(`${isRight ? "✓" : "✗"} ${name}`);
  if (!isRight) {
    failed = true;
    console.log(output);
  }
};
const installed = async (folder) => existsSync(join(folder, program)) && (await run(join(folder, program), ["--version"])).output === version;

for (const [shell, [command, ...args]] of Object.entries(shells)) {
  if (spawnSync(command, isWindows && command !== "cmd" ? ["-NoProfile", "-Command", "1"] : ["--version"]).error) {
    console.log(`- ${shell} isn't installed`);
    continue;
  }
  const start = (env) =>
    new Promise((done) => {
      const words = [...args, line(shell)];
      if (shell !== "Command prompt") return done(run(command, words, env));
      // Node.js would quote the quotes.
      writeFileSync(join(work, "update.cmd"), `@${line(shell)}\r\n`);
      done(run(command, [...args, join(work, "update.cmd")], env));
    });
  const folder = join(work, shell.replaceAll(" ", "-"), "with space");

  isDamaged = true;
  const damaged = await start({ RIPEN_INSTALL: folder });
  check(`${shell}: refuses a damaged download`, damaged.output.includes("checksum") && !existsSync(folder), damaged.output);
  isDamaged = false;

  const fresh = await start({ RIPEN_INSTALL: folder });
  check(`${shell}: installs ripen ${version}`, fresh.code === 0 && (await installed(folder)), fresh.output);

  // An older one, which is large enough to be the real program, and is found in the PATH.
  writeFileSync(join(folder, program), Buffer.alloc(1_200_000), { mode: 0o755 });
  const update = await start({ FIRST: folder });
  check(`${shell}: updates ripen where it is`, update.code === 0 && (await installed(folder)), update.output);
  check(`${shell}: leaves nothing else behind`, readdirSync(folder).join() === program, readdirSync(folder).join());
}
const standard = isWindows ? join(work, "Programs", "ripen") : join(work, ".local", "bin");
const [command, ...args] = Object.values(shells)[0];
const first = await run(command, [...args, line("")]);
check("uses the usual folder without a wish", await installed(standard), first.output);
console.log(first.output);


// Changes the settings of the user, so only where nobody minds.
if (isWindows && process.env.CI) {
  const query = async () => (await run("reg", ["query", "HKCU\\Environment", "/v", "Path"])).output.match(/REG_\w+\s+.*/)?.[0] ?? "";
  await run("reg", ["add", "HKCU\\Environment", "/v", "Path", "/t", "REG_EXPAND_SZ", "/d", "%USERPROFILE%\\tools", "/f"]);
  for (let i = 0; i < 2; i++) await run(command, [...args, line("")], { RIPEN_NO_PATH: "" });
  const path = await query();
  check("adds the folder to the PATH once, and keeps the rest", /^REG_EXPAND_SZ\s+/.test(path) && path.endsWith(`%USERPROFILE%\\tools;${standard}`), path);
}

server.close();
rmSync(work, { recursive: true, force: true, maxRetries: 5 });
process.exit(failed ? 1 : 0);
