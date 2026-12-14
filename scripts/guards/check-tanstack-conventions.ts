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

const DEPRECATED_QUERY_APIS = [
	"ensureQueryData",
	"fetchQuery",
	"prefetchQuery",
	"ensureInfiniteQueryData",
	"fetchInfiniteQuery",
	"prefetchInfiniteQuery",
];
const DEPRECATED_QUERY_RE = new RegExp(
	`\\b(?:${DEPRECATED_QUERY_APIS.join("|")})\\b`,
);
const TABLE_FEATURES_CALL_RE = /\btableFeatures\s*\(/;
const TOP_LEVEL_TABLE_FEATURES_RE =
	/^(?:export\s+)?const\s+\w+\s*=\s*tableFeatures\s*\(/;

function collectTsFiles(dir: string): string[] {
	return walkFiles(
		dir,
		(rel) => /\.(?:ts|tsx)$/.test(rel),
		(abs) => abs === path.join(SRC_DIR, "bindings"),
	);
}

export function checkTanstackContent(relPath: string, raw: string): string[] {
	const source = stripCommentsPreservingLines(raw);
	const lines = source.split(/\r?\n/);
	const violations: string[] = [];

	for (let idx = 0; idx < lines.length; idx++) {
		const line = lines[idx] ?? "";
		const lineNumber = idx + 1;

		const queryMatch = DEPRECATED_QUERY_RE.exec(line);
		if (queryMatch) {
			violations.push(
				`${relPath}:${lineNumber}: deprecated TanStack Query API "${queryMatch[0]}" is forbidden.`,
			);
		}

		if (
			TABLE_FEATURES_CALL_RE.test(line) &&
			!TOP_LEVEL_TABLE_FEATURES_RE.test(line)
		) {
			violations.push(
				`${relPath}:${lineNumber}: tableFeatures(...) must be declared at module top level ("const ... = tableFeatures(" without indentation).`,
			);
		}
	}

	return violations;
}

function checkFile(absPath: string): string[] {
	return checkTanstackContent(
		toPosix(path.relative(ROOT, absPath)),
		fs.readFileSync(absPath, "utf8"),
	);
}

function main(): void {
	const files = collectTsFiles(SRC_DIR);
	failIfNoFilesChecked("check-tanstack-conventions", files.length);
	const violations = files.flatMap(checkFile);
	if (violations.length > 0) {
		for (const violation of violations) {
			console.error(violation);
		}
		process.exit(1);
	}
	console.log(`check-tanstack-conventions: ok (${files.length} files checked)`);
}

if (import.meta.main) {
	main();
}
