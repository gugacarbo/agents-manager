import { z } from "zod";
import {
	type ConfigCategory,
	type ConfigScope,
	type CoreError,
	commands,
	type LibraryImportCandidate_Deserialize,
	type LibraryImportItemResult_Deserialize,
	type LibraryImportResult_Deserialize,
	type LibraryItem_Deserialize,
	type LibrarySourceConfig_Deserialize,
	type SecretSpan,
	type SshErrorKind,
	type SyncPreviewAuxFile_Serialize,
	type SyncPreviewItem_Serialize,
	type SyncSelection_Deserialize,
	type SyncTarget_Deserialize,
} from "@/bindings/tauri";
import { formatCoreError, ipcCall } from "@/lib/ipc/ipc-errors";
import { agentKindSchema } from "@/lib/ipc/schemas";

async function sha256Hex(text: string) {
	const digest = await crypto.subtle.digest(
		"SHA-256",
		new TextEncoder().encode(text),
	);
	return Array.from(new Uint8Array(digest), (byte) =>
		byte.toString(16).padStart(2, "0"),
	).join("");
}

export const libraryItemsQueryKey = ["library-items"] as const;
export const librarySourceQueryKey = ["library-source"] as const;
export const libraryItemContentQueryKey = (id: string) =>
	["library-item", id] as const;
export const libraryImportCandidatesQueryKey = [
	"library-import-candidates",
] as const;

const category = z.enum([
	"mcps",
	"skills",
	"rules",
	"settings",
]) satisfies z.ZodType<ConfigCategory>;
const scope = z.enum(["global", "project"]) satisfies z.ZodType<ConfigScope>;
const librarySourceKind = z.enum(["local", "ssh"]);
const librarySourceConfig = z.object({
	kind: librarySourceKind,
	localPath: z.string().nullish(),
	sshEnvId: z.string().nullish(),
	remotePath: z.string().nullish(),
}) satisfies z.ZodType<LibrarySourceConfig_Deserialize>;
const selection = z.object({
	agent: agentKindSchema,
	scope,
	projectId: z.string().nullish(),
	sshEnvId: z.string().nullish(),
	copy: z.boolean().nullish(),
}) satisfies z.ZodType<SyncSelection_Deserialize>;
const target = z.object({
	agent: agentKindSchema,
	scope,
	projectId: z.string().nullish(),
	sshEnvId: z.string().nullish(),
	path: z.string(),
	status: z.enum([
		"in-sync",
		"drifted",
		"outdated",
		"not-linked",
		"broken-symlink",
		"unknown",
	]),
	strategy: z.enum(["symlink", "copy", "merge"]).nullish(),
}) satisfies z.ZodType<SyncTarget_Deserialize>;
const item = z.object({
	id: z.string(),
	category,
	agent: agentKindSchema.nullish(),
	name: z.string(),
	sourcePath: z.string(),
	hasLiteralSecrets: z.boolean(),
	targets: z.array(target),
	sourceMissing: z.boolean().optional(),
}) satisfies z.ZodType<LibraryItem_Deserialize>;
const secretSpan = z.object({
	startByte: z.number(),
	endByte: z.number(),
	kind: z.string(),
}) satisfies z.ZodType<SecretSpan>;
const previewAuxFile = z.object({
	relativePath: z.string(),
	currentSha256: z.string().nullable(),
	proposedSha256: z.string().nullable(),
	changed: z.boolean(),
	hasLiteralSecrets: z.boolean(),
}) satisfies z.ZodType<SyncPreviewAuxFile_Serialize>;
const preview = z.object({
	currentSecretSpans: z.array(secretSpan),
	proposedSecretSpans: z.array(secretSpan),
	targetPath: z.string(),
	agent: agentKindSchema,
	scope,
	projectId: z.string().nullable(),
	sshEnvId: z.string().nullable(),
	strategy: z.enum(["symlink", "copy", "merge"]),
	currentContent: z.string().nullable(),
	proposedContent: z.string(),
	expectedSha256: z.string().nullable(),
	changed: z.boolean(),
	warnings: z.array(z.string()),
	skillAuxFiles: z.array(previewAuxFile).default([]),
}) satisfies z.ZodType<SyncPreviewItem_Serialize>;
const importSourceKind = z.enum(["global", "project", "ssh"]);
const importConflictStatus = z.enum(["new", "existing"]);
const importConflictAction = z.enum(["skip", "overwrite", "rename"]);
const importCandidate = z.object({
	candidateId: z.string(),
	category,
	name: z.string(),
	slug: z.string(),
	targetItemId: z.string(),
	agent: agentKindSchema,
	sourceKind: importSourceKind,
	sourceLabel: z.string(),
	projectId: z.string().nullish(),
	sshEnvId: z.string().nullish(),
	sourcePath: z.string(),
	mcpServerName: z.string().nullish(),
	conflictStatus: importConflictStatus,
	hasLiteralSecrets: z.boolean(),
	previewContent: z.string(),
	sourceSha256: z.string().optional(),
}) satisfies z.ZodType<LibraryImportCandidate_Deserialize>;
// Manual mirror of the Rust `LibraryImportDiscovery`/`LibraryImportWarning`
// types (bindings are frozen until the final regen): discovery now returns
// candidates plus non-blocking per-source warnings instead of a bare array.
const importWarning = z.object({
	sourceLabel: z.string(),
	sourcePath: z.string(),
	message: z.string(),
});
const importDiscovery = z.object({
	candidates: z.array(importCandidate),
	warnings: z.array(importWarning).default([]),
});
const sshErrorKind = z.enum([
	"invalid-input",
	"client-unavailable",
	"authentication",
	"host-key",
	"timeout",
	"connection",
	"protocol",
]) satisfies z.ZodType<SshErrorKind>;

/**
 * Runtime schema for the `CoreError` carried in import results. Replaces a
 * bare `z.custom<CoreError>()` (no validation): unit variants are the known
 * strings and object variants must carry their typed fields, so a malformed
 * payload from the backend is rejected instead of passing through unchecked.
 */
export const coreErrorSchema = z.union([
	z.enum([
		"RemoteDestinationChanged",
		"RemoteUnconfirmed",
		"SecretConfirmationRequired",
		"ExternalConflict",
		"RuleContentHasMarker",
	]),
	z.object({
		SshError: z.object({ kind: sshErrorKind, message: z.string() }),
	}),
	z.object({
		DuplicateProject: z.object({
			id: z.string(),
			root_path: z.string(),
		}),
	}),
	z.object({ PermissionDenied: z.object({ message: z.string() }) }),
	z.object({ PathNotAllowed: z.object({ path: z.string() }) }),
	z.object({ SyntaxError: z.object({ message: z.string() }) }),
	z.object({ IoError: z.object({ message: z.string() }) }),
	z.object({ Serialization: z.object({ message: z.string() }) }),
	z.object({ InvalidPath: z.object({ path: z.string() }) }),
	z.object({ NotFound: z.object({ target: z.string() }) }),
	z.object({
		MalformedRuleMarkers: z.object({ path: z.string(), line: z.number() }),
	}),
]) satisfies z.ZodType<CoreError>;

// Compile-time exhaustiveness: every `CoreError` variant must be covered by
// the schema above. Omitting a variant makes `_ExhaustiveCoreError` resolve
// to `never`, so assigning `true` fails `tsc` instead of silently stripping
// the variant at runtime.
type _ExhaustiveCoreError =
	Exclude<CoreError, z.infer<typeof coreErrorSchema>> extends never
		? true
		: never;
const _exhaustiveCheck: _ExhaustiveCoreError = true;
// Read the check so `noUnusedLocals` does not flag it; the assignment above
// is the compile-time assertion.
void _exhaustiveCheck;

const importItemStatus = z.enum([
	"imported",
	"overwritten",
	"skipped",
	"failed",
]);
const importItemResult = z.object({
	candidateId: z.string(),
	name: z.string(),
	status: importItemStatus,
	item: item.nullish(),
	error: coreErrorSchema.nullish(),
}) satisfies z.ZodType<LibraryImportItemResult_Deserialize>;
const importResult = z.object({
	results: z.array(importItemResult),
	importedCount: z.number(),
	overwrittenCount: z.number(),
	skippedCount: z.number(),
	failedCount: z.number(),
}) satisfies z.ZodType<LibraryImportResult_Deserialize>;

export type AgentKind = z.infer<typeof agentKindSchema>;
export type LibrarySourceKind = z.infer<typeof librarySourceKind>;
export type LibrarySourceConfig = z.infer<typeof librarySourceConfig>;
export type LibraryItem = z.infer<typeof item>;
export type SyncSelection = z.infer<typeof selection>;
export type SyncPreview = z.infer<typeof preview>;
export type Category = z.infer<typeof category>;
export type ImportSourceKind = z.infer<typeof importSourceKind>;
export type ImportConflictAction = z.infer<typeof importConflictAction>;
export type LibraryImportCandidate = z.infer<typeof importCandidate>;
export type LibraryImportResult = z.infer<typeof importResult>;
export interface LibraryImportSelection {
	candidateId: string;
	category: Category;
	agent?: AgentKind | null;
	name: string;
	sourceKind: ImportSourceKind;
	sourcePath: string;
	projectId?: string | null;
	sshEnvId?: string | null;
	mcpServerName?: string | null;
	conflictAction: ImportConflictAction;
	confirmLiteralSecrets?: boolean | null;
	sourceSha256?: string | null;
}

export const library = {
	getSource: async () =>
		ipcCall(async () =>
			librarySourceConfig.parse(await commands.getLibrarySource()),
		),
	setSource: async (config: LibrarySourceConfig) =>
		ipcCall(async () =>
			librarySourceConfig.parse(await commands.setLibrarySource(config)),
		),
	list: async () =>
		ipcCall(async () => item.array().parse(await commands.listLibraryItems())),
	promote: async (request: {
		path: string;
		category: Category;
		agent?: AgentKind | null;
		name: string;
		confirmLiteralSecrets?: boolean;
		mcpServerName?: string;
	}) =>
		ipcCall(async () => item.parse(await commands.promoteToLibrary(request))),
	read: (id: string) => ipcCall(() => commands.readLibraryItem(id)),
	/** `baseContent`: what the edit started from, to detect outside changes. */
	save: async ({
		baseContent,
		...request
	}: {
		itemId?: string;
		category: Category;
		agent?: AgentKind | null;
		name: string;
		content: string;
		confirmLiteralSecrets?: boolean;
		baseContent?: string;
	}) =>
		ipcCall(async () => {
			const payload = {
				...request,
				...(baseContent === undefined
					? {}
					: { expectedSha256: await sha256Hex(baseContent) }),
			};
			return item.parse(await commands.saveLibraryItem(payload));
		}),
	/** `baseContent`: what was shown when the user chose to delete. */
	delete: (id: string, baseContent?: string) =>
		ipcCall(async () =>
			commands.deleteLibraryItem(
				id,
				baseContent === undefined ? null : await sha256Hex(baseContent),
			),
		),
	versions: (id: string) => ipcCall(() => commands.listLibraryItemVersions(id)),
	readVersion: (id: string, versionId: string) =>
		ipcCall(() => commands.readLibraryItemVersion(id, versionId)),
	restoreVersion: (id: string, versionId: string, baseContent: string) =>
		ipcCall(async () =>
			item.parse(
				await commands.restoreLibraryItemVersion(
					id,
					versionId,
					await sha256Hex(baseContent),
				),
			),
		),
	unlink: (id: string, path: string, sshEnvId?: string | null) =>
		ipcCall(() => commands.unlinkSync(id, path, sshEnvId ?? null)),
	preview: async (itemId: string, targets: SyncSelection[]) =>
		ipcCall(async () =>
			preview.array().parse(await commands.previewSync({ itemId, targets })),
		),
	apply: (
		itemId: string,
		targets: {
			selection: SyncSelection;
			expectedSha256: string | null | undefined;
		}[],
	) => ipcCall(() => commands.applySync({ itemId, targets })),
	discoverImportCandidates: async () =>
		ipcCall(async () =>
			importDiscovery.parse(await commands.discoverLibraryImportCandidates()),
		),
	importItems: async (items: LibraryImportSelection[]) =>
		ipcCall(async () =>
			importResult.parse(await commands.importToLibrary({ items })),
		),
	message: (error: unknown) => formatCoreError(error).message,
};
