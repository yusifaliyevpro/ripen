import { beforeEach, describe, expect, it, vi } from "vitest";

// In-memory filesystem keyed by absolute path. The config module computes its
// paths from the real homedir/join at import time; we only intercept the fs
// calls so no real files are touched.
const files = new Map<string, string>();

vi.mock("node:fs", () => ({
  readFileSync: (p: string) => {
    if (!files.has(p)) {
      const err = new Error(`ENOENT: ${p}`);
      throw err;
    }
    return files.get(p);
  },
  writeFileSync: (p: string, data: string) => {
    files.set(p, data);
  },
  mkdirSync: () => undefined,
}));

const {
  DEFAULT_CONFIG,
  incrementFrequency,
  loadAnswers,
  loadCachedLatestVersion,
  loadConfig,
  loadFrequency,
  saveAnswers,
  saveCachedLatestVersion,
  saveConfig,
} = await import("../src/config");

beforeEach(() => {
  files.clear();
});

describe("loadConfig", () => {
  it("returns defaults when no config file exists", () => {
    expect(loadConfig()).toEqual(DEFAULT_CONFIG);
  });

  it("round-trips a saved config", () => {
    const custom = { ...DEFAULT_CONFIG, groupByScope: true, groupScopes: ["@heroui"] };
    saveConfig(custom);
    expect(loadConfig()).toEqual(custom);
  });

  it("merges a partial config over the defaults", () => {
    // Simulate an older config file missing newer keys.
    saveConfig(DEFAULT_CONFIG);
    const [path] = [...files.keys()];
    files.set(path, JSON.stringify({ frequencySort: true }));
    expect(loadConfig()).toEqual({ ...DEFAULT_CONFIG, frequencySort: true });
  });

  it("scans every global package manager by default", () => {
    expect(loadConfig().excludedGlobalManagers).toEqual([]);
  });

  it("falls back to defaults on malformed JSON", () => {
    saveConfig(DEFAULT_CONFIG);
    const [path] = [...files.keys()];
    files.set(path, "{ not valid json");
    expect(loadConfig()).toEqual(DEFAULT_CONFIG);
  });
});

describe("frequency tracking", () => {
  it("returns an empty map when nothing is tracked", () => {
    expect(loadFrequency()).toEqual({});
  });

  it("increments counts across calls", () => {
    incrementFrequency(["react", "zod"]);
    incrementFrequency(["react"]);
    expect(loadFrequency()).toEqual({ react: 2, zod: 1 });
  });
});

describe("self-update cache", () => {
  it("returns null when no cache file exists", () => {
    expect(loadCachedLatestVersion()).toBeNull();
  });

  it("round-trips the cached latest version", () => {
    saveCachedLatestVersion("2.5.0");
    expect(loadCachedLatestVersion()).toBe("2.5.0");
  });

  it("returns null when the cache file is malformed", () => {
    saveCachedLatestVersion("2.5.0");
    const [path] = [...files.keys()];
    files.set(path, "{ not json");
    expect(loadCachedLatestVersion()).toBeNull();
  });

  it("returns null when latestVersion is missing or not a string", () => {
    saveCachedLatestVersion("2.5.0");
    const [path] = [...files.keys()];
    files.set(path, JSON.stringify({ latestVersion: 123 }));
    expect(loadCachedLatestVersion()).toBeNull();
  });
});

const answer = (n: number) => ({ etag: `W/"${n}"`, version: `1.0.${n}`, published_at: n % 2 ? "" : null });

describe("remembered registry answers", () => {
  it("round-trips, in a file in ripen's folder", () => {
    expect(loadAnswers()).toEqual(new Map());
    const answers = new Map([
      ["@types/node@24", answer(1)],
      ["react", answer(2)],
    ]);
    saveAnswers(answers);
    const [[path, text]] = files;
    expect(path.replaceAll("\\", "/")).toMatch(/\/\.config\/ripen\/registry\.json$/);
    expect(JSON.parse(text)).toEqual({
      "@types/node@24": { etag: 'W/"1"', version: "1.0.1", published_at: "" },
      react: { etag: 'W/"2"', version: "1.0.2", published_at: null },
    });
    expect(loadAnswers()).toEqual(answers);
  });

  it("keeps the newest 2000", () => {
    saveAnswers(new Map(Array.from({ length: 2500 }, (_, n) => [`pkg-${n}`, answer(n)])));
    const names = [...loadAnswers().keys()];
    expect(names).toHaveLength(2000);
    expect([names[0], names.at(-1)]).toEqual(["pkg-500", "pkg-2499"]);
  });

  it.each([
    "{ broken",
    "",
    "null",
    "[1]",
    '{"react":"19.0.0"}',
    '{"react":{"etag":1,"version":"1.0.0","published_at":null}}',
  ])("treats %j as empty", (text) => {
    saveAnswers(new Map());
    files.set([...files.keys()][0], text);
    expect(loadAnswers()).toEqual(new Map());
  });
});
