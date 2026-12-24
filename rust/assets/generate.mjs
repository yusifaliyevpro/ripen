// Draws the chart in the readme. Run it after `node rust/bench/compare.mjs`.
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { list, panels, save, saveThemes } from "./draw.mjs";

const results = JSON.parse(readFileSync(join(import.meta.dirname, "../bench/results.json"), "utf8"));
const panel = (title, metric, unit, word) => {
  const { typescript, rust } = results[metric];
  const factor = typescript / rust;
  return {
    title,
    word,
    result: `${factor < 5 ? Number(factor.toFixed(1)) : Math.round(factor)}×`,
    bars: [
      { name: "Rust", value: rust, label: `${Math.round(rust)} ${unit}`, isOurs: true },
      { name: "TypeScript", value: typescript, label: `${Math.round(typescript)} ${unit}` },
    ],
  };
};
const all = [
  panel("First screen", "first screen (ms)", "ms", "faster"),
  panel("List of outdated packages", "list with live data (ms)", "ms", "faster"),
  panel("Key press to updated screen", "key to screen (ms)", "ms", "faster"),
  panel("Peak memory", "peak memory (MB)", "MB", "less"),
];
save(
  join(import.meta.dirname, "compare.svg"),
  list({
    title: "ripen in TypeScript and in Rust",
    subtitle: "Checking ripen's own project in a real terminal, with live data from npm",
    accent: "#e0521f",
    groups: all.map(({ title, result, word, bars }) => ({ title, note: `${result} ${word}`, bars: bars.toReversed() })),
    caption: "Medians on Windows 11, i7-12700H, Node.js 26. Shorter is better.",
  }),
);
saveThemes(import.meta.dirname, "compare", (theme) =>
  panels(theme, {
    accent: "#f97316",
    glow: ["#f97316"],
    panels: [all[0], { ...all[1], title: "List of updates" }, { ...all[3], title: "Memory" }],
    caption: "ripen checking its own project, with live data from npm. Windows 11, i7-12700H, Node.js 26.",
  }),
);
