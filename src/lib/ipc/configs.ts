import { listen } from "@tauri-apps/api/event";
import { z } from "zod";
import {
	type ConfigDocument as ConfigDocumentBinding,
	type ConfigFileEntry,
	commands,
	type SecretSpan,
} from "@/bindings/tauri";
import { errorCode, formatCoreError, ipcCall } from "@/lib/ipc/ipc-errors";
import { agentKindSchema } from "@/lib/ipc/schemas";

const secretSpanSchema = z.object({
	startByte: z.number(),
	endByte: z.number(),
	kind: z.string(),
}) satisfies z.ZodType<SecretSpan>;

const entrySchema = z.object({
	agent: agentKindSchema,
	category: z.enum(["mcps", "skills", "rules", "settings"]),
	label: z.string(),
	path: z.string(),
	format: z.enum(["json", "toml", "markdown"]),
	exists: z.boolean(),
}) satisfies z.ZodType<ConfigFileEntry>;

const documentSchema = z.object({
	entry: entrySchema,
	content: z.string(),
	sha256: z.string(),
	secretSpans: z.array(secretSpanSchema),
}) satisfies z.ZodType<ConfigDocumentBinding>;

export type ConfigEntry = z.infer<typeof entrySchema>;
export type ConfigDocument = z.infer<typeof documentSchema>;

export const configsScopeQueryKey = (
	projectId: string | undefined,
	kind: z.infer<typeof agentKindSchema>,
) => ["configs", projectId ?? "global", kind] as const;

/** Payload of the `config-file-changed` event (Rust `ConfigFileChanged`). */
const configFileChangedSchema = z.object({
	path: z.string(),
	diskSha256: z.string().nullable(),
});

export const configs = {
	list: async (kind: z.infer<typeof agentKindSchema>) =>
		ipcCall(async () =>
			entrySchema.array().parse(await commands.listAgentConfigs(kind)),
		),
	listForScope: async (
		projectId: string | undefined,
		kind: z.infer<typeof agentKindSchema>,
	) =>
		ipcCall(async () =>
			entrySchema
				.array()
				.parse(
					projectId
						? await commands.listProjectConfigs(projectId, kind)
						: await commands.listAgentConfigs(kind),
				),
		),
	read: async (path: string, entry?: ConfigEntry) => {
		const doc = await ipcCall(async () =>
			documentSchema.parse(await commands.readConfigFile(path)),
		);
		return entry ? { ...doc, entry } : doc;
	},
	save: (path: string, content: string, expectedSha256: string) =>
		ipcCall(() => commands.saveConfigFile({ path, content, expectedSha256 })),
	watch: async (path: string, changed: (hash: string | null) => void) => {
		const unlisten = await listen<unknown>("config-file-changed", (event) => {
			const parsed = configFileChangedSchema.safeParse(event.payload);
			if (parsed.success && parsed.data.path === path) {
				changed(parsed.data.diskSha256);
			}
		});
		try {
			await ipcCall(() => commands.watchConfigFile(path));
		} catch (error) {
			unlisten();
			throw formatCoreError(error);
		}
		return () => {
			unlisten();
			// Release the backend watcher; a leftover one only costs memory.
			void ipcCall(() => commands.unwatchConfigFile(path)).catch(() => {});
		};
	},
	message: (error: unknown) => formatCoreError(error).message,
};
export function isExternalConflict(error: unknown) {
	return errorCode(error) === "ExternalConflict";
}

export type StructuredRequest = {
	path: string;
	expectedSha256: string;
	mcpServers?: import("@/lib/utils/structured").Server[];
	settingsPatch?: Record<string, unknown>;
	settingsRemove?: string[];
	settingsRemovePaths?: string[][];
};
export const structuredConfigs = {
	preview: (request: StructuredRequest, draftContent: string) =>
		ipcCall(() => commands.previewStructuredSave(request, draftContent)),
	save: (request: StructuredRequest, draftContent: string) =>
		ipcCall(() => commands.saveStructuredConfig(request, draftContent)),
};
