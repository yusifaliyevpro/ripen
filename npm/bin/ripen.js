#!/usr/bin/env node
// Starts the program for this system. npm installed only that one, as an optional dependency.
import { spawnSync } from "node:child_process";
import { createRequire } from "node:module";
import { constants } from "node:os";

const isWindows = process.platform === "win32";
const system = `${process.platform}-${process.arch}`;

let program;
try {
  program = createRequire(import.meta.url).resolve(`ripencli-${system}/ripen${isWindows ? ".exe" : ""}`);
} catch {
  console.error(`
  ripen isn't installed completely: the program for ${system} is missing.

  There are builds for Windows, macOS and Linux, each for x64 and arm64. If this is one of them, install ripen
  again, and make sure that optional dependencies aren't turned off (--omit=optional, --no-optional).
  On other systems, use the last version that runs everywhere: ripencli@1
`);
  process.exit(1);
}

const args = process.argv.slice(2);
if (!isWindows && process.execve) {
  // Replaces Node.js, so that only ripen keeps running.
  try {
    process.execve(program, [program, ...args], process.env);
  } catch {
    // Not possible everywhere. Start it as a child instead.
  }
}
const { status, signal, error } = spawnSync(program, args, { stdio: "inherit" });
if (error) throw error;
process.exit(status ?? 128 + (constants.signals[signal] ?? 1));
