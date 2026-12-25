// Draws the charts in the readme. Run it after `node bench/compare.mjs`.
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { list, save } from "./draw.mjs";

const results = JSON.parse(readFileSync(join(import.meta.dirname, "../bench/results.json"), "utf8"));
const measure = (title, metric, unit, word) => {
  const { typescript, "without Node.js": rust } = results[metric];
  const factor = typescript / rust;
  const bar = (name, value, isOurs) => ({ name, value, label: `${value < 10 ? value.toFixed(1) : Math.round(value)} ${unit}`, isOurs });
  return {
    title,
    word,
    result: `${factor < 5 ? Number(factor.toFixed(1)) : Math.round(factor)}×`,
    bars: [bar(`v${results.version}*`, rust, true), bar("v1.6.0", typescript, false)],
  };
};
const all = [
  measure("First screen", "first screen (ms)", "ms", "faster"),
  measure("List of outdated packages", "list with live data (ms)", "ms", "faster"),
  measure("Key press until the screen changes", "key to screen (ms)", "ms", "faster"),
  measure("Peak memory", "peak memory (MB)", "MB", "less"),
];
/** What the start through Node.js adds. */
const added = (metric, step) => Math.round((results[metric].rust - results[metric]["without Node.js"]) / step) * step;
const npm = `about ${added("first screen (ms)", 10)} ms and ${added("peak memory (MB)", 5)} MB`;
save(
  join(import.meta.dirname, "compare.svg"),
  list({
    title: `ripen v${results.version} and v1.6.0`,
    subtitle: "Checking a project in a real terminal, with live data from npm",
    accent: "#f97316",
    names: 100,
    groups: all.map(({ title, result, word, bars }) => ({ title, note: `${result} ${word}`, bars: bars.toReversed() })),
    caption: [
      `* Installed with Cargo or a script. Installing from npm adds ${npm}, because Node.js starts it.`,
      "Windows 11, i7-12700H, Node.js 26. Shorter is better.",
    ],
  }),
);
