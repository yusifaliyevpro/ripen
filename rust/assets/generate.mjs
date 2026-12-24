// Draws the chart in the readme. Run it after `node rust/bench/compare.mjs`.
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { panels, saveThemes } from "./draw.mjs";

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
saveThemes(import.meta.dirname, "compare", (theme) =>
  panels(theme, {
    accent: "#f97316",
    glow: ["#f97316"],
    panels: [
      panel("First screen", "first screen (ms)", "ms", "faster"),
      panel("List of updates", "list with live data (ms)", "ms", "faster"),
      panel("Memory", "peak memory (MB)", "MB", "less"),
    ],
    caption: "ripen checking its own project, with live data from npm. Windows 11, i7-12700H, Node.js 26.",
  }),
);
