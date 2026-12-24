// Puts together the npm packages: `ripencli`, and a version of it with the program for each system.
// Usage: node npm/build.mjs <folder with a folder for each system> [output folder]
import { chmodSync, copyFileSync, cpSync, mkdirSync, openSync, readFileSync, readSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { targets } from "./targets.mjs";

const dir = import.meta.dirname;
const root = join(dir, "..");
const [programs, output = join(root, "dist/npm")] = process.argv.slice(2);
if (!programs) throw new Error("Usage: node npm/build.mjs <folder with programs> [output folder]");

const version = readFileSync(join(root, "Cargo.toml"), "utf8").match(/^version = "(.+)"$/m)[1];
const main = JSON.parse(readFileSync(join(dir, "package.json"), "utf8"));
const { name, license, author, homepage, repository, bugs, publishConfig } = main;

const write = (folder, content) => writeFileSync(join(folder, "package.json"), `${JSON.stringify(content, null, 2)}\n`);

/** The first bytes tell which system and processor a program is for. A mix-up would only show on users' computers. */
const describe = (file) => {
  const bytes = Buffer.alloc(4096);
  readSync(openSync(file, "r"), bytes);
  if (bytes.toString("latin1", 0, 2) === "MZ") {
    const machine = bytes.readUInt16LE(bytes.readUInt32LE(0x3c) + 4);
    return `win32-${{ 0x8664: "x64", 0xaa64: "arm64" }[machine]}`;
  }
  if (bytes.toString("latin1", 1, 4) === "ELF") return `linux-${{ 0x3e: "x64", 0xb7: "arm64" }[bytes.readUInt16LE(18)]}`;
  if (bytes.readUInt32LE(0) === 0xfeedfacf) {
    return `darwin-${{ 0x01000007: "x64", 0x0100000c: "arm64" }[bytes.readUInt32LE(4)]}`;
  }
  return "nothing known";
};

rmSync(output, { recursive: true, force: true });
const optionalDependencies = {};
for (const system of Object.keys(targets)) {
  const [os, cpu] = system.split("-");
  const program = os === "win32" ? "ripen.exe" : "ripen";
  const source = join(programs, system, program);
  if (describe(source) !== system) throw new Error(`${source} is for ${describe(source)}, not for ${system}`);

  const folder = join(output, system);
  mkdirSync(folder, { recursive: true });
  copyFileSync(source, join(folder, program));
  chmodSync(join(folder, program), 0o755);
  copyFileSync(join(root, "LICENSE"), join(folder, "LICENSE"));
  writeFileSync(join(folder, "README.md"), `The program of [ripencli](https://www.npmjs.com/package/ripencli) for ${system}.\n`);
  write(folder, {
    name,
    version: `${version}-${system}`,
    description: `ripen for ${system}`,
    license,
    author,
    homepage,
    repository,
    bugs,
    os: [os],
    cpu: [cpu],
    files: [program],
    // Yarn can't run programs from its archives.
    preferUnplugged: true,
    // pnpm only keeps the permission to run for files that are listed here.
    publishConfig: { ...publishConfig, executableFiles: [program] },
  });
  optionalDependencies[`${name}-${system}`] = `npm:${name}@${version}-${system}`;
}

const folder = join(output, name);
cpSync(join(dir, "bin"), join(folder, "bin"), { recursive: true });
copyFileSync(join(root, "README.md"), join(folder, "README.md"));
copyFileSync(join(root, "LICENSE"), join(folder, "LICENSE"));
write(folder, { ...main, version, optionalDependencies });
console.log(`ripencli ${version} and ${Object.keys(targets).length} programs are in ${output}`);
