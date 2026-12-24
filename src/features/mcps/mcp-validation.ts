import type { TFunction } from "i18next";
import type { Server } from "@/lib/utils/structured";
import type { McpDestination } from "./mcp-data";

export interface ServerFieldErrors {
	name?: string;
	command?: string;
	url?: string;
	args?: string;
	env?: string;
}

export function cloneServer(server: Server): Server {
	return {
		...server,
		args: server.args ? [...server.args] : undefined,
		env: server.env.map((variable) => ({ ...variable })),
	};
}

export function emptyServer(): Server {
	return {
		name: "",
		transport: "stdio",
		command: "",
		args: [],
		env: [],
		enabled: true,
	};
}

function normalizeServer(server: Server): Server {
	return {
		name: server.name.trim(),
		transport: server.transport,
		command:
			server.transport === "stdio" ? (server.command ?? "").trim() : undefined,
		args: server.transport === "stdio" ? [...(server.args ?? [])] : undefined,
		url: server.transport === "http" ? (server.url ?? "").trim() : undefined,
		env: server.env.map((variable) => {
			const value = variable.value;
			return {
				key: variable.key.trim(),
				value,
				isSecret: variable.isSecret,
				isEnvRef: /^\$\{[^}]+\}$/.test(value),
			};
		}),
		enabled: server.enabled,
	};
}

function serverSignature(server: Server): string {
	const normalized = normalizeServer(server);
	return JSON.stringify({
		name: normalized.name,
		transport: normalized.transport,
		command: normalized.command ?? null,
		args: normalized.args ?? null,
		url: normalized.url ?? null,
		env: normalized.env.map((variable) => [variable.key, variable.value]),
		enabled: normalized.enabled,
	});
}

/** Signature that ignores the order a file happens to keep variables in. */
export function unorderedSignature(server: Server): string {
	const env = [...server.env].sort((x, y) => (x.key < y.key ? -1 : 1));
	return serverSignature({ ...server, env });
}

/** Same definition, ignoring variable order and the on/off state. */
export function sameDefinition(a: Server, b: Server): boolean {
	return (
		unorderedSignature({ ...a, enabled: true }) ===
		unorderedSignature({ ...b, enabled: true })
	);
}

export function validateServer(
	server: Server,
	options: { existingNames: Iterable<string>; originalName?: string },
	t: TFunction,
): { errors: ServerFieldErrors; server: Server } {
	const normalized = normalizeServer(server);
	const errors: ServerFieldErrors = {};
	if (!normalized.name) {
		errors.name = t("mcps.nameinvalid");
	} else if (
		[...options.existingNames].some(
			(name) => name === normalized.name && name !== options.originalName,
		)
	) {
		errors.name = t("mcps.nameduplicate");
	}
	if (normalized.transport === "stdio") {
		if (!normalized.command) {
			errors.command = t("mcps.commandinvalid");
		}
		if ((normalized.args ?? []).some((arg) => arg.trim() === "")) {
			errors.args = t("mcps.argsinvalid");
		}
	} else if (!normalized.url) {
		errors.url = t("mcps.urlinvalid");
	}
	const keys = normalized.env.map((variable) => variable.key);
	if (keys.some((key) => !key)) {
		errors.env = t("mcps.envkeyempty");
	} else if (new Set(keys).size !== keys.length) {
		errors.env = t("mcps.envkeyduplicate");
	}
	return { errors, server: normalized };
}

export function hasErrors(errors: ServerFieldErrors): boolean {
	return Object.values(errors).some((message) => Boolean(message));
}

export function isDestinationEditable(destination: McpDestination): boolean {
	return !destination.error && destination.unsupported.length === 0;
}

export function supportsNativeDisable(destination: McpDestination): boolean {
	return destination.agent !== "claude-code" || Boolean(destination.denyFile);
}

export type WriteStatus =
	| "present"
	| "absent"
	| "replace"
	| "add"
	| "enable"
	| "disable"
	| "remove"
	| "blocked";

export function changesFile(status: WriteStatus): boolean {
	return status !== "present" && status !== "absent" && status !== "blocked";
}

/** What a global save of `draft` does to one destination file. */
export function writeStatus(
	destination: McpDestination,
	draft: Server,
	originalName: string | undefined,
	preserveNative = false,
): WriteStatus {
	if (!isDestinationEditable(destination)) return "blocked";
	const name = originalName ?? draft.name.trim();
	const current = destination.servers.find((server) => server.name === name);
	if (!current) return draft.enabled ? "add" : "absent";
	if (preserveNative && !sameDefinition(current, draft)) return "replace";
	// Turning a server off takes it out of the file. One already disabled there
	// by hand or by another tool stays as it is until it is turned on.
	if (current.enabled && !draft.enabled)
		return preserveNative && supportsNativeDisable(destination)
			? "disable"
			: "remove";
	if (!sameDefinition(current, draft)) return "replace";
	return current.enabled === draft.enabled ? "present" : "enable";
}

/** Collapses the home directory so paths stay scannable. */
export function shortPath(path: string): string {
	return path.replace(/^\/(?:home|Users)\/[^/]+(?=\/)/, "~");
}

export function destinationLabel(
	destination: McpDestination,
	t: TFunction,
): string {
	if (destination.scope === "project" && destination.projectName) {
		return t("mcps.projectdestination", {
			agent: destination.agentName,
			project: destination.projectName,
		});
	}
	return t("mcps.globaldestination", { agent: destination.agentName });
}

/** Label that omits what the active scope tab already says. */
export function scopedDestinationLabel(
	destination: McpDestination,
	scope: "global" | "agent",
	t: TFunction,
): string {
	if (scope === "global") return destination.agentName;
	return destination.projectName ?? t("mcps.scopeglobal");
}

export function upsertServer(
	existing: Server[],
	originalName: string | undefined,
	next: Server,
): Server[] {
	const retained =
		originalName && originalName !== next.name
			? existing.filter((server) => server.name !== originalName)
			: existing;
	const index = retained.findIndex((server) => server.name === next.name);
	if (index === -1) {
		return [...retained, next];
	}
	return retained.map((server, i) => (i === index ? next : server));
}

export function removeServer(existing: Server[], name: string): Server[] {
	return existing.filter((server) => server.name !== name);
}

/** On where the server is active; a new server starts on everywhere. */
export function initialEnabled(
	destinations: McpDestination[],
	name: string | undefined,
): Record<string, boolean> {
	return Object.fromEntries(
		destinations.map((destination) => [
			destination.id,
			name === undefined ||
				destination.servers.some((item) => item.name === name && item.enabled),
		]),
	);
}

/** Codex rejects `env` on HTTP servers: hide when Codex-only, warn when mixed. */
export function codexHttpEnvMode(
	targets: Array<{ enabled: boolean; destination: { agent: string } }>,
): "none" | "hide" | "warn" {
	const active = targets.filter((target) => target.enabled);
	if (!active.some((target) => target.destination.agent === "codex")) {
		return "none";
	}
	return active.every((target) => target.destination.agent === "codex")
		? "hide"
		: "warn";
}
