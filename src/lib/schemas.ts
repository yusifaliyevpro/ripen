import * as v from "valibot";

/** A package's `repository` field as it appears in npm metadata. */
export const NpmRepositorySchema = v.union([
  v.string(),
  v.object({ url: v.optional(v.string()), directory: v.optional(v.string()) }),
]);

/**
 * A single published version's manifest (e.g. the `/:package/latest` endpoint).
 * Every published manifest carries a `version` (an npm invariant), so it is
 * required; `repository` is genuinely absent on many packages, so it stays
 * optional.
 */
export const NpmVersionManifestSchema = v.object({
  version: v.string(),
  repository: v.optional(NpmRepositorySchema),
});

/** The part of a single version's manifest that tells when it was uploaded. Undocumented, so it may be missing. */
export const NpmUploadSchema = v.object({
  /** `tmp` is e.g. `tmp/react_19.0.0_1733418125283_0.5123`, with the time in milliseconds. */
  _npmOperationalInternal: v.object({ tmp: v.string() }),
});

/**
 * A GitHub release (subset of the REST `/releases` response ripen uses).
 * `tag_name`, `html_url`, `draft` and `prerelease` are always present on a
 * release object; `body` is present but may be `null` when the release has no
 * notes.
 */
export const GitHubReleaseSchema = v.object({
  tag_name: v.string(),
  body: v.nullable(v.string()),
  html_url: v.string(),
  draft: v.boolean(),
  prerelease: v.boolean(),
});

export const GitHubReleasesSchema = v.array(GitHubReleaseSchema);

/** ripen's own `registry.json`: what npm answered about each package, and the ETag to ask whether it still holds. */
export const RegistryAnswersSchema = v.record(
  v.string(),
  v.object({
    etag: v.string(),
    version: v.string(),
    /** `null` when nobody needed the date, `""` when npm has none. */
    published_at: v.nullable(v.string()),
  }),
);

/** `npm ls -g --json` / `pnpm ls -g --json` output (subset). */
export const GlobalListOutputSchema = v.object({
  dependencies: v.optional(v.record(v.string(), v.object({ version: v.optional(v.string()) }))),
});

/** `pnpm ls -g --json` may wrap the result in a one-element array. */
export const GlobalListOutputArraySchema = v.array(GlobalListOutputSchema);

/** One ndjson line from `yarn global list --json`. */
export const YarnListLineSchema = v.object({
  type: v.string(),
  data: v.optional(v.object({ trees: v.array(v.object({ name: v.optional(v.string()) })) })),
});

/** One dependency entry in `npm`/`pnpm outdated --json`. */
export const OutdatedInfoSchema = v.object({
  current: v.optional(v.string()),
  wanted: v.optional(v.string()),
  latest: v.string(),
  dependent: v.optional(v.string()),
});

/** The full `npm`/`pnpm outdated --json` document: a record keyed by package name. */
export const OutdatedInfoRecordSchema = v.record(v.string(), OutdatedInfoSchema);

/** One ndjson line from `yarn outdated --json`. */
export const YarnOutdatedLineSchema = v.object({
  type: v.string(),
  data: v.optional(v.object({ body: v.array(v.array(v.string())) })),
});

export type NpmRepository = v.InferOutput<typeof NpmRepositorySchema>;
export type NpmVersionManifest = v.InferOutput<typeof NpmVersionManifestSchema>;
export type RegistryAnswer = v.InferOutput<typeof RegistryAnswersSchema>[string];
export type GitHubRelease = v.InferOutput<typeof GitHubReleaseSchema>;
export type GlobalListOutput = v.InferOutput<typeof GlobalListOutputSchema>;
export type YarnListLine = v.InferOutput<typeof YarnListLineSchema>;
export type OutdatedInfo = v.InferOutput<typeof OutdatedInfoSchema>;
export type YarnOutdatedLine = v.InferOutput<typeof YarnOutdatedLineSchema>;
