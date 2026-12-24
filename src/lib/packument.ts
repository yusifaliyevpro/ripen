import { compareFullVersions, parseVersion } from "./versions";

const QUOTE = 0x22;
const COMMA = 0x2c;
const COLON = 0x3a;
const OPEN_ARRAY = 0x5b;
const BACKSLASH = 0x5c;
const CLOSE_ARRAY = 0x5d;
const OPEN_OBJECT = 0x7b;
const CLOSE_OBJECT = 0x7d;

type Section = "dist-tags" | "versions" | "time";

const isSection = (key: string): key is Section => key === "dist-tags" || key === "versions" || key === "time";

/** Picks the few parts ripen needs out of a package's npm document (up to 40 MB) while it arrives, without keeping the rest. */
export class PackumentReader {
  readonly distTags = new Map<string, string>();
  readonly versions: string[] = [];
  readonly time = new Map<string, string>();
  /** The parts that were read to their end. */
  readonly complete = new Set<Section>();
  bytesRead = 0;

  #depth = 0;
  #section: Section | undefined;
  #expectsKey = false;
  /** A key in `dist-tags` or `time` that has no value yet. */
  #key: string | undefined;
  #inString = false;
  #isEscaped = false;
  /** The start of a string that continues in the next chunk. */
  #partial: Uint8Array | undefined;
  #isClosed = false;

  /** Throws when the document can't be what npm sends. */
  write(chunk: Uint8Array): void {
    this.bytesRead += chunk.length;
    let index = 0;
    while (index < chunk.length) {
      if (this.#inString) {
        index = this.#readString(chunk, index);
        continue;
      }
      if (this.#depth > 2 || (this.#depth === 2 && !this.#section)) {
        index = this.#skipNested(chunk, index);
        continue;
      }
      switch (chunk[index++]) {
        case QUOTE:
          this.#inString = true;
          break;
        case OPEN_OBJECT:
          this.#depth++;
          this.#expectsKey = true;
          break;
        case OPEN_ARRAY:
          if (this.#depth === 0 || (this.#depth === 1 && this.#section)) throw new Error("Expected an object");
          this.#depth++;
          break;
        case COLON:
          this.#expectsKey = false;
          break;
        case COMMA:
          this.#expectsKey = true;
          if (this.#depth === 2) this.#endEntry();
          break;
        case CLOSE_OBJECT:
        case CLOSE_ARRAY:
          if (this.#depth === 2) {
            this.#endEntry();
            if (this.#section) this.complete.add(this.#section);
          }
          this.#depth--;
          if (this.#depth === 0) this.#isClosed = true;
          break;
      }
    }
  }

  /** Throws when the document stopped early or lacks a part. */
  end(): void {
    if (!this.#isClosed || this.complete.size < 3) throw new Error("Incomplete package document");
  }

  #endEntry(): void {
    if (this.#key !== undefined) throw new Error("Expected a string");
  }

  /** Goes on to the next string, or to where something could be of interest again. */
  #skipNested(chunk: Uint8Array, start: number): number {
    const target = this.#section ? 2 : 1;
    let depth = this.#depth;
    let index = start;
    while (index < chunk.length && depth > target) {
      const byte = chunk[index++];
      if (byte === QUOTE) {
        // Most strings end in the same chunk and need no state.
        while (index < chunk.length && chunk[index] !== QUOTE) index += chunk[index] === BACKSLASH ? 2 : 1;
        if (index >= chunk.length) {
          this.#inString = true;
          this.#isEscaped = index > chunk.length;
        }
        index++;
      } else if (byte === OPEN_OBJECT || byte === OPEN_ARRAY) depth++;
      else if (byte === CLOSE_OBJECT || byte === CLOSE_ARRAY) depth--;
    }
    this.#depth = depth;
    return index;
  }

  /** Reads up to the end of the string or of the chunk, and returns where that is. */
  #readString(chunk: Uint8Array, start: number): number {
    let index = start;
    if (this.#isEscaped) {
      this.#isEscaped = false;
      index++;
    }
    while (index < chunk.length) {
      const byte = chunk[index];
      if (byte === QUOTE) break;
      index += byte === BACKSLASH ? 2 : 1;
    }
    // A backslash was the last byte, so what it escapes comes with the next chunk.
    if (index > chunk.length) this.#isEscaped = true;

    const isEnd = index < chunk.length;
    if (this.#depth === 1 ? this.#expectsKey : this.#depth === 2 && this.#section) {
      let bytes = chunk.subarray(start, index);
      if (this.#partial) bytes = Buffer.concat([this.#partial, bytes]);
      this.#partial = isEnd ? undefined : bytes;
      if (isEnd) this.#endString(JSON.parse(`"${decoder.decode(bytes)}"`));
    }
    if (isEnd) this.#inString = false;
    return index + 1;
  }

  #endString(text: string): void {
    if (this.#depth === 1) {
      this.#section = isSection(text) ? text : undefined;
    } else if (this.#section === "versions") {
      if (this.#expectsKey) this.versions.push(text);
    } else if (this.#expectsKey) {
      this.#key = text;
    } else if (this.#key !== undefined) {
      (this.#section === "time" ? this.time : this.distTags).set(this.#key, text);
      this.#key = undefined;
    }
  }
}

const decoder = new TextDecoder();

/** Reads all of a document. */
export async function readPackument(body: AsyncIterable<Uint8Array>): Promise<PackumentReader> {
  const packument = new PackumentReader();
  for await (const chunk of body) packument.write(chunk);
  packument.end();
  return packument;
}

/** A package to look up. `channel` is its pre-release channel, `pinMajor` restricts it to one major (see `MAJOR_PINNED_PACKAGES`). */
export type Target = { name: string; channel?: string; pinMajor?: number };

/** `publishedAt` is empty when npm doesn't know the date, and `null` when nobody needed it. */
export type RegistryInfo = { version: string; publishedAt: string | null };

/** Highest stable version whose major equals `major`, or null if none exist. */
function latestVersionInMajor(versions: string[], major: number): string | null {
  let best: string | null = null;
  for (const v of versions) {
    if (v.includes("-")) continue; // stable only
    if (parseVersion(v)[0] !== major) continue;
    if (best === null || compareFullVersions(v, best) > 0) best = v;
  }
  return best;
}

/**
 * Version to compare a dependency against: the `latest` dist-tag, or, for one on a pre-release channel, that channel's
 * tag, else it's measured against a lower stable and never outdated. Undefined until enough was read, null if none fits.
 */
function pickVersion(packument: PackumentReader, target: Target): string | null | undefined {
  const { distTags, versions, complete } = packument;
  if (target.pinMajor !== undefined) {
    return complete.has("versions") ? latestVersionInMajor(versions, target.pinMajor) : undefined;
  }
  if (!complete.has("dist-tags")) return undefined;
  const tagged = (target.channel ? distTags.get(target.channel) : undefined) ?? distTags.get("latest");
  if (tagged) return tagged;
  return complete.has("versions") ? (versions.at(-1) ?? null) : undefined;
}

/** Requesting a single version takes about as long as reading this much more of a document. */
export const FAR = 1024 * 1024;

/**
 * Finds the version for `target` and reads no further than necessary. Dates are at the end of a document, so in a big one
 * `fetchDate` gets to look for it as well, and the first answer wins.
 */
export async function findVersion(
  body: AsyncIterable<Uint8Array>,
  target: Target,
  needsDate: (version: string) => boolean,
  fetchDate: (version: string) => Promise<string | null>,
): Promise<RegistryInfo | null> {
  const packument = new PackumentReader();
  let version: string | null | undefined;
  let fetchedDate: string | null | undefined;
  let isFetching = false;

  for await (const chunk of body) {
    packument.write(chunk);
    version ??= pickVersion(packument, target);
    if (version === undefined) continue;
    if (version === null) return null;
    if (!needsDate(version)) return { version, publishedAt: null };

    const publishedAt = packument.time.get(version) ?? fetchedDate;
    if (publishedAt) return { version, publishedAt };
    if (packument.complete.has("time")) return { version, publishedAt: "" };

    if (!isFetching && packument.bytesRead >= FAR) {
      isFetching = true;
      void fetchDate(version).then((date) => (fetchedDate = date));
    }
  }
  throw new Error("Incomplete package document");
}
