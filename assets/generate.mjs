// Draws the charts in the readme. Run it after `node bench/compare.mjs`.
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { list, panels, save, saveThemes } from "./draw.mjs";

const results = JSON.parse(readFileSync(join(import.meta.dirname, "../bench/results.json"), "utf8"));
const measure = (title, metric, unit, word) => {
  const { typescript, rust, "without Node.js": alone } = results[metric];
  const factor = typescript / rust;
  const bar = (name, value, isOurs) => ({ name, value, label: `${Math.round(value)} ${unit}`, isOurs });
  return {
    title,
    word,
    result: `${factor < 5 ? Number(factor.toFixed(1)) : Math.round(factor)}×`,
    bars: [bar("without Node.js", alone, true), bar("ripen 2", rust, true), bar("ripen 1.6", typescript, false)],
  };
};
const all = [
  measure("First screen", "first screen (ms)", "ms", "faster"),
  measure("List of outdated packages", "list with live data (ms)", "ms", "faster"),
  measure("Peak memory", "peak memory (MB)", "MB", "less"),
];
save(
  join(import.meta.dirname, "compare.svg"),
  list({
    title: "ripen 2 and ripen 1.6",
    subtitle: "Installed from npm, checking a project in a real terminal, with live data",
    accent: "#e0521f",
    names: 140,
    groups: all.map(({ title, result, word, bars }) => ({ title, note: `${result} ${word}`, bars: bars.toReversed() })),
    caption: "Medians of 20 runs on Windows 11, i7-12700H, Node.js 26. Shorter is better.",
  }),
);
saveThemes(import.meta.dirname, "compare", (theme) =>
  panels(theme, {
    accent: "#f97316",
    glow: ["#f97316"],
    panels: all.map((one, index) => ({ ...one, title: ["First screen", "List of updates", "Memory"][index] })),
    caption: "Installed from npm. Windows 11, i7-12700H, Node.js 26.",
  }),
);
