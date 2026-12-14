import fs from "node:fs";
import path from "node:path";
import { failIfNoFilesChecked, ROOT, toPosix, walkFiles } from "./lib";

const INLINE_STYLE_RE = /\bstyle=\{\{/;
const ARBITRARY_TAILWIND_RE =
	/\b(?:bg|text|border|w|h|min-w|min-h|max-w|max-h|p|px|py|pt|pb|pl|pr|m|mx|my|gap|rounded|size|space-x|space-y|shadow|ring|leading|tracking|z|fill|stroke)-\[[^\]]+\]/;
const RAW_BUTTON_RE = /<button\b/;

function isTestOrStory(relPath: string): boolean {
	return /\.(?:test|stories)\.[^.]+$/.test(relPath);
}

export function isStyleDriftCheckedFile(relPath: string): boolean {
	if (!/\.(?:ts|tsx)$/.test(relPath)) {
		return false;
	}
	if (relPath === "src/router.tsx" || relPath.startsWith("src/features/")) {
		return true;
	}
	if (isTestOrStory(relPath)) {
		return false;
	}
	if (relPath.startsWith("src/components/patterns/")) {
		return true;
	}
	return /^src\/components\/(?!(?:ui|patterns)\/)[^/]+(?:\/[^/]+)*\.tsx$/.test(
		relPath,
	);
}

export function findStyleDriftViolations(
	relPath: string,
	content: string,
): string[] {
	const violations: string[] = [];
	const lines = content.split(/\r?\n/);

	for (let idx = 0; idx < lines.length; idx++) {
		const line = lines[idx] ?? "";
		const lineNumber = idx + 1;

		if (INLINE_STYLE_RE.test(line)) {
			violations.push(
				`${relPath}:${lineNumber}: inline style={{...}} is forbidden; use semantic Tailwind classes.`,
			);
		}

		const arbitraryMatch = ARBITRARY_TAILWIND_RE.exec(line);
		if (arbitraryMatch) {
			violations.push(
				`${relPath}:${lineNumber}: arbitrary Tailwind class "${arbitraryMatch[0]}" is forbidden; use design system tokens or scale classes.`,
			);
		}

		if (RAW_BUTTON_RE.test(line)) {
			violations.push(
				`${relPath}:${lineNumber}: raw <button> element is forbidden; use Button from "@/components/ui/button".`,
			);
		}
	}

	return violations;
}

function collectCheckedFiles(dir: string): string[] {
	return walkFiles(dir, isStyleDriftCheckedFile);
}

function main(): void {
	const files = [
		...collectCheckedFiles(path.join(ROOT, "src", "features")),
		...collectCheckedFiles(path.join(ROOT, "src", "components")),
	];
	const routerPath = path.join(ROOT, "src", "router.tsx");
	if (fs.existsSync(routerPath)) {
		files.push(routerPath);
	}

	failIfNoFilesChecked("check-style-drift", files.length);
	const violations: string[] = [];
	for (const absPath of files) {
		const relPath = toPosix(path.relative(ROOT, absPath));
		const content = fs.readFileSync(absPath, "utf8");
		violations.push(...findStyleDriftViolations(relPath, content));
	}

	if (violations.length > 0) {
		for (const violation of violations) {
			console.error(violation);
		}
		process.exit(1);
	}
	console.log(`check-style-drift: ok (${files.length} files checked)`);
}

if (import.meta.main) {
	main();
}
