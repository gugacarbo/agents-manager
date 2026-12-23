import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { countLines, failIfNoFilesChecked, ROOT, walkFiles } from "./lib";

export const MAX_RUST_FILE_LINES = 600;

/**
 * Ratchet baseline: files that already exceeded the limit when the guard was introduced.
 * Each entry is a ceiling (the file may not grow past it). When a file shrinks, lower its
 * ceiling; when it drops to the limit or below, delete the entry. Never add new entries.
 */
export const RUST_SIZE_BASELINE: Readonly<Record<string, number>> = {
	"crates/core/src/library.rs": 3275,
	"src-tauri/src/tray.rs": 1863,
	"crates/remote/src/remote_config.rs": 1893,
	"src-tauri/src/commands/library.rs": 2568,
	"src-tauri/src/codex_accounts.rs": 1625,
	"src-tauri/src/openrouter_accounts.rs": 1639,
	"src-tauri/src/tray_icon.rs": 1333,
	"src-tauri/src/meta_accounts.rs": 1557,
	"src-tauri/src/platon_accounts.rs": 1190,
	"crates/claude-accounts/src/switcher.rs": 1959,
	"crates/claude-accounts/src/ssh_import.rs": 925,
	"src-tauri/src/tray_accounts.rs": 662,
	"crates/claude-accounts/src/process.rs": 665,
	"src-tauri/src/secret_store.rs": 607,
	"crates/adapters/src/lib.rs": 1272,
	"crates/core/src/domain.rs": 653,
	"crates/core/src/projects.rs": 799,
	"crates/remote/src/ssh.rs": 1025,
	"src-tauri/src/commands/preferences.rs": 637,
	"src-tauri/src/remote_state.rs": 942,
};

export function isRustSizeCheckedFile(relPath: string): boolean {
	if (!relPath.endsWith(".rs")) {
		return false;
	}
	if (relPath.split("/").includes("tests")) {
		return false;
	}
	return relPath.startsWith("crates/") || relPath.startsWith("src-tauri/src/");
}

export function checkRustFileSize(
	relPath: string,
	lines: number,
	baseline: Readonly<Record<string, number>> = RUST_SIZE_BASELINE,
): string | null {
	const ceiling = baseline[relPath];
	if (ceiling === undefined) {
		return lines > MAX_RUST_FILE_LINES
			? `${relPath}: ${lines} lines exceeds the ${MAX_RUST_FILE_LINES}-line limit. Split it into submodules.`
			: null;
	}
	if (lines <= MAX_RUST_FILE_LINES) {
		return `${relPath}: now ${lines} lines (within the ${MAX_RUST_FILE_LINES}-line limit). Remove it from RUST_SIZE_BASELINE.`;
	}
	if (lines > ceiling) {
		return `${relPath}: ${lines} lines exceeds its baseline ceiling of ${ceiling}. Split it instead of growing it.`;
	}
	if (lines < ceiling) {
		return `${relPath}: shrank to ${lines} lines. Lower its RUST_SIZE_BASELINE ceiling from ${ceiling}.`;
	}
	return null;
}

const BASELINE_FILE = "scripts/guards/check-rust-file-size.ts";
const BASE_REF = "origin/main";

/** Extracts the `"path": ceiling` entries from the RUST_SIZE_BASELINE source text. */
export function parseRustSizeBaseline(source: string): Record<string, number> {
	const baseline: Record<string, number> = {};
	for (const [, relPath, ceiling] of source.matchAll(
		/"([^"]+\.rs)":\s*(\d+)/g,
	)) {
		if (relPath !== undefined && ceiling !== undefined) {
			baseline[relPath] = Number(ceiling);
		}
	}
	return baseline;
}

/**
 * Ceilings may only go down relative to the base branch: no new entries and no raised ceilings.
 */
export function checkBaselineNotRaised(
	current: Readonly<Record<string, number>>,
	base: Readonly<Record<string, number>>,
): string[] {
	const violations: string[] = [];
	for (const [relPath, ceiling] of Object.entries(current)) {
		const baseCeiling = base[relPath];
		if (baseCeiling === undefined) {
			violations.push(
				`${relPath}: new RUST_SIZE_BASELINE entry is not allowed. Split the file instead.`,
			);
		} else if (ceiling > baseCeiling) {
			violations.push(
				`${relPath}: ceiling raised from ${baseCeiling} to ${ceiling}. Ceilings may only be lowered.`,
			);
		}
	}
	return violations;
}

/** Reads RUST_SIZE_BASELINE as committed at the merge base with origin/main, or null if unavailable. */
function readBaseBaseline(): Record<string, number> | null {
	try {
		const mergeBase = execFileSync("git", ["merge-base", "HEAD", BASE_REF], {
			cwd: ROOT,
			encoding: "utf8",
			stdio: ["ignore", "pipe", "ignore"],
		}).trim();
		const source = execFileSync(
			"git",
			["show", `${mergeBase}:${BASELINE_FILE}`],
			{
				cwd: ROOT,
				encoding: "utf8",
				stdio: ["ignore", "pipe", "ignore"],
			},
		);
		return parseRustSizeBaseline(source);
	} catch {
		return null;
	}
}

function main(): void {
	const files = [
		...walkFiles(path.join(ROOT, "crates"), isRustSizeCheckedFile),
		...walkFiles(path.join(ROOT, "src-tauri", "src"), isRustSizeCheckedFile),
	];
	failIfNoFilesChecked("check-rust-file-size", files.length);
	const violations: string[] = [];
	const seen = new Set<string>();
	for (const absPath of files) {
		const relPath = path.relative(ROOT, absPath).split(path.sep).join("/");
		seen.add(relPath);
		const violation = checkRustFileSize(
			relPath,
			countLines(fs.readFileSync(absPath, "utf8")),
		);
		if (violation) {
			violations.push(violation);
		}
	}
	for (const relPath of Object.keys(RUST_SIZE_BASELINE)) {
		if (!seen.has(relPath)) {
			violations.push(
				`${relPath}: listed in RUST_SIZE_BASELINE but not found. Remove it.`,
			);
		}
	}
	const base = readBaseBaseline();
	if (base === null) {
		console.warn(
			`check-rust-file-size: notice: ${BASE_REF} merge base unavailable; skipping the no-raise check.`,
		);
	} else {
		violations.push(...checkBaselineNotRaised(RUST_SIZE_BASELINE, base));
	}

	if (violations.length > 0) {
		for (const violation of violations) {
			console.error(violation);
		}
		process.exit(1);
	}
	console.log(`check-rust-file-size: ok (${files.length} files checked)`);
}

if (import.meta.main) {
	main();
}
