// Small helpers to draw logos and charts as SVG. The same file is in yoga-layout-rs and ripen.
import { mkdirSync, writeFileSync } from "node:fs";
import { dirname } from "node:path";

export const themes = {
  light: {
    base: "#ffffff",
    border: "#d8dee4",
    line: "#e4e8ec",
    text: "#1f2328",
    soft: "#57606a",
    track: "#eef1f4",
    bar: "#aeb6bf",
    glow: 0.1,
  },
  dark: {
    base: "#0d1117",
    border: "#2b323b",
    line: "#262d36",
    text: "#f0f6fc",
    soft: "#a9b3be",
    track: "#1b222b",
    bar: "#5b6672",
    glow: 0.22,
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

/** The background: the page's own color, with a soft light in the colors of the project. */
const card = (theme, width, height, colors) => `<defs>
${colors.map((color, index) => `<radialGradient id="g${index}" cx="${colors.length === 1 ? 50 : (index / (colors.length - 1)) * 100}%" cy="0%" r="75%"><stop offset="0" stop-color="${color}" stop-opacity="${theme.glow}"/><stop offset="1" stop-color="${color}" stop-opacity="0"/></radialGradient>`).join("\n")}
</defs>
<rect x=".5" y=".5" width="${width - 1}" height="${height - 1}" rx="14" fill="${theme.base}" stroke="${theme.border}"/>
${colors.map((_color, index) => `<rect x=".5" y=".5" width="${width - 1}" height="${height - 1}" rx="14" fill="url(#g${index})"/>`).join("\n")}`;

/**
 * One panel for each thing that is measured, side by side. The result is a big number, and each bar has its name and
 * value above it. `panels: [{ title, result, word, bars: [{ name, value, label, isOurs }] }]`
 */
export const panels = (theme, { panels: all, caption, accent, glow, width = 840 }) => {
  const [pad, gap, top] = [32, 56, 44];
  const room = (width - pad * 2 - gap * (all.length - 1)) / all.length;
  const row = 48;
  const start = top + 86;
  const most = Math.max(...all.map(({ bars }) => bars.length));
  const bottom = start + most * row;
  const height = Math.round(bottom + 44);
  const parts = [card(theme, width, height, glow)];
  for (const [index, { title, result, word, bars }] of all.entries()) {
    const left = pad + index * (room + gap);
    if (index > 0)
      parts.push(
        `<path d="M${round(left - gap / 2)} ${top - 14}V${bottom - 8}" stroke="${theme.line}" stroke-width="1.5"/>`,
      );
    parts.push(text(left, top, title, { size: 17, weight: 600, fill: theme.text }));
    parts.push(
      `<text x="${round(left)}" y="${top + 46}" font-family="${FONT}" font-weight="800" font-size="42" letter-spacing="-1" fill="${accent}">${escape(result)}<tspan font-size="18" font-weight="600" letter-spacing="0" dx="8">${escape(word)}</tspan></text>`,
    );
    const longest = Math.max(...bars.map(({ value }) => value));
    for (const [line, { name, value, label, isOurs }] of bars.entries()) {
      const y = start + line * row;
      const style = { size: 15.5, weight: isOurs ? 700 : 500, fill: isOurs ? theme.text : theme.soft };
      parts.push(text(left, y, name, style), text(left + room, y, label, { ...style, anchor: "end" }));
      const bar = (length, fill) =>
        `<rect x="${round(left)}" y="${y + 9}" width="${round(length)}" height="12" rx="6" fill="${fill}"/>`;
      parts.push(bar(room, theme.track), bar(Math.max((value / longest) * room, 12), isOurs ? accent : theme.bar));
    }
  }
  parts.push(text(pad, bottom + 20, caption, { size: 13, fill: theme.soft }));
  const label = all
    .map(
      ({ title, result, word, bars }) =>
        `${title}: ${result} ${word} (${bars.map((b) => `${b.name} ${b.label}`).join(", ")})`,
    )
    .join(". ");
  return svg(width, height, label, parts.join("\n"));
};

/**
 * All results below each other, with a heading for each. This is what the readmes show, always in light colors.
 * `groups: [{ title, note, bars: [{ name, value, label, isOurs }] }]`
 */
export const list = ({ title, subtitle, caption, accent, groups, width = 760, names = 130 }) => {
  const [ink, soft, gray] = ["#1f2328", "#57606a", "#8b8f97"];
  const [pad, row, bar] = [28, 28, 15];
  const start = pad + names;
  const room = width - pad - start - 78;
  const parts = [];
  let y = pad + 14;
  parts.push(text(pad, y, title, { size: 18, weight: 700, fill: ink }));
  parts.push(text(pad, (y += 22), subtitle, { size: 14, fill: soft }));
  y += 10;
  for (const { title: heading, note, bars } of groups) {
    y += 32;
    parts.push(text(pad, y, heading, { size: 15, weight: 700, fill: ink }));
    parts.push(text(width - pad, y, note, { size: 15, weight: 700, fill: accent, anchor: "end" }));
    y += 9;
    const most = Math.max(...bars.map(({ value }) => value));
    for (const { name, value, label, isOurs } of bars) {
      const length = Math.max((value / most) * room, 6);
      const middle = y + row / 2;
      // Not bold, or the names look like headings.
      parts.push(text(pad, middle + 5, name, { size: 14, fill: soft }));
      parts.push(
        `<path fill="${isOurs ? accent : gray}" d="M${start} ${middle - bar / 2}h${round(length - 4)}a4 4 0 0 1 4 4v${bar - 8}a4 4 0 0 1 -4 4h-${round(length - 4)}z"/>`,
      );
      parts.push(
        text(start + length + 9, middle + 5, label, {
          size: 14,
          weight: isOurs ? 600 : 400,
          fill: isOurs ? ink : soft,
        }),
      );
      y += row;
    }
  }
  parts.push(text(pad, (y += 28), caption, { size: 13, fill: soft }));
  const height = Math.round(y + pad - 6);
  const label = `${title}. ${groups.map((group) => `${group.title}: ${group.bars.map((one) => `${one.name} ${one.label}`).join(", ")}`).join(". ")}`;
  const background = `<rect x=".5" y=".5" width="${width - 1}" height="${height - 1}" rx="12" fill="#ffffff" stroke="#d0d7de"/>`;
  return svg(width, height, label, [background, ...parts].join("\n"));
};

/** One small square for each test. Those after `done` are gray. */
export const testChart = (theme, { result, word, caption, total, done, colors, width = 840 }) => {
  const [pad, rows, top] = [32, 14, 88];
  const columns = Math.ceil(total / rows);
  const step = (width - pad * 2) / columns;
  const paths = new Map();
  for (let index = 0; index < total; index++) {
    const [x, y] = [Math.floor(index / rows), index % rows];
    const fill = index < done ? colors[Math.floor((x / columns) * colors.length)] : theme.bar;
    const side = round(step - 1.4);
    paths.set(
      fill,
      `${paths.get(fill) ?? ""}M${round(pad + x * step)} ${round(top + y * step)}h${side}v${side}h-${side}z`,
    );
  }
  const bottom = top + rows * step;
  const height = Math.round(bottom + 42);
  const parts = [
    card(theme, width, height, [colors[0], colors[7]]),
    `<text x="${pad}" y="58" font-family="${FONT}" font-weight="800" font-size="42" letter-spacing="-1" fill="${theme.text}">${escape(result)}<tspan font-size="18" font-weight="600" letter-spacing="0" dx="10">${escape(word)}</tspan></text>`,
    ...[...paths].map(([fill, d]) => `<path fill="${fill}" d="${d}"/>`),
    text(pad, bottom + 24, caption, { size: 13, fill: theme.soft }),
  ];
  return svg(width, height, `${result} ${word}`, parts.join("\n"));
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
