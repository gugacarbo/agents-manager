import { stripJsonComments } from "@/lib/utils/jsonc";
import type { Server } from "@/lib/utils/structured";

/**
 * Claude Code ignores `enabled`/`disabled` in its MCP files; a server only
 * stops loading when `deniedMcpServers` in a settings file names it. In a
 * project the app writes to `settings.local.json`: turning a server off is a
 * personal choice, and `settings.json` is usually shared through Git.
 */
export const denyKey = "deniedMcpServers";

export interface McpDenyFile {
	path: string;
	content: string;
	sha256: string;
	denied: unknown[];
}

function deniedName(item: unknown): string | undefined {
	if (typeof item !== "object" || item === null) return undefined;
	const name = (item as Record<string, unknown>).serverName;
	return typeof name === "string" ? name : undefined;
}

/** Undefined when the file has a shape a save could damage. */
export function parseDenyFile(
	path: string,
	content: string,
	sha256: string,
): McpDenyFile | undefined {
	const root: unknown =
		content.trim() === "" ? {} : JSON.parse(stripJsonComments(content));
	if (typeof root !== "object" || root === null || Array.isArray(root)) {
		return undefined;
	}
	const denied = (root as Record<string, unknown>)[denyKey] ?? [];
	return Array.isArray(denied) ? { path, content, sha256, denied } : undefined;
}

export function applyDenied(
	servers: Server[],
	...files: Array<McpDenyFile | undefined>
): Server[] {
	const names = new Set(
		files.flatMap((file) => file?.denied.map(deniedName) ?? []),
	);
	return servers.map((server) => ({
		...server,
		enabled: !names.has(server.name),
	}));
}

/**
 * A project's `settings.json` is only ever released from: names the save turns
 * on leave it, and nothing is added. Null when it stays the same.
 */
export function releasedDenied(
	file: McpDenyFile,
	after: Server[],
): unknown[] | null {
	const on = new Set(
		after.filter((server) => server.enabled).map((server) => server.name),
	);
	const kept = file.denied.filter((item) => !on.has(deniedName(item) ?? ""));
	return kept.length === file.denied.length ? null : kept;
}

/** Deny list after a save, or null when it stays the same. */
export function nextDenied(
	file: McpDenyFile,
	before: Server[],
	after: Server[],
	shared?: McpDenyFile,
): unknown[] | null {
	const off = new Set(
		after.filter((server) => !server.enabled).map((server) => server.name),
	);
	const managed = new Set([...before, ...after].map((server) => server.name));
	// Entries for servers outside this file belong to the user: keep them.
	const kept = file.denied.filter((item) => {
		const name = deniedName(item);
		return name === undefined || !managed.has(name) || off.has(name);
	});
	// What the shared file already denies is not repeated in the local one.
	const listed = new Set([...kept, ...(shared?.denied ?? [])].map(deniedName));
	const added = [...off].filter((name) => !listed.has(name));
	if (added.length === 0 && kept.length === file.denied.length) return null;
	return [...kept, ...added.map((serverName) => ({ serverName }))];
}
