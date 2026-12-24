import { parse } from "smol-toml";
import { isTauriRuntime } from "@/lib/ipc/agents";
import { library } from "@/lib/ipc/library";
import { stripJsonComments } from "@/lib/utils/jsonc";
import { parseStructured, type Server } from "@/lib/utils/structured";
import type { McpDestination } from "./mcp-data";
import { isDevPreviewEnabled, previewLibrary } from "./mcp-preview";

/** A server kept by the app, whether or not any agent file has it. */
export interface McpLibraryServer {
	itemId: string;
	server: Server;
	/** Original entry, including fields the form does not model. */
	raw: Record<string, unknown>;
}

export const mcpLibraryQueryKey = ["mcps", "library"] as const;

function record(value: unknown): Record<string, unknown> {
	return typeof value === "object" && value !== null && !Array.isArray(value)
		? (value as Record<string, unknown>)
		: {};
}

function parseLibraryServer(
	itemId: string,
	content: string,
): McpLibraryServer | null {
	try {
		const parsed = parseStructured(content, "json");
		const server = parsed.servers[0];
		// Whole-file items hold several servers; they stay in the Library screen.
		if (!server || parsed.servers.length > 1 || parsed.unsupported.length > 0) {
			return null;
		}
		const raw = record(record(JSON.parse(content)).mcpServers);
		return {
			itemId,
			server: { ...server, enabled: false },
			raw: record(raw[server.name]),
		};
	} catch {
		return null;
	}
}

export async function loadMcpLibrary(): Promise<McpLibraryServer[]> {
	if (!isTauriRuntime()) return isDevPreviewEnabled() ? previewLibrary() : [];
	const items = (await library.list()).filter(
		(item) => item.category === "mcps" && !item.sourceMissing,
	);
	const servers = await Promise.all(
		items.map(async (item) =>
			parseLibraryServer(item.id, (await library.read(item.id)).content),
		),
	);
	return servers.filter((server) => server !== null);
}

/** The entry as the agent file has it, so no extra field is lost. */
export function rawServer(
	destination: McpDestination | undefined,
	name: string | undefined,
): Record<string, unknown> {
	if (!destination || !name || destination.content.trim() === "") return {};
	const root = record(
		destination.format === "json"
			? JSON.parse(stripJsonComments(destination.content))
			: parse(destination.content),
	);
	return record(record(root.mcpServers ?? root.mcp_servers)[name]);
}

function libraryContent(server: Server, raw: Record<string, unknown>): string {
	const {
		// On/off is not part of the definition.
		enabled: _enabled,
		disabled: _disabled,
		command: _command,
		args: _args,
		url: _url,
		env: _env,
		...extra
	} = raw;
	const definition =
		server.transport === "http"
			? { url: server.url }
			: { command: server.command, args: server.args ?? [] };
	const env = Object.fromEntries(
		server.env.map((variable) => [variable.key, variable.value]),
	);
	const entry =
		server.transport === "http" && server.env.length === 0
			? { ...extra, ...definition }
			: { ...extra, ...definition, env };
	return JSON.stringify({ mcpServers: { [server.name]: entry } }, null, 2);
}

/**
 * Literal values are already in the agent files of this machine, so a local
 * library takes them as they are. An SSH library would send them elsewhere:
 * there the backend's refusal stands.
 */
export async function saveToLibrary(
	server: Server,
	raw: Record<string, unknown>,
	itemId: string | undefined,
): Promise<void> {
	const { kind } = await library.getSource();
	await library.save({
		itemId,
		category: "mcps",
		name: server.name,
		content: libraryContent(server, raw),
		confirmLiteralSecrets: kind === "local",
	});
}
