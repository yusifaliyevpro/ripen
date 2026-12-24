import { describe, expect, it, vi } from "vitest";
import { FAR, findVersion, PackumentReader, readPackument, type Target } from "../src/lib/packument";

async function* inPieces(text: string, size: number, onRead?: (length: number) => void): AsyncGenerator<Uint8Array> {
  const bytes = Buffer.from(text);
  for (let start = 0; start < bytes.length; start += size) {
    const piece = bytes.subarray(start, start + size);
    onRead?.(piece.length);
    yield piece;
  }
}

const noDate = async () => null;

const findIn = (text: string) => findVersion(inPieces(text, 9), { name: "pkg" }, () => true, noDate);

const DOCUMENT = String.raw` { "_id" : "pkg", "nothing": null, "yes": true, "number": -1.5e3, "list": [1, "]", {"a": "}"}],
  "tricky \" \\ key": "a \\\" } ] , \\", "empty": {}, "none": [], "nested": { "versions": { "9.9.9": {} } },
  "dist-tags": { "latest": "2.0.0", "next": "3.0.0-rc.1", "caf\u00e9": "1.0.0", "日本 \"\\": "1.0.0" },
  "versions": { "1.0.0": { "scripts": { "x": "echo \"}\" \\" }, "time": {} }, "2.0.0": {}, "3.0.0-rc.1": { "a": [[[]]] } },
  "time": { "created": "2020-01-01T00:00:00.000Z", "1.0.0": "2021-01-01T00:00:00.000Z",
    "2.0.0": "2022-01-01T00:00:00.000Z" }, "readme": "日本語 \ud83d\ude00 { \"time\": " } `;

describe("PackumentReader", () => {
  // Pieces of one byte split every escape and every multi-byte character.
  it.each([1, 2, 3, 5, 7, 64, 100_000])("reads the same as JSON.parse in pieces of %i bytes", async (size) => {
    const expected = JSON.parse(DOCUMENT);
    const packument = await readPackument(inPieces(DOCUMENT, size));
    expect([...packument.distTags]).toEqual(Object.entries(expected["dist-tags"]));
    expect(packument.versions).toEqual(["1.0.0", "2.0.0", "3.0.0-rc.1"]);
    expect([...packument.time]).toEqual(Object.entries(expected.time));
  });

  it("reads the same wherever a document is split in two", () => {
    const bytes = Buffer.from(DOCUMENT);
    for (let split = 0; split <= bytes.length; split++) {
      const packument = new PackumentReader();
      packument.write(bytes.subarray(0, split));
      packument.write(bytes.subarray(split));
      packument.end();
      expect([packument.distTags.size, packument.versions.length, packument.time.size]).toEqual([4, 3, 3]);
    }
  });

  it("fails on documents that end early", () => {
    const bytes = Buffer.from(DOCUMENT.trimEnd());
    for (let length = 0; length < bytes.length; length++) {
      const packument = new PackumentReader();
      packument.write(bytes.subarray(0, length));
      expect(() => packument.end(), `${length} bytes`).toThrow("Incomplete");
    }
  });

  it.each([
    "[]",
    "null",
    "{,}",
    "<html></html>",
    '{"dist-tags":{},"versions":{}}',
    '{"dist-tags":{},"versions":[],"time":{}}',
    '{"dist-tags":{},"versions":"no","time":{}}',
    '{"dist-tags":{"latest":1},"versions":{},"time":{}}',
    '{"dist-tags":{},"versions":{},"time":{"unpublished":{"name":"pkg"}}}',
    '{"dist-tags":{"bad \\x escape":"1.0.0"},"versions":{},"time":{}}',
  ])("fails on %s", async (text) => {
    await expect(readPackument(inPieces(text, 4))).rejects.toThrow(/Expected|Incomplete|JSON/);
  });
});

describe("findVersion", () => {
  const tags = '"dist-tags":{"latest":"2.0.0","beta":"3.0.0-beta.1"}';
  const versions = '"versions":{"1.0.0":{},"1.5.0":{},"2.0.0":{},"1.4.0":{},"1.9.0-rc.1":{},"3.0.0-beta.1":{}}';
  const time = '"time":{"1.5.0":"b","3.0.0-beta.1":"c","2.0.0":"a"}';

  it.each([
    [tags, versions, time],
    [tags, time, versions],
    [versions, tags, time],
    [versions, time, tags],
    [time, tags, versions],
    [time, versions, tags],
  ])("finds the version in any order: %s %s %s", async (...parts) => {
    const find = (target: Partial<Target>) =>
      findVersion(inPieces(`{${parts.join()}}`, 9), { name: "pkg", ...target }, () => true, noDate);
    expect(await find({})).toEqual({ version: "2.0.0", publishedAt: "a" });
    expect(await find({ channel: "beta" })).toEqual({ version: "3.0.0-beta.1", publishedAt: "c" });
    expect(await find({ channel: "gone" })).toEqual({ version: "2.0.0", publishedAt: "a" });
    expect(await find({ pinMajor: 1 })).toEqual({ version: "1.5.0", publishedAt: "b" });
    expect(await find({ pinMajor: 7 })).toBeNull();
  });

  it("takes the last version when there is no tag, and an empty date when npm has none", async () => {
    expect(await findIn('{"dist-tags":{},"versions":{"1.0.0":{},"2.0.0":{}},"time":{}}')).toEqual({
      version: "2.0.0",
      publishedAt: "",
    });
    expect(await findIn('{"dist-tags":{},"versions":{},"time":{}}')).toBeNull();
  });

  it("fails when the document ends before the answer", async () => {
    const text = `{${tags},${versions},"time":{"1.5.0":"b"`;
    await expect(findVersion(inPieces(text, 9), { name: "pkg" }, () => true, noDate)).rejects.toThrow("Incomplete");
  });

  /** About 3 MB, with the date at the end. */
  const entries = Array.from(
    { length: 30_000 },
    (_, n) => `"1.0.${n}":{"dist":{"tarball":"https://example.com/${n}.tgz","size":${n}}}`,
  );
  const large = `{"dist-tags":{"latest":"1.0.9"},"versions":{${entries.join()}},"time":{"1.0.9":"from the document"}}`;

  it("stops after the tags when nobody needs the date", async () => {
    let read = 0;
    const body = inPieces(large, 4096, (length) => (read += length));
    const fetchDate = vi.fn<typeof noDate>(noDate);
    expect(await findVersion(body, { name: "big" }, () => false, fetchDate)).toEqual({
      version: "1.0.9",
      publishedAt: null,
    });
    expect(read).toBe(4096);
    expect(fetchDate).not.toHaveBeenCalled();
  });

  it("asks for the single version once a document turns out to be big, and stops when that is quicker", async () => {
    let read = 0;
    let resolveDate: ((date: string) => void) | undefined;
    const fetchDate = vi.fn<(version: string) => Promise<string | null>>(
      () => new Promise((resolve) => (resolveDate = resolve)),
    );
    let askedAfter = 0;
    const body = inPieces(large, 4096, (length) => {
      read += length;
      if (fetchDate.mock.calls.length === 0) askedAfter = read;
      if (read > FAR + 400_000) resolveDate?.("from the version");
    });
    expect(await findVersion(body, { name: "big" }, () => true, fetchDate)).toEqual({
      version: "1.0.9",
      publishedAt: "from the version",
    });
    expect(fetchDate.mock.calls).toEqual([["1.0.9"]]);
    expect(askedAfter).toBe(FAR);
    expect(read).toBeGreaterThan(FAR + 400_000);
    expect(read).toBeLessThan(FAR + 420_000);
  });

  it("uses the date in the document when the single version has none or takes longer", async () => {
    for (const fetchDate of [noDate, () => new Promise<null>(() => {})]) {
      expect(await findVersion(inPieces(large, 4096), { name: "big" }, () => true, fetchDate)).toEqual({
        version: "1.0.9",
        publishedAt: "from the document",
      });
    }
  });
});
