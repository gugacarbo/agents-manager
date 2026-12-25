import path from "node:path";
import { ROOT } from "./lib";

/** The part of Bun's bundler used here; the repo does not install Bun's type definitions. */
declare const Bun: {
	build(options: {
		entrypoints: string[];
		target: "browser";
		plugins: {
			name: string;
			setup(build: {
				onResolve(
					filter: { filter: RegExp },
					handler: () => { path: string; namespace: string },
				): void;
				onLoad(
					filter: { filter: RegExp; namespace?: string },
					handler: () => { contents: string; loader: "js" },
				): void;
			}): void;
		}[];
	}): Promise<{
		success: boolean;
		logs: unknown[];
		outputs: { text(): Promise<string> }[];
	}>;
};

/**
 * Commands the tray window's code references but the popover offers no control for (or only the
 * main window ever triggers), so it is not granted them.
 */
export const TRAY_UNREACHABLE: ReadonlySet<string> = new Set([
	// The preferences module is bundled, but its only writers (tray settings and the
	// quota-interval setting) live in main-window settings; the popover reads only.
	"set_app_preferences",
	"add_claude_desktop_account",
	"remove_claude_desktop_account",
	"import_claude_desktop_chats",
	"set_claude_ssh_import",
	"report_smoke_ready",
]);

/** Maps binding names (`listAgents`) to registered command names (`list_agents`). */
export function parseRegisteredCommands(bindings: string): Map<string, string> {
	const commands = new Map<string, string>();
	const entry = /^\t(\w+): \([^\n]*?__TAURI_INVOKE(?:<[^\n]*?>)?\("(\w+)"/gm;
	for (const [, binding, command] of bindings.matchAll(entry)) {
		if (binding !== undefined && command !== undefined) {
			commands.set(binding, command);
		}
	}
	return commands;
}

/**
 * Binding names the tray window's code calls: `src/main.tsx` bundled with tree shaking and the
 * main window's router stubbed out, which leaves what the popover can reach.
 */
export async function collectTrayBindings(): Promise<string[]> {
	const output = await Bun.build({
		entrypoints: [path.join(ROOT, "src", "main.tsx")],
		target: "browser",
		plugins: [
			{
				name: "tray-window-only",
				setup(build) {
					build.onResolve({ filter: /^\.\/router$/ }, () => ({
						path: "router",
						namespace: "stub",
					}));
					build.onLoad({ filter: /.*/, namespace: "stub" }, () => ({
						contents: "export const createAppRouter = () => null;",
						loader: "js",
					}));
					build.onLoad({ filter: /\.css$/ }, () => ({
						contents: "",
						loader: "js",
					}));
				},
			},
		],
	});
	if (!output.success) {
		throw new AggregateError(output.logs, "tray window bundle failed");
	}
	const code = await output.outputs[0]?.text();
	return [
		...new Set(
			[...(code ?? "").matchAll(/\bcommands\d*\.(\w+)/g)].map(
				(match) => match[1] as string,
			),
		),
	];
}
