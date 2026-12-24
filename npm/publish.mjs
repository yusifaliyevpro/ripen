// Publishes the packages from `npm/build.mjs`: first the programs, then `ripencli`.
// Usage: node npm/publish.mjs <tag for ripencli> [folder with the packages]
//
// npm shows new versions one by one, up to some minutes after it accepted them, and not in order. If `ripencli` was
// there first, people would install it without its program. So it is only published when all programs can be seen.
import { spawnSync } from "node:child_process";
import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";

const [tag, packages = join(import.meta.dirname, "../dist/npm")] = process.argv.slice(2);
if (!tag) throw new Error("Usage: node npm/publish.mjs <tag for ripencli> [folder with the packages]");
const registry = process.env.npm_config_registry ?? "https://registry.npmjs.org/";
const [seconds, minutes] = [1000, 60_000];

const all = readdirSync(packages).map((name) => {
  const folder = join(packages, name);
  const { version, bin } = JSON.parse(readFileSync(join(folder, "package.json"), "utf8"));
  return { folder, version, isMain: Boolean(bin) };
});
const main = all.filter(({ isMain }) => isMain);
const programs = all.filter(({ isMain }) => !isMain);

/** The number keeps caches from answering. */
const visible = async () => {
  const response = await fetch(new URL(`ripencli?${Date.now()}`, registry)).catch(() => null);
  return response?.ok ? Object.keys((await response.json()).versions) : [];
};

const publish = async (group, name) => {
  const existing = await visible();
  // Skipping what is there already allows to repeat a failed run.
  for (const { folder, version } of group.filter((one) => !existing.includes(one.version))) {
    const { status } = spawnSync("pnpm", ["publish", folder, "--tag", name, "--no-git-checks"], { stdio: "inherit" });
    if (status !== 0) process.exit(status ?? 1);
  }
  const end = Date.now() + 20 * minutes;
  for (;;) {
    const now = await visible();
    const missing = group.map(({ version }) => version).filter((version) => !now.includes(version));
    if (missing.length === 0) return;
    if (Date.now() > end) throw new Error(`npm still doesn't show ${missing.join(", ")}. Run this again later.`);
    console.log(`Waiting for npm to show ${missing.join(", ")}`);
    await new Promise((done) => setTimeout(done, 15 * seconds));
  }
};

await publish(programs, "program");
await publish(main, tag);
console.log(`ripencli ${main[0].version} can be installed.`);
