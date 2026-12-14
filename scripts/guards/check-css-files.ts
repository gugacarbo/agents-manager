import fs from "node:fs";
import path from "node:path";
import { failIfNoFilesChecked, ROOT, toPosix, walkFiles } from "./lib";

const SRC_DIR = path.join(ROOT, "src");

const CSS_EXT_RE = /\.(?:css|scss|sass|less)$/i;
const TEST_OR_STORY_RE = /\.(?:test|stories)\.[^.]+$/;
const INLINE_STYLE_TAG_RE = /<style\b/;

export function isAllowedCssFile(relPath: string): boolean {
	const normalized = toPosix(relPath).replaceAll("\\", "/");
	return normalized === "src/index.css";
}

function isCheckedTsxFile(relPath: string): boolean {
	if (!relPath.endsWith(".tsx") || TEST_OR_STORY_RE.test(relPath)) {
		return false;
	}
	return (
		relPath.startsWith("src/") && !relPath.startsWith("src/components/ui/")
	);
}

export function findInlineStyleTagViolations(
	relPath: string,
	content: string,
): string[] {
	const violations: string[] = [];
	const lines = content.split(/\r?\n/);

	for (let idx = 0; idx < lines.length; idx++) {
		const line = lines[idx] ?? "";
		const lineNumber = idx + 1;

		if (INLINE_STYLE_TAG_RE.test(line)) {
			violations.push(
				`${relPath}:${lineNumber}: inline <style> tag is forbidden; use semantic Tailwind classes instead of inline <style> tags.`,
			);
		}
	}

	return violations;
}

function collectFiles(dir: string): string[] {
	return walkFiles(
		dir,
		undefined,
		(abs) => abs === path.join(SRC_DIR, "bindings"),
	);
}

function main(): void {
	const files = collectFiles(SRC_DIR);
	failIfNoFilesChecked("check-css-files", files.length);
	const violations: string[] = [];
	let checkedCount = 0;

	for (const absPath of files) {
		const relPath = toPosix(path.relative(ROOT, absPath));

		if (CSS_EXT_RE.test(relPath)) {
			checkedCount++;
			if (!isAllowedCssFile(relPath)) {
				violations.push(
					`${relPath}: extra CSS stylesheet is forbidden; all design tokens and base styles belong in src/index.css.`,
				);
			}
			continue;
		}

		if (isCheckedTsxFile(relPath)) {
			checkedCount++;
			const content = fs.readFileSync(absPath, "utf8");
			violations.push(...findInlineStyleTagViolations(relPath, content));
		}
	}

	if (violations.length > 0) {
		for (const violation of violations) {
			console.error(violation);
		}
		process.exit(1);
	}
	console.log(`check-css-files: ok (${checkedCount} files checked)`);
}

if (import.meta.main) {
	main();
}
