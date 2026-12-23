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
	"crates/core/src/projects.rs": 799,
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

/**
 * No-raise check against the base baseline. When the base cannot be read, CI fails (a shallow
 * checkout would otherwise let the ratchet pass silently); elsewhere the caller only warns.
 */
export function baselineNoRaiseViolations(
	current: Readonly<Record<string, number>>,
	base: Readonly<Record<string, number>> | null,
	ci: boolean,
): string[] {
	if (base === null) {
		return ci
			? [
					`${BASE_REF} merge base unavailable in CI, so the no-raise check cannot run. Check out with fetch-depth: 0.`,
				]
			: [];
	}
	return checkBaselineNotRaised(current, base);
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
	const ci = process.env.CI === "true";
	if (base === null && !ci) {
		console.warn(
			`check-rust-file-size: notice: ${BASE_REF} merge base unavailable; skipping the no-raise check.`,
		);
	}
	violations.push(...baselineNoRaiseViolations(RUST_SIZE_BASELINE, base, ci));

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
