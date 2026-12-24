// Installs the packages from `npm/build.mjs` with every package manager, from a small registry on this computer.
// Usage: node npm/test.mjs [folder with the packages]
import { execSync, spawn, spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";

const packages = resolve(process.argv[2] ?? join(import.meta.dirname, "../dist/npm"));
const work = mkdtempSync(join(tmpdir(), "ripen-install-"));
const isWindows = process.platform === "win32";

// Pack them with pnpm, like the release does.
const versions = {};
const files = {};
for (const folder of readdirSync(packages)) {
  const cwd = join(packages, folder);
  const [{ filename }] = [JSON.parse(execSync(`pnpm pack --json --pack-destination "${work}"`, { cwd, encoding: "utf8" }))].flat();
  const file = resolve(cwd, filename);
  const data = readFileSync(file);
  const manifest = JSON.parse(readFileSync(join(cwd, "package.json"), "utf8"));
  const name = `${manifest.name}-${manifest.version}.tgz`;
  files[`/${name}`] = data;
  versions[manifest.version] = {
    ...manifest,
    dist: { tarball: name, shasum: createHash("sha1").update(data).digest("hex"), integrity: `sha512-${createHash("sha512").update(data).digest("base64")}` },
  };
}
const version = Object.keys(versions).find((one) => versions[one].bin);

const server = createServer((request, response) => {
  const path = decodeURIComponent(request.url.split("?")[0]);
  if (files[path]) return response.end(files[path]);
  if (path !== "/ripencli") return response.writeHead(404).end("{}");
  const base = `http://localhost:${server.address().port}`;
  const time = Object.fromEntries(Object.keys(versions).map((one) => [one, "2020-01-01T00:00:00.000Z"]));
  const all = Object.fromEntries(Object.entries(versions).map(([key, value]) => [key, { ...value, dist: { ...value.dist, tarball: `${base}/${value.dist.tarball}` } }]));
  response.setHeader("content-type", "application/json");
  response.end(JSON.stringify({ name: "ripencli", "dist-tags": { latest: version }, versions: all, time }));
});
await new Promise((done) => server.listen(0, done));
const registry = `http://localhost:${server.address().port}/`;

/** Not `spawnSync`, because the registry has to answer meanwhile. */
const run = (command, args, cwd, env = {}) =>
  new Promise((done, fail) => {
    // Package managers are scripts on Windows, which only a shell can start.
    const line = [command, ...args].map((part) => (/\s/.test(part) ? `"${part}"` : part)).join(" ");
    const child = spawn(line, { cwd, shell: true, env: { ...process.env, ...env } });
    let output = "";
    for (const stream of [child.stdout, child.stderr]) stream.on("data", (data) => (output += data));
    child.on("error", fail);
    child.on("close", (code) => (code === 0 ? done(output) : fail(new Error(`${command} ${args.join(" ")} ended with ${code}\n${output}`))));
  });

// yarn 1 is often missing, so the test brings its own.
const tools = join(work, "tools");
mkdirSync(tools);
writeFileSync(join(tools, "package.json"), "{}\n");
execSync("pnpm add yarn-classic@npm:yarn@1.22.22 --ignore-workspace --ignore-scripts", { cwd: tools, stdio: "ignore" });
const yarn = [process.execPath, join(tools, "node_modules/yarn-classic/bin/yarn.js")];

const managers = {
  npm: { install: ["install", "ripencli", "--no-audit", "--no-fund"], run: ["exec", "--", "ripen"] },
  pnpm: { install: ["add", "ripencli"], run: ["exec", "ripen"] },
  yarn: { command: yarn, install: ["add", "ripencli"], run: ["run", "ripen"] },
  bun: { install: ["add", "ripencli"], run: ["run", "ripen"] },
};
let failed = false;
for (const [manager, { command: [command, ...first] = [manager], install, run: start }] of Object.entries(managers)) {
  if (command === manager && spawnSync(`${manager} --version`, { shell: true }).status !== 0) {
    console.log(`- ${manager} isn't installed`);
    continue;
  }
  const cwd = join(work, manager);
  mkdirSync(cwd);
  writeFileSync(join(cwd, "package.json"), `{ "name": "try-${manager}", "private": true }\n`);
  writeFileSync(join(cwd, ".npmrc"), `registry=${registry}\ncache=${join(work, "npm-cache").replaceAll("\\", "/")}\n`);
  writeFileSync(join(cwd, "bunfig.toml"), `[install]\nregistry = "${registry}"\ncache = false\n`);
  if (manager === "pnpm") writeFileSync(join(cwd, "pnpm-workspace.yaml"), `registry: ${registry}\nstoreDir: ${JSON.stringify(join(work, "store"))}\n`);
  try {
    await run(command, [...first, ...install], cwd, { npm_config_registry: registry, YARN_REGISTRY: registry, YARN_CACHE_FOLDER: join(work, "yarn-cache") });
    const output = await run(command, [...first, ...start, "--version"], cwd);
    if (!output.split(/\r?\n/).some((line) => line.trim() === version)) throw new Error(`printed ${output}`);
    // Only the program for this system may be there.
    const modules = join(cwd, "node_modules");
    const store = join(modules, ".pnpm");
    const found = [...readdirSync(modules), ...(existsSync(store) ? readdirSync(store) : [])].filter((name) => /^ripencli[-@].*(win32|darwin|linux)/.test(name));
    if (found.length !== 1 || !found[0].includes(`${process.platform}-${process.arch}`)) throw new Error(`installed ${found.join(", ") || "no program"}`);
    console.log(`✓ ${manager} installs ripen ${version}, with only the program for ${process.platform}-${process.arch}`);
  } catch (error) {
    failed = true;
    console.log(`✗ ${manager}: ${error.message}`);
  }
}

// Without optional dependencies, there is no program. The launcher has to say so.
const cwd = join(work, "incomplete");
mkdirSync(cwd);
writeFileSync(join(cwd, "package.json"), "{}\n");
await run("npm", ["install", "ripencli", "--omit=optional", "--no-audit", "--no-fund", "--registry", registry, "--cache", join(work, "npm-cache")], cwd);
const incomplete = spawnSync(process.execPath, [join(cwd, "node_modules/ripencli/bin/ripen.js")], { encoding: "utf8" });
if (incomplete.status === 1 && incomplete.stderr.includes("isn't installed completely")) {
  console.log("✓ the launcher explains a missing program");
} else {
  failed = true;
  console.log(`✗ without a program, the launcher ended with ${incomplete.status}: ${incomplete.stderr}`);
}
server.close();
rmSync(work, { recursive: true, force: true, maxRetries: 5 });
process.exit(failed ? 1 : 0);
