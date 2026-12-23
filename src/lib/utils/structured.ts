import { parse } from "smol-toml";
import { stripJsonComments } from "./jsonc";
export type EnvVar = {
	key: string;
	value: string;
	isSecret: boolean;
	isEnvRef: boolean;
};
export type Server = {
	name: string;
	transport: "stdio" | "http";
	command?: string;
	args?: string[];
	url?: string;
	env: EnvVar[];
	enabled: boolean;
};
export function envVar(key: string, value: string): EnvVar {
	return {
		key,
		value,
		isSecret: true,
		isEnvRef: /^\$\{[^}]+\}$/.test(value),
	};
}
function object(value: unknown): Record<string, unknown> {
	return typeof value === "object" && value !== null && !Array.isArray(value)
		? (value as Record<string, unknown>)
		: {};
}
function isRecord(value: unknown): value is Record<string, unknown> {
	return typeof value === "object" && value !== null && !Array.isArray(value);
}

/**
 * Parses a config into the structured model. Values whose types fall outside
 * the model (non-string `args`/`env` entries, non-string `command`/`url`/
 * `env`, non-boolean `enabled`, non-object servers) are collected in
 * `unsupported` instead of being silently dropped: callers must block the
 * Structured mode while `unsupported` is non-empty, otherwise a later save
 * would rewrite those fields from the lossy model and delete data on disk.
 */
export function parseStructured(
	content: string,
	format: "json" | "toml",
	agent?: string,
) {
	// Antigravity ignores `enabled` and only honors `disabled: true`.
	const flag = agent === "antigravity" ? "disabled" : "enabled";
	const root = object(
		format === "json" ? JSON.parse(stripJsonComments(content)) : parse(content),
	);
	const key = format === "json" ? "mcpServers" : "mcp_servers";
	const unsupported: string[] = [];
	const servers = Object.entries(object(root[key])).map(
		([name, raw]): Server => {
			if (!isRecord(raw)) {
				unsupported.push(`${key}.${name}`);
				return {
					name,
					transport: "stdio",
					env: [],
					enabled: true,
				};
			}
			const server = raw;
			if ("command" in server && typeof server.command !== "string") {
				unsupported.push(`${key}.${name}.command`);
			}
			if ("url" in server && typeof server.url !== "string") {
				unsupported.push(`${key}.${name}.url`);
			}
			if (
				"args" in server &&
				(!Array.isArray(server.args) ||
					server.args.some((arg) => typeof arg !== "string"))
			) {
				unsupported.push(`${key}.${name}.args`);
			}
			if ("env" in server && !isRecord(server.env)) {
				unsupported.push(`${key}.${name}.env`);
			}
			if (flag in server && typeof server[flag] !== "boolean") {
				unsupported.push(`${key}.${name}.${flag}`);
			}
			if (
				typeof server.url === "string" &&
				typeof server.command === "string"
			) {
				unsupported.push(`${key}.${name} (both command and url)`);
			}
			const envEntries = isRecord(server.env) ? Object.entries(server.env) : [];
			for (const [envKey, value] of envEntries) {
				if (typeof value !== "string") {
					unsupported.push(`${key}.${name}.env.${envKey}`);
				}
			}
			return {
				name,
				transport: typeof server.url === "string" ? "http" : "stdio",
				command:
					typeof server.command === "string" ? server.command : undefined,
				args: Array.isArray(server.args)
					? server.args.filter((arg): arg is string => typeof arg === "string")
					: undefined,
				url: typeof server.url === "string" ? server.url : undefined,
				env: envEntries
					.filter(([, value]) => typeof value === "string")
					.map(([envKey, value]) => envVar(envKey, value as string)),
				enabled:
					flag === "disabled"
						? server.disabled !== true
						: server.enabled !== false,
			};
		},
	);
	const settings = Object.fromEntries(
		Object.entries(root).filter(([name]) => name !== key),
	);
	return { servers, settings, unsupported };
}

/**
 * Paths present in `before` and dropped from the object in `after`. A settings
 * patch is merged into objects, so it cannot express these removals.
 */
export function removedNestedKeys(
	before: unknown,
	after: unknown,
	path: string[],
): string[][] {
	if (!isRecord(before) || !isRecord(after)) return [];
	return Object.keys(before).flatMap((key) =>
		Object.hasOwn(after, key)
			? removedNestedKeys(before[key], after[key], [...path, key])
			: [[...path, key]],
	);
}
