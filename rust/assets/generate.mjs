// Draws the chart in the readme. Run it after `node rust/bench/compare.mjs`.
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { barChart, saveThemes } from "./draw.mjs";

const results = JSON.parse(readFileSync(join(import.meta.dirname, "../bench/results.json"), "utf8"));
const group = (title, metric, unit, word) => {
  const { typescript, rust } = results[metric];
  const factor = typescript / rust;
  return {
    title,
    note: `${factor < 10 ? Number(factor.toFixed(1)) : Math.round(factor)}× ${word}`,
    bars: [
      { name: "TypeScript", value: typescript, label: `${Math.round(typescript)} ${unit}` },
      { name: "Rust", value: rust, label: `${Math.round(rust)} ${unit}`, isOurs: true },
    ],
  };
};
saveThemes(import.meta.dirname, "compare", (theme) =>
  barChart(theme, {
    title: "ripen in TypeScript and in Rust",
    subtitle: "Checking ripen's own project in a real terminal, with live data from npm",
    names: 110,
    groups: [
      group("First screen", "first screen (ms)", "ms", "faster"),
      group("List of outdated packages", "list with live data (ms)", "ms", "faster"),
      group("Key press to updated screen", "key to screen (ms)", "ms", "faster"),
      group("Peak memory", "peak memory (MB)", "MB", "less"),
    ],
    caption: "Medians on Windows 11, i7-12700H, Node.js 26. Shorter is better.",
  }),
);
