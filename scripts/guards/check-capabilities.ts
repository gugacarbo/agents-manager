import fs from "node:fs";
import path from "node:path";
import { failIfNoFilesChecked, ROOT, toPosix } from "./lib";
import {
	collectTrayBindings,
	parseRegisteredCommands,
	TRAY_UNREACHABLE,
} from "./tray-commands";

/**
 * Allowlist guard for Tauri capabilities: only the granular permissions the
 * app actually uses may be granted, windows must be split per capability
 * file, and no capability may grant plugin bundles or filesystem/shell/etc.
 */
export const CAPABILITY_ALLOWLIST: ReadonlySet<string> = new Set([
	"core:app:allow-version",
	"core:path:allow-resolve-directory",
	"core:resources:allow-close",
	"core:event:allow-listen",
	"core:event:allow-unlisten",
	"core:window:allow-close",
	"core:window:allow-internal-toggle-maximize",
	"core:window:allow-is-fullscreen",
	"core:window:allow-is-maximized",
	"core:window:allow-minimize",
	"core:window:allow-set-fullscreen",
	"core:window:allow-start-dragging",
	"core:window:allow-toggle-maximize",
	"process:allow-restart",
	"dialog:allow-open",
	"updater:allow-check",
	"updater:allow-download-and-install",
]);

type CapabilityFile = {
	identifier?: string;
	windows?: string[];
	webviews?: string[];
	permissions?: string[];
	remote?: unknown;
};

const TRAY_MENU_PLUGIN_PREFIXES = [
	"process:",
	"updater:",
	"autostart:",
	"dialog:",
];

/** The tray popover must never receive plugin permissions or remote origins. */
export function checkCapabilityTrayMenu(
	files: { relPath: string; capability: CapabilityFile }[],
): string[] {
	const violations: string[] = [];
	for (const { relPath, capability } of files) {
		const isTrayMenu =
			capability.identifier === "tray-menu" ||
			(capability.windows ?? []).includes("tray-menu");
		if (!isTrayMenu) continue;
		for (const permission of capability.permissions ?? []) {
			if (
				typeof permission === "string" &&
				TRAY_MENU_PLUGIN_PREFIXES.some((prefix) =>
					permission.startsWith(prefix),
				)
			) {
				violations.push(
					`${relPath}: tray-menu capability must not grant plugin permission "${permission}"; the popover uses no plugins.`,
				);
			}
		}
	}
	return violations;
}

/** App commands are granted one by one as `allow-<command-name>`, without a plugin prefix. */
function commandPermission(command: string): string {
	return `allow-${command.replaceAll("_", "-")}`;
}

function isCommandPermission(permission: string): boolean {
	return permission.startsWith("allow-") && !permission.includes(":");
}

/**
 * The main window must be granted every registered command (Tauri denies the rest), and the tray
 * popover exactly the ones its code calls.
 */
export function checkCommandPermissions(
	window: "main" | "tray-menu",
	granted: readonly string[],
	needed: readonly string[],
): string[] {
	const grantedCommands = new Set(granted.filter(isCommandPermission));
	const neededPermissions = new Set(needed.map(commandPermission));
	const file = `src-tauri/capabilities/${window}.json`;
	return [
		...[...neededPermissions]
			.filter((permission) => !grantedCommands.has(permission))
			.map((permission) => `${file}: missing "${permission}".`),
		...[...grantedCommands]
			.filter((permission) => !neededPermissions.has(permission))
			.map(
				(permission) =>
					`${file}: "${permission}" is not a command this window calls; remove it.`,
			),
	];
}

export function checkCapabilityPermissions(
	relPath: string,
	capability: CapabilityFile,
): string[] {
	const violations: string[] = [];
	if ("remote" in capability && capability.remote !== undefined) {
		violations.push(
			`${relPath}: capability grants a "remote" origin; remote origins are forbidden (local-only app).`,
		);
	}
	for (const permission of capability.permissions ?? []) {
		if (typeof permission !== "string") {
			violations.push(
				`${relPath}: non-string permission ${JSON.stringify(permission)} is forbidden; use granular allowlist entries.`,
			);
			continue;
		}
		if (permission.includes(":default")) {
			violations.push(
				`${relPath}: permission "${permission}" grants a :default bundle; use granular allowlisted permissions instead.`,
			);
			continue;
		}
		if (
			!CAPABILITY_ALLOWLIST.has(permission) &&
			!isCommandPermission(permission)
		) {
			violations.push(
				`${relPath}: permission "${permission}" is not in the capabilities allowlist; add it only with a reviewed use in src/lib/ipc/.`,
			);
		}
	}
	return violations;
}

/** Tauri matches window and webview labels as globs: `*`, `?` and `[...]` are all patterns. */
const GLOB_CHARACTERS = /[*?[\]]/;

export function checkCapabilityWindowSplit(
	files: { relPath: string; capability: CapabilityFile }[],
): string[] {
	const violations: string[] = [];
	const windowOwners = new Map<string, string>();
	for (const { relPath, capability } of files) {
		if (!capability.identifier) {
			violations.push(`${relPath}: capability is missing an identifier.`);
		}
		for (const label of capability.webviews ?? []) {
			if (GLOB_CHARACTERS.test(label)) {
				violations.push(
					`${relPath}: webview pattern "${label}" is forbidden; name each webview explicitly.`,
				);
			}
		}
		for (const windowLabel of capability.windows ?? []) {
			if (GLOB_CHARACTERS.test(windowLabel)) {
				violations.push(
					`${relPath}: window pattern "${windowLabel}" is forbidden; name each window explicitly.`,
				);
			}
			const existing = windowOwners.get(windowLabel);
			if (existing) {
				violations.push(
					`${relPath}: window "${windowLabel}" is already granted by ${existing}; keep one capability per window.`,
				);
			}
			windowOwners.set(windowLabel, relPath);
		}
	}
	return violations;
}

function collectCapabilityFiles(): {
	relPath: string;
	capability: CapabilityFile;
}[] {
	const dir = path.join(ROOT, "src-tauri", "capabilities");
	if (!fs.existsSync(dir)) {
		return [];
	}
	return fs
		.readdirSync(dir)
		.filter((name) => name.endsWith(".json"))
		.sort()
		.map((name) => {
			const absPath = path.join(dir, name);
			return {
				relPath: toPosix(path.relative(ROOT, absPath)),
				capability: JSON.parse(
					fs.readFileSync(absPath, "utf8"),
				) as CapabilityFile,
			};
		});
}

async function commandViolations(
	files: { capability: CapabilityFile }[],
): Promise<string[]> {
	const granted = (identifier: string) =>
		files.find((file) => file.capability.identifier === identifier)?.capability
			.permissions ?? [];
	const registered = parseRegisteredCommands(
		fs.readFileSync(path.join(ROOT, "src", "bindings", "tauri.ts"), "utf8"),
	);
	const tray = (await collectTrayBindings()).flatMap((binding) => {
		const command = registered.get(binding);
		return command && !TRAY_UNREACHABLE.has(command) ? [command] : [];
	});
	return [
		...checkCommandPermissions("main", granted("main"), [
			...registered.values(),
		]),
		...checkCommandPermissions("tray-menu", granted("tray-menu"), tray),
	];
}

async function main(): Promise<void> {
	const files = collectCapabilityFiles();
	failIfNoFilesChecked("check-capabilities", files.length);
	const violations = [
		...files.flatMap((file) =>
			checkCapabilityPermissions(file.relPath, file.capability),
		),
		...checkCapabilityWindowSplit(files),
		...checkCapabilityTrayMenu(files),
		...(await commandViolations(files)),
	];
	if (violations.length > 0) {
		for (const violation of violations) {
			console.error(violation);
		}
		process.exit(1);
	}
	console.log(`check-capabilities: ok (${files.length} files checked)`);
}

if (import.meta.main) {
	await main();
}
