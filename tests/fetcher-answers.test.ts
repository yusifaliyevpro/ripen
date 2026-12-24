import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { RegistryAnswer } from "../src/lib/schemas";

/** Stands in for `registry.json`. */
let saved: Map<string, RegistryAnswer>;
const saveAnswers = vi.fn<(answers: Map<string, RegistryAnswer>) => void>((answers) => (saved = new Map(answers)));
vi.mock("../src/config", () => ({
  loadAnswers: () => new Map(saved),
  saveAnswers: (answers: Map<string, RegistryAnswer>) => saveAnswers(answers),
}));

const originalFetch = globalThis.fetch;

type Sent = { url: string; etag: string | null; signal?: AbortSignal | null };
let requests: Sent[];
let respond: (sent: Sent) => Response;

/** Every scan is a new run of ripen, that knows only what was saved. */
async function scan(current: string, { name = "pkg", showAll = false } = {}) {
  vi.resetModules();
  const { getOutdatedPackages } = await import("../src/fetcher");
  requests = [];
  const result = await getOutdatedPackages("pnpm", ".", false, undefined, showAll, {
    dependencies: { [name]: current },
  });
  return result.ok ? result.packages.map((p) => [p.latest, p.latestPublishedAt]) : result.error;
}

const sentEtags = () => requests.map((request) => request.etag);

beforeEach(() => {
  saved = new Map();
  saveAnswers.mockClear();
  globalThis.fetch = vi.fn<typeof fetch>(async (input, init) => {
    const url = new Request(input).url.replace("https://registry.npmjs.org/", "");
    const sent = { url, etag: new Headers(init?.headers).get("if-none-match"), signal: init?.signal };
    requests.push(sent);
    return respond(sent);
  });
});

afterEach(() => {
  globalThis.fetch = originalFetch;
});

describe("remembered answers", () => {
  let etag: string;
  let document: unknown;

  beforeEach(() => {
    etag = 'W/"one"';
    document = {
      "dist-tags": { latest: "2.0.0", beta: "3.0.0-beta.2" },
      versions: { "1.0.0": {}, "1.9.0": {}, "2.0.0": {}, "3.0.0-beta.2": {} },
      time: { "1.9.0": "date of 1.9.0", "2.0.0": "date of 2.0.0", "3.0.0-beta.2": "date of beta" },
    };
    respond = (sent) =>
      sent.etag === etag
        ? new Response(null, { status: 304 })
        : new Response(JSON.stringify(document), { headers: { etag } });
  });

  it("sends the ETag and reuses the answer on 304", async () => {
    expect(await scan("^1.0.0")).toEqual([["2.0.0", "date of 2.0.0"]]);
    expect(sentEtags()).toEqual([null]);
    expect(Object.fromEntries(saved)).toEqual({ pkg: { etag, version: "2.0.0", published_at: "date of 2.0.0" } });
    saveAnswers.mockClear();

    expect(await scan("^1.0.0")).toEqual([["2.0.0", "date of 2.0.0"]]);
    expect(sentEtags()).toEqual([etag]);
    expect(saveAnswers, "nothing new to save").not.toHaveBeenCalled();
  });

  it("replaces the answer when the package has changed", async () => {
    await scan("^1.0.0");
    etag = 'W/"two"';
    document = { "dist-tags": { latest: "2.1.0" }, versions: { "2.1.0": {} }, time: { "2.1.0": "date of 2.1.0" } };
    expect(await scan("^1.0.0")).toEqual([["2.1.0", "date of 2.1.0"]]);
    expect(sentEtags()).toEqual(['W/"one"']);
    expect(saved.get("pkg")).toEqual({ etag, version: "2.1.0", published_at: "date of 2.1.0" });
  });

  it("asks for everything again when a date is needed that nobody needed before", async () => {
    expect(await scan("^2.0.0")).toEqual([]);
    expect(saved.get("pkg")).toEqual({ etag, version: "2.0.0", published_at: null });
    expect(await scan("^2.0.0")).toEqual([]);
    expect(sentEtags()).toEqual([etag]);

    expect(await scan("^2.0.0", { showAll: true })).toEqual([["2.0.0", "date of 2.0.0"]]);
    expect(sentEtags()).toEqual([null]);
    expect(await scan("^2.0.0", { showAll: true })).toEqual([["2.0.0", "date of 2.0.0"]]);
    expect(sentEtags()).toEqual([etag]);
  });

  it("remembers that npm has no date", async () => {
    document = { "dist-tags": { latest: "2.0.0" }, versions: { "2.0.0": {} }, time: {} };
    for (const expected of [null, etag]) {
      expect(await scan("^1.0.0")).toEqual([["2.0.0", undefined]]);
      expect(sentEtags()).toEqual([expected]);
    }
    expect(saved.get("pkg")?.published_at).toBe("");
  });

  it("keeps separate answers for pre-release channels and pinned majors", async () => {
    const name = "@types/node";
    expect(await scan("^1.0.0", { name })).toEqual([["1.9.0", "date of 1.9.0"]]);
    expect(await scan("3.0.0-beta.1")).toEqual([["3.0.0-beta.2", "date of beta"]]);
    expect(await scan("^1.0.0")).toEqual([["2.0.0", "date of 2.0.0"]]);
    expect([...saved.keys()]).toEqual(["@types/node@1", "pkg@beta", "pkg"]);
    expect(await scan("3.0.0-beta.1")).toEqual([["3.0.0-beta.2", "date of beta"]]);
    expect(sentEtags()).toEqual([etag]);
  });

  it("never shows an old answer without asking npm", async () => {
    await scan("^1.0.0");
    respond = () => {
      throw new Error("offline");
    };
    expect(await scan("^1.0.0")).toMatch(/npm registry/);
    respond = () => new Response(null, { status: 500 });
    expect(await scan("^1.0.0")).toMatch(/npm registry/);
  });
});

describe("the date of a version in a big document", () => {
  const entries = Array.from({ length: 30_000 }, (_, n) => [
    `1.0.${n}`,
    { dist: { tarball: `https://example.com/${n}.tgz` } },
  ]);
  const big = JSON.stringify({
    "dist-tags": { latest: "1.0.9" },
    versions: Object.fromEntries(entries),
    time: { "1.0.9": "2024-05-06T00:00:00.000Z" },
  });

  /** Without its end, the document goes on with spaces forever. */
  const registry = (upload: unknown, hasEnd: boolean) => (sent: Sent) => {
    if (sent.url === "pkg/1.0.9") return new Response(JSON.stringify(upload));
    const bytes = new TextEncoder().encode(big);
    let position = 0;
    const body = new ReadableStream<Uint8Array>({
      async pull(controller) {
        await new Promise((resolve) => setImmediate(resolve));
        const end = position + 65_536;
        if (end < bytes.length) controller.enqueue(bytes.slice(position, end));
        else if (!hasEnd) controller.enqueue(new TextEncoder().encode(" "));
        else {
          controller.enqueue(bytes.slice(position));
          controller.close();
        }
        if (end < bytes.length) position = end;
      },
    });
    return new Response(body, { headers: { etag: "one" } });
  };

  it("comes from the entry of that version when it is there first", async () => {
    respond = registry({ _npmOperationalInternal: { tmp: "tmp/pkg_1.0.9_1733418125283_0.5123" } }, false);
    expect(await scan("^1.0.0")).toEqual([["1.0.9", "2024-12-05T17:02:05.283Z"]]);
    expect(requests.map((request) => request.url)).toEqual(["pkg", "pkg/1.0.9"]);
    expect(saved.get("pkg")).toEqual({ etag: "one", version: "1.0.9", published_at: "2024-12-05T17:02:05.283Z" });
  });

  it("comes from the end of the document when that entry has no time", async () => {
    respond = registry({ version: "1.0.9" }, true);
    expect(await scan("^1.0.0")).toEqual([["1.0.9", "2024-05-06T00:00:00.000Z"]]);
    expect(requests.map((request) => request.url)).toEqual(["pkg", "pkg/1.0.9"]);
    expect(
      requests.every((request) => request.signal?.aborted),
      "nothing is left running",
    ).toBe(true);
  });

  it("isn't asked for when the installed version is up to date", async () => {
    respond = registry({}, true);
    expect(await scan("^1.0.9")).toEqual([]);
    expect(requests.map((request) => request.url)).toEqual(["pkg"]);
  });
});
