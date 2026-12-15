import fs from "node:fs";
import path from "node:path";
import {
	countLines,
	failIfNoFilesChecked,
	ROOT,
	toPosix,
	walkFiles,
} from "./lib";

export const MAX_COMPONENT_LINES = 250;

function isTestOrStory(relPath: string): boolean {
	return /\.(?:test|stories)\.[^.]+$/.test(relPath);
}

export function isSizeCheckedFile(relPath: string): boolean {
	if (!relPath.endsWith(".tsx") || isTestOrStory(relPath)) {
		return false;
	}
	// Explicit exclusions: src/router.tsx is the composition root (route wiring,
	// not a component) and src/components/ui/ holds generated shadcn primitives.
	if (relPath === "src/router.tsx") {
		return false;
	}
	if (relPath.startsWith("src/components/ui/")) {
		return false;
	}
	return (
		relPath.startsWith("src/components/") || relPath.startsWith("src/features/")
	);
}

export function checkComponentFileSize(
	relPath: string,
	content: string,
): string | null {
	if (!isSizeCheckedFile(relPath)) {
		return null;
	}
	const lines = countLines(content);
	if (lines > MAX_COMPONENT_LINES) {
		return `${relPath}: ${lines} lines exceeds the ${MAX_COMPONENT_LINES}-line limit.`;
	}
	return null;
}

function collectCheckedFiles(dir: string): string[] {
	return walkFiles(dir, isSizeCheckedFile);
}

function main(): void {
	const files = [
		...collectCheckedFiles(path.join(ROOT, "src", "components")),
		...collectCheckedFiles(path.join(ROOT, "src", "features")),
	];
	failIfNoFilesChecked("check-component-size", files.length);
	const violations: string[] = [];
	for (const absPath of files) {
		const relPath = toPosix(path.relative(ROOT, absPath));
		const content = fs.readFileSync(absPath, "utf8");
		const violation = checkComponentFileSize(relPath, content);
		if (violation) {
			violations.push(violation);
		}
	}

	if (violations.length > 0) {
		for (const violation of violations) {
			console.error(violation);
		}
		process.exit(1);
	}
	console.log(`check-component-size: ok (${files.length} files checked)`);
}

if (import.meta.main) {
	main();
}
