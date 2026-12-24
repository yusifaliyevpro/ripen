// Small helpers to draw logos and charts as SVG. The same file is in yoga-layout-rs and ripen.
import { mkdirSync, writeFileSync } from "node:fs";
import { dirname } from "node:path";

export const themes = {
  light: {
    card: "#ffffff",
    border: "#d0d7de",
    text: "#1f2328",
    soft: "#59636e",
    track: "#eff1f3",
    bar: "#8b8f97",
    accent: "#e0521f",
  },
  dark: {
    card: "#161b22",
    border: "#30363d",
    text: "#f0f6fc",
    soft: "#9198a1",
    track: "#21262d",
    bar: "#8b8f97",
    accent: "#e0521f",
  },
};
const FONT = `-apple-system, BlinkMacSystemFont, 'Segoe UI', 'Noto Sans', Helvetica, Arial, sans-serif`;
const escape = (text) => String(text).replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll('"', "&quot;");
const round = (value) => Number(value.toFixed(2));

export const save = (file, svg) => {
  mkdirSync(dirname(file), { recursive: true });
  writeFileSync(file, `${svg}\n`);
};

export const svg = (width, height, label, body) =>
  `<svg xmlns="http://www.w3.org/2000/svg" width="${width}" height="${height}" viewBox="0 0 ${width} ${height}" role="img" aria-label="${escape(label)}">\n${body}\n</svg>`;

/** Draws rows of characters as squares. `color` gets the character, column and row, and returns a color or nothing. */
export const pixels = (rows, size, left, top, color) => {
  const paths = new Map();
  for (const [y, row] of rows.entries()) {
    for (const [x, character] of row.split("").entries()) {
      const fill = character === "." ? undefined : color(character, x, y);
      if (!fill) continue;
      const square = `M${round(left + x * size)} ${round(top + y * size)}h${size}v${size}h-${size}z`;
      paths.set(fill, (paths.get(fill) ?? "") + square);
    }
  }
  return [...paths].map(([fill, d]) => `<path fill="${fill}" d="${d}"/>`).join("\n");
};

const text = (x, y, content, { size = 13, fill, weight = 400, anchor = "start" }) =>
  `<text x="${round(x)}" y="${round(y)}" font-family="${FONT}" font-size="${size}" font-weight="${weight}" fill="${fill}" text-anchor="${anchor}">${escape(content)}</text>`;

const card = (theme, width, height) =>
  `<rect x=".5" y=".5" width="${width - 1}" height="${height - 1}" rx="10" fill="${theme.card}" stroke="${theme.border}"/>`;

/**
 * Horizontal bars. Each group measures one thing on a scale of its own.
 * `groups: [{ title, note, bars: [{ name, value, label, isOurs }] }]`
 */
export const barChart = (theme, { title, subtitle, caption, groups, width = 760, names = 150 }) => {
  const [pad, row, bar] = [24, 26, 14];
  const parts = [];
  let y = pad + 14;
  parts.push(text(pad, y, title, { size: 16, weight: 600, fill: theme.text }));
  if (subtitle) parts.push(text(pad, (y += 20), subtitle, { fill: theme.soft }));
  y += 14;
  for (const { title: heading, note, bars } of groups) {
    y += 22;
    parts.push(text(pad, y, heading, { weight: 600, fill: theme.text }));
    if (note) parts.push(text(width - pad, y, note, { fill: theme.accent, weight: 600, anchor: "end" }));
    y += 10;
    const most = Math.max(...bars.map(({ value }) => value));
    const [start, room] = [pad + names, width - pad * 2 - names - 74];
    for (const { name, value, label, isOurs } of bars) {
      const length = Math.max((value / most) * room, 3);
      const middle = y + row / 2;
      const style = { fill: isOurs ? theme.text : theme.soft, weight: isOurs ? 600 : 400 };
      parts.push(text(pad, middle + 4.5, name, style));
      const radius = Math.min(4, length / 2);
      parts.push(
        `<path fill="${isOurs ? theme.accent : theme.bar}" d="M${start} ${middle - bar / 2}h${round(length - radius)}a${radius} ${radius} 0 0 1 ${radius} ${radius}v${bar - radius * 2}a${radius} ${radius} 0 0 1 -${radius} ${radius}h-${round(length - radius)}z"/>`,
      );
      parts.push(text(start + length + 8, middle + 4.5, label, { ...style, fill: isOurs ? theme.text : theme.soft }));
      y += row;
    }
  }
  if (caption) parts.push(text(pad, (y += 26), caption, { size: 12, fill: theme.soft }));
  const height = Math.round(y + pad - 4);
  return svg(
    width,
    height,
    `${title}. ${groups.map((g) => `${g.title}: ${g.bars.map((b) => `${b.name} ${b.label}`).join(", ")}`).join(". ")}`,
    [card(theme, width, height), ...parts].join("\n"),
  );
};

/** One small square for each test. Those after `done` are gray. */
export const testChart = (theme, { title, subtitle, caption, total, done, colors, width = 760 }) => {
  const [pad, rows] = [24, 14];
  const columns = Math.ceil(total / rows);
  const step = (width - pad * 2) / columns;
  const grid = Array.from({ length: rows }, (_row, y) =>
    Array.from({ length: columns }, (_column, x) =>
      x * rows + y < total ? (x * rows + y < done ? "X" : "o") : ".",
    ).join(""),
  );
  const paths = new Map();
  for (const [y, row] of grid.entries()) {
    for (const [x, character] of row.split("").entries()) {
      if (character === ".") continue;
      const fill = character === "o" ? theme.bar : colors[Math.floor((x / columns) * colors.length)];
      const square = `M${round(pad + x * step)} ${round(76 + y * step)}h${round(step - 1.4)}v${round(step - 1.4)}h-${round(step - 1.4)}z`;
      paths.set(fill, (paths.get(fill) ?? "") + square);
    }
  }
  const bottom = 76 + rows * step;
  const height = Math.round(bottom + 42);
  const parts = [
    card(theme, width, height),
    text(pad, pad + 14, title, { size: 16, weight: 600, fill: theme.text }),
    text(pad, pad + 34, subtitle, { fill: theme.soft }),
    ...[...paths].map(([fill, d]) => `<path fill="${fill}" d="${d}"/>`),
    text(pad, bottom + 22, caption, { size: 12, fill: theme.soft }),
  ];
  return svg(width, height, `${title}. ${subtitle}`, parts.join("\n"));
};

/** Write a drawing for each theme as `name-light.svg` and `name-dark.svg`. */
export const saveThemes = (directory, name, draw) => {
  for (const [theme, values] of Object.entries(themes)) save(`${directory}/${name}-${theme}.svg`, draw(values));
};

/** The picture that sites show for a link to the repository: 1280 by 640. */
export const social = ({ rows, color, name, lines, facts }) => {
  const size = 26;
  const left = 110;
  const top = (640 - rows.length * size) / 2;
  const start = left + rows[0].length * size + 80;
  const line = (y, content, options) => text(start, y, content, options);
  return svg(
    1280,
    640,
    name,
    [
      `<rect width="1280" height="640" fill="#0d1117"/>`,
      pixels(rows, size, left, top, color),
      line(250, name, { size: 68, weight: 700, fill: "#f0f6fc" }),
      ...lines.map((content, index) => line(312 + index * 42, content, { size: 30, fill: "#9198a1" })),
      line(330 + lines.length * 42 + 34, facts, { size: 28, weight: 600, fill: "#ff7a45" }),
    ].join("\n"),
  );
};
