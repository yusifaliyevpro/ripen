import { EventEmitter } from "node:events";
import { writeFileSync } from "node:fs";
import { join } from "node:path";
import { render } from "ink";
import { useState } from "react";
import { DEFAULT_CONFIG } from "../../src/config";
import { ChangelogPanel } from "../../src/ui/changelog-panel";
import { decodeEntities, parseInline } from "../../src/ui/markdown-line";
import { PackageList } from "../../src/ui/package-list";
import { SelfUpdatePrompt } from "../../src/ui/self-update-prompt";
import { Settings } from "../../src/ui/settings";
import { TerminalOutputBox } from "../../src/ui/terminal-output-box";
import { VersionPicker } from "../../src/ui/version-picker";

const directory = process.argv[2];
const write = (file, lines) => writeFileSync(join(directory, file), lines.join("\n") + "\n");

/** Always the same numbers (mulberry32). */
function random(seed) {
  let state = seed;
  return (limit) => {
    state = (state + 0x6d2b79f5) | 0;
    let t = Math.imul(state ^ (state >>> 15), 1 | state);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) % limit;
  };
}

// ── Sorting ──────────────────────────────────────────────────────────

{
  const next = random(7);
  const parts = ["react", "vite", "a", "b", "ab", "A", "B", "types", "node", "core", "1", "2", "10", "x_y"];
  const separators = ["-", ".", "/", "_", "~", ""];
  const names = new Set(["_a", "-a", ".a", "@a/b", "1a", "aA", "Ab", "B-a"]);
  for (let i = 0; i < 1500; i++) {
    const words = Array.from({ length: 1 + next(4) }, () => parts[next(parts.length)] + separators[next(6)]);
    names.add((next(4) === 0 ? "@" : "") + words.join(""));
  }
  write(
    "sorted-names.txt",
    [...names].toSorted((a, b) => a.localeCompare(b)),
  );
}

// ── Markdown ─────────────────────────────────────────────────────────

const styleOf = (s) =>
  s.bold ? "bold" : s.italic ? "italic" : s.strikethrough ? "strikethrough" : s.code ? "code" : "plain";

{
  const next = random(11);
  // prettier-ignore
  const parts = [
    "**", "*", "~~", "~", "`", "[", "]", "(", ")", "](", "<b>", "</b>", "<strong>", "</strong>", "<em>", "</em>", "<i>",
    "</i>", "<del>", "</s>", "<code>", "</kbd>", "<samp>", "</samp>", "#12", "##3", "#", "@octo-cat", "@", "@-x",
    "https://github.com/o/r/pull/9", "https://github.com/o/r/commit/abcdef1234", "http://example.com/a?b#c",
    "https://", "text", "a", " ", " ", " ", "_", "/", "&amp;", "&lt;b&gt;", "&#64;me", "&#x23;7", "é", "🙂", "x@y",
    "<br/>", "!",
  ];
  const cases = Array.from({ length: 4000 }, () => {
    const line = Array.from({ length: 1 + next(9) }, () => parts[next(parts.length)]).join("");
    const segments = parseInline(decodeEntities(line), "https://github.com/o/r");
    return JSON.stringify([line, segments.map((s) => [s.text, styleOf(s), s.link ?? null])]);
  });
  write("inline-markdown.jsonl", cases);
}

// ── Screens ──────────────────────────────────────────────────────────

const UP = "\x1b[A";
const DOWN = "\x1b[B";
const RIGHT = "\x1b[C";
const LEFT = "\x1b[D";
const PAGE_DOWN = "\x1b[6~";
const TAB = "\t";

const scopes = ["@heroui", "@types"];
const packageNames = [
  "zod",
  "@types/react",
  "react",
  "@heroui/theme",
  "axios",
  "@heroui/react",
  "@types/node",
  "@solo/one",
];
const pkg = (name, over = {}) => ({
  name,
  current: "1.0.0",
  wanted: "2.0.0",
  latest: "2.0.0",
  dependent: "",
  type: "dependencies",
  selected: false,
  ...over,
});
const mixed = [
  ...packageNames.map((name, i) => pkg(name, { selected: i % 3 === 0, latest: i % 2 ? "1.2.0" : "2.0.0" })),
  pkg("a-package-with-quite-a-long-name-indeed", { type: "devDependencies", current: "0.1.0-beta.1" }),
  pkg("vitest", { type: "devDependencies", targetVersion: "1.5.0", selected: true }),
  pkg("up-to-date", { type: "devDependencies", current: "2.0.0" }),
];
const global = [
  pkg("typescript", { type: "global", manager: "npm" }),
  pkg("typescript", { type: "global", manager: "pnpm" }),
  pkg("serve", { type: "global", manager: "yarn" }),
];
const many = Array.from({ length: 30 }, (_, i) =>
  pkg(`package-${i}`, { type: i % 2 ? "devDependencies" : "dependencies" }),
);
const updates = { zod: 3, "@heroui/theme": 5, axios: 1 };
const list = (packages, config = {}, showAll = false) => ({
  packages,
  config: { ...DEFAULT_CONFIG, ...config },
  frequency: updates,
  showAll,
});

const markdown = `# Big & <b>bold</b>
## Features
### Fixes by @octocat
#### Details
- **new** thing (#12)
  - nested \`code\` and *italic*
1. ~~gone~~ [docs](https://example.com/a)
> quoted **text**

---
Full changelog: https://github.com/o/r/compare/v1.0.0...v2.0.0 &mdash; done
A long line that goes on and on until it does not fit into one line of the terminal any more, so it has to wrap.`;
const release = (tag, body) => ({
  tag_name: tag,
  body,
  html_url: `https://github.com/o/r/releases/tag/${tag}`,
  draft: false,
  prerelease: false,
});
const long = Array.from({ length: 50 }, (_, i) => `- change ${i}`).join("\n");

const scenarios = [];
const add = (name, view, props, keys = [], columns = 100, rows = 24) =>
  scenarios.push({ name, screen: view, props, keys, columns, rows });

add("list", "list", list(mixed));
add("list moved down", "list", list(mixed), [DOWN, DOWN, DOWN]);
add("list of all packages", "list", list(mixed, {}, true), [TAB]);
add("list without dev section", "list", list(mixed, { separateDevDeps: false }));
add("list grouped", "list", list(mixed, { groupByScope: true, groupScopes: scopes }), [DOWN, DOWN], 100, 40);
add(
  "list expanded",
  "list",
  list(mixed, { groupByScope: true, groupScopes: scopes }),
  [DOWN, DOWN, RIGHT, DOWN],
  100,
  40,
);
add("list expanded and collapsed", "list", list(mixed, { groupByScope: true, groupScopes: scopes }), [
  DOWN,
  DOWN,
  RIGHT,
  LEFT,
]);
add(
  "list with groups on top",
  "list",
  list(mixed, { groupByScope: true, groupScopes: scopes, groupsOnTop: true }),
  [DOWN, RIGHT],
  100,
  40,
);
add("list by frequency", "list", list(mixed, { frequencySort: true }), [], 100, 40);
add(
  "list grouped by frequency",
  "list",
  list(mixed, { groupByScope: true, groupScopes: scopes, frequencySort: true }),
  [DOWN, RIGHT],
  100,
  40,
);
add(
  "list with groups on top by frequency",
  "list",
  list(mixed, { groupByScope: true, groupScopes: scopes, frequencySort: true, groupsOnTop: true }),
  [],
  100,
  40,
);
add("list of global packages", "list", list(global), [DOWN]);
add("long list", "list", list(many));
add("long list scrolled", "list", list(many), [PAGE_DOWN, PAGE_DOWN, DOWN]);
add("long list at the end", "list", list(many), Array(9).fill(PAGE_DOWN));
add("long list scrolled back", "list", list(many), [PAGE_DOWN, PAGE_DOWN, UP, UP, UP, UP]);
add("list in a narrow terminal", "list", list(mixed), [DOWN], 60, 24);
add("list in a tiny terminal", "list", list(mixed), [DOWN], 80, 10);

const settings = (config = {}) => ({ config: { ...DEFAULT_CONFIG, ...config } });
const grouping = settings({ groupByScope: true, groupScopes: ["@a", "@b", "@c"], excludedGlobalManagers: ["yarn"] });
add("settings", "settings", settings());
add("settings toggled", "settings", settings(), [" ", DOWN, " ", DOWN, " ", DOWN, " "]);
add("settings at the managers", "settings", grouping, [...Array(5).fill(DOWN), RIGHT, RIGHT, " "], 100, 40);
add("settings at the scopes", "settings", grouping, Array(6).fill(DOWN), 100, 40);
add("settings with a new scope", "settings", grouping, [...Array(6).fill(DOWN), "a", "he", "roui"], 100, 40);
add("settings with an added scope", "settings", grouping, [...Array(6).fill(DOWN), "a", "heroui", "\r"], 100, 40);
add("settings with a removed scope", "settings", grouping, [...Array(9).fill(DOWN), "d"], 100, 40);
add("settings scrolled", "settings", grouping, Array(8).fill(DOWN), 80, 14);

const versions = (names, tags = { latest: names[0] }) => ({
  package: pkg("some-package", { current: "1.3.0", latest: names[0] ?? "2.0.0" }),
  packument: { "dist-tags": tags, versions: Object.fromEntries(names.map((v) => [v, {}])), time: {} },
});
const twenty = Array.from({ length: 20 }, (_, i) => `1.${19 - i}.0`);
add("versions", "versions", versions(["2.0.0", "1.3.0", "1.2.0", "1.0.0"]), [DOWN]);
add("many versions", "versions", versions(twenty), []);
add("many versions scrolled", "versions", versions(twenty), [...Array(17).fill(DOWN), UP]);
add(
  "versions with long names",
  "versions",
  versions(["2.0.0-canary-d5736f09-20260507", "1.3.0"], { next: "2.0.0-canary-d5736f09-20260507" }),
  [],
);
add("no versions", "versions", versions([]));

const changelog = (releases, over = {}, file = null) => ({
  package: pkg("some-package", over),
  releases,
  file,
});
add("changelog", "changelog", changelog([release("v2.0.0", markdown)]), [], 100, 40);
add("changelog in a narrow terminal", "changelog", changelog([release("v2.0.0", markdown)]), [DOWN, DOWN], 60, 24);
add(
  "changelog with several releases",
  "changelog",
  changelog([release("v2.0.0", long), release("v1.5.0", "short"), release("v1.2.0", null)]),
  [],
);
add("changelog at the last release", "changelog", changelog([release("v2.0.0", long), release("v1.5.0", "short")]), [
  RIGHT,
  PAGE_DOWN,
  DOWN,
]);
add("changelog at the end", "changelog", changelog([release("v2.0.0", long)]), Array(6).fill(PAGE_DOWN));
add(
  "changelog when up to date",
  "changelog",
  changelog([release("v2.0.0", "two"), release("v2.0.0-x", "x")], { current: "2.0.0" }),
  [],
);
add("changelog that is missing", "changelog", changelog([]));
add("changelog without requests left", "changelog", changelog(403));
add("changelog from a file", "changelog", changelog([], {}, "## 2.0.0\n- two\n## 1.5.0\n- one"), [RIGHT]);
add("changelog from a whole file", "changelog", changelog([], {}, "# Changelog\n\nSee our blog."), []);

add("loading", "loading", {
  message: "Checking… (1/2)",
  command: "Checking npm registry…",
  outputLines: ["Checking a...", "npm WARN b"],
  maxLines: 3,
});
add(
  "loading without output",
  "loading",
  { message: "Checking…", command: "", outputLines: [], maxLines: 3 },
  [],
  50,
  30,
);
add("self-update", "self-update", { currentVersion: "1.0.0", latestVersion: "2.0.0" });
add("self-update skipping", "self-update", { currentVersion: "1.0.0", latestVersion: "2.0.0" }, [DOWN]);

function LiveSettings({ initial }) {
  const [config, setConfig] = useState(initial);
  return <Settings config={config} onConfigChange={setConfig} onClose={() => {}} />;
}

const json = (body) => new Response(JSON.stringify(body));
const noop = () => {};

/** The registry and GitHub for one scenario. */
function answerRequests(props) {
  globalThis.fetch = async (input) => {
    const url = typeof input === "string" ? input : input.url;
    if (url.includes("raw.githubusercontent.com")) {
      return props.file && url.endsWith("/HEAD/CHANGELOG.md")
        ? new Response(props.file)
        : new Response("", { status: 404 });
    }
    if (url.includes("api.github.com")) {
      return typeof props.releases === "number" ? new Response("", { status: props.releases }) : json(props.releases);
    }
    if (url.endsWith("/latest")) return json({ version: "1.0.0", repository: { url: "https://github.com/o/r.git" } });
    return json(props.packument);
  };
}

function screen(name, props) {
  if (name === "list") {
    const { packages, config, frequency, showAll } = props;
    return (
      <PackageList
        packages={packages}
        onToggle={noop}
        onToggleMany={noop}
        onSelectVersion={noop}
        onViewChangelog={noop}
        onConfirm={noop}
        groupByScope={config.groupByScope}
        groupScopes={config.groupScopes}
        groupsOnTop={config.groupsOnTop}
        frequencySort={config.frequencySort}
        frequency={frequency}
        separateDevDeps={config.separateDevDeps}
        showAll={showAll}
      />
    );
  }
  if (name === "settings") return <LiveSettings initial={props.config} />;
  if (name === "versions") return <VersionPicker pkg={props.package} onSelect={noop} onCancel={noop} onError={noop} />;
  if (name === "changelog") return <ChangelogPanel pkg={props.package} onClose={noop} onError={noop} />;
  if (name === "loading") return <TerminalOutputBox {...props} />;
  return <SelfUpdatePrompt {...props} onUpdate={noop} onSkip={noop} />;
}

const wait = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

async function record({ columns, rows, keys, ...scenario }) {
  let frame = "";
  const stdout = Object.assign(new EventEmitter(), { columns, rows, write: (text) => void (frame = text) });
  let data = null;
  const stdin = Object.assign(new EventEmitter(), {
    isTTY: true,
    setEncoding: noop,
    setRawMode: noop,
    resume: noop,
    pause: noop,
    ref: noop,
    unref: noop,
    read: () => {
      const text = data;
      data = null;
      return text;
    },
  });
  answerRequests(scenario.props);
  const app = render(screen(scenario.screen, scenario.props), {
    stdout,
    stdin,
    debug: true,
    exitOnCtrlC: false,
    patchConsole: false,
  });
  for (let i = 0; i < 200 && (i < 6 || frame.includes("fetching")); i++) await wait(10);
  if (frame.includes("fetching")) throw new Error(`${scenario.name} never loads`);
  for (const key of keys) {
    data = key;
    stdin.emit("readable");
    await wait(15);
  }
  await wait(40);
  const last = frame;
  app.unmount();
  return last;
}

const frames = [];
for (const scenario of scenarios) frames.push(JSON.stringify({ ...scenario, frame: await record(scenario) }));
write("screens.jsonl", frames);
console.log(`${scenarios.length} screens`);
process.exit(0);
