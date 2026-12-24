// Records what the TypeScript version does, for the tests of the Rust version.
// Usage: node rust/oracle/record.mjs (from anywhere, after `pnpm install`)
import { spawnSync } from "node:child_process";
import { mkdtempSync, realpathSync, rmSync } from "node:fs";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { pathToFileURL } from "node:url";

const here = import.meta.dirname;
const ripen = join(here, "../..");
// tsdown brings rolldown along, which pnpm doesn't put into the top level by itself.
const require = createRequire(realpathSync(join(ripen, "node_modules/tsdown/package.json")));
const { build } = await import(pathToFileURL(require.resolve("rolldown")).href);

const directory = mkdtempSync(join(tmpdir(), "ripen-record-"));
try {
  const file = join(directory, "record.mjs");
  await build({
    input: join(here, "scenarios.jsx"),
    platform: "node",
    // Ink only needs it for its dev mode, and ripen doesn't install it.
    plugins: [
      {
        name: "no-devtools",
        resolveId: (id) => (id === "react-devtools-core" ? "\0empty" : null),
        load: (id) => (id === "\0empty" ? "export default {}" : null),
      },
    ],
    resolve: { modules: [join(ripen, "node_modules"), "node_modules"] },
    transform: { define: { "process.env.NODE_ENV": '"production"' } },
    output: { file, format: "esm", codeSplitting: false },
    logLevel: "silent",
  });
  // Without a PATH, so that the real GitHub CLI isn't asked for a token.
  const env = { ...process.env, FORCE_COLOR: "3", CI: "false", PATH: "", Path: "" };
  const { status } = spawnSync(process.execPath, [file, join(here, "../tests/fixtures")], { stdio: "inherit", env });
  process.exitCode = status ?? 1;
} finally {
  rmSync(directory, { recursive: true, force: true });
}
