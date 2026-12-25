import fs from "node:fs";
import path from "node:path";
import {
	failIfNoFilesChecked,
	ROOT,
	stripCommentsPreservingLines,
	toPosix,
	walkFiles,
} from "./lib";

const SRC_DIR = path.join(ROOT, "src");

function collectTsFiles(dir: string): string[] {
	return walkFiles(
		dir,
		(rel) => /\.(?:ts|tsx)$/.test(rel),
		(abs) => abs === path.join(SRC_DIR, "bindings"),
	);
}

type ImportReference = {
	specifier: string;
	line: number;
	isTypeOnly: boolean;
};

function isTypeOnlyClause(clause: string): boolean {
	const trimmed = clause.trim();
	if (/^type(?:\s+|\{)/.test(trimmed)) {
		return true;
	}
	if (trimmed.startsWith("{") && trimmed.endsWith("}")) {
		const inner = trimmed.slice(1, -1).trim();
		if (inner === "") {
			return true;
		}
		return inner
			.split(",")
			.map((part) => part.trim())
			.filter((part) => part.length > 0)
			.every((part) => /^type\s+/.test(part));
	}
	return false;
}

function extractImportSpecifiers(source: string): ImportReference[] {
	const cleaned = stripCommentsPreservingLines(source);
	const results: ImportReference[] = [];
	const fromPattern =
		/\b(?:import|export)\s+((?:type\s+)?(?:\*(?:\s+as\s+\w+)?|\{[^}]*\}|\w+(?:\s*,\s*(?:\{[^}]*\}|\*\s+as\s+\w+))?))\s*\bfrom\s*["']([^"']+)["']/g;
	for (const match of cleaned.matchAll(fromPattern)) {
		const clause = match[1] ?? "";
		const specifier = match[2] ?? "";
		const index = match.index ?? 0;
		const line = cleaned.slice(0, index).split("\n").length;
		results.push({ specifier, line, isTypeOnly: isTypeOnlyClause(clause) });
	}

	const valuePatterns = [
		/\bimport\s*["']([^"']+)["']/g,
		/\b(?:import|require)\s*\(\s*["']([^"']+)["']\s*\)/g,
	];

	for (const pattern of valuePatterns) {
		for (const match of cleaned.matchAll(pattern)) {
			const specifier = match[1] ?? "";
			const index = match.index ?? 0;
			const line = cleaned.slice(0, index).split("\n").length;
			results.push({ specifier, line, isTypeOnly: false });
		}
	}
	return results;
}

/**
 * The tray popover is a separate window entry composed by the app shell.
 * Its deep import in `src/App.tsx` is the closed allowlist exception that
 * lets the bundler code-split the tray out of the main chunk; the barrel
 * re-export would statically pull it back in, so it must not re-export it.
 */
export function isTrayEntryDeepImport(
	specifier: string,
	relPath: string,
): boolean {
	return (
		relPath === "src/App.tsx" &&
		specifier === "@/features/claude-accounts/TrayMenuView"
	);
}

/**
 * Legacy `@tauri-apps/api/window` imports predating the ipc boundary in the
 * app shell / title bar (window frame state only). New window imports must go
 * through `src/lib/ipc/`; these two files are the closed allowlist.
 */
const LEGACY_WINDOW_IMPORT_FILES = new Set([
	"src/App.tsx",
	"src/components/shell/DesktopTitleBar.tsx",
]);

export function isForbiddenTauriImport(
	specifier: string,
	relPath: string,
): boolean {
	const isTauriApiOrPlugin =
		specifier === "@tauri-apps/api" ||
		specifier.startsWith("@tauri-apps/api/") ||
		specifier.startsWith("@tauri-apps/plugin-");
	if (!isTauriApiOrPlugin) {
		return false;
	}
	// Test/story files legitimately use `@tauri-apps/api/mocks`.
	if (/\.(?:test|stories)\.[^.]+$/.test(relPath)) {
		return false;
	}
	if (
		specifier === "@tauri-apps/api/window" &&
		LEGACY_WINDOW_IMPORT_FILES.has(relPath)
	) {
		return false;
	}
	return true;
}

/** The shell and shared layers get feature content composed in by the app. */
export function isForbiddenFeatureImport(
	specifier: string,
	relPath: string,
): boolean {
	if (!/^src\/(?:components|hooks|lib)\//.test(relPath)) return false;
	const resolved = specifier.startsWith(".")
		? path.posix.join(path.posix.dirname(relPath), specifier)
		: specifier.replace(/^@\//, "src/");
	return /^src\/features(?:\/|$)/.test(resolved);
}

function getFeatureName(relPath: string): string | null {
	const match = /^src\/features\/([^/]+)\//.exec(relPath);
	return match?.[1] ?? null;
}

function isIpcRestricted(relPath: string): boolean {
	return !relPath.startsWith("src/lib/ipc/");
}

function isBindingsTauriSpecifier(specifier: string, absPath: string): boolean {
	if (
		specifier === "@/bindings/tauri" ||
		specifier.startsWith("@/bindings/tauri/") ||
		specifier === "@/bindings" ||
		specifier.startsWith("@/bindings/")
	) {
		return true;
	}
	if (specifier.startsWith(".")) {
		const resolved = toPosix(
			path.relative(ROOT, path.resolve(path.dirname(absPath), specifier)),
		);
		return /^src\/bindings(?:\/|$)/.test(resolved);
	}
	return false;
}

function checkFile(absPath: string): string[] {
	const relPath = toPosix(path.relative(ROOT, absPath));
	const ownFeature = getFeatureName(relPath);
	const source = fs.readFileSync(absPath, "utf8");
	const violations: string[] = [];
	const ipcRestricted = isIpcRestricted(relPath);

	for (const { specifier, line, isTypeOnly } of extractImportSpecifiers(
		source,
	)) {
		const aliasMatch = /^@\/features\/([^/]+)\/(.+)$/.exec(specifier);
		if (aliasMatch && !isTrayEntryDeepImport(specifier, relPath)) {
			const targetFeature = aliasMatch[1];
			violations.push(
				`${relPath}:${line}: deep feature import "${specifier}" is forbidden; import from "@/features/${targetFeature}" instead.`,
			);
		}

		if (specifier.startsWith(".")) {
			const resolved = toPosix(
				path.relative(ROOT, path.resolve(path.dirname(absPath), specifier)),
			);
			const targetMatch = /^src\/features\/([^/]+)(?:\/|$)/.exec(resolved);
			if (targetMatch) {
				const targetFeature = targetMatch[1];
				if (ownFeature !== targetFeature) {
					violations.push(
						`${relPath}:${line}: relative cross-feature import "${specifier}" is forbidden; import from "@/features/${targetFeature}" instead.`,
					);
				}
			}
		}

		if (isForbiddenFeatureImport(specifier, relPath)) {
			violations.push(
				`${relPath}:${line}: "${specifier}" imports a feature; compose it at the app level instead.`,
			);
		}

		if (ipcRestricted && isForbiddenTauriImport(specifier, relPath)) {
			violations.push(
				`${relPath}:${line}: direct import of "${specifier}" is forbidden outside src/lib/ipc/; route IPC through src/lib/ipc/.`,
			);
		}

		if (
			ipcRestricted &&
			!isTypeOnly &&
			isBindingsTauriSpecifier(specifier, absPath)
		) {
			violations.push(
				`${relPath}:${line}: non-type import of "${specifier}" is forbidden outside src/lib/ipc/; route IPC through src/lib/ipc/.`,
			);
		}
	}

	return violations;
}

function main(): void {
	const files = collectTsFiles(SRC_DIR);
	failIfNoFilesChecked("check-feature-boundaries", files.length);
	const violations = files.flatMap(checkFile);
	if (violations.length > 0) {
		for (const violation of violations) {
			console.error(violation);
		}
		process.exit(1);
	}
	console.log(`check-feature-boundaries: ok (${files.length} files checked)`);
}

if (import.meta.main) {
	main();
}
