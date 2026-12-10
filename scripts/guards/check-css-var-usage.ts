import fs from "node:fs";
import path from "node:path";

const ROOT = process.cwd();

const ALLOWED_FILES = new Set(["src/components/shell/DesktopTitleBar.tsx"]);

const DIRECT_CSS_VAR_RE = /\bvar\(--[a-zA-Z0-9_-]+\)/;
const TAILWIND_VAR_SHORTHAND_RE = /\b[a-z-]+-\(--[a-zA-Z0-9_-]+\)/;
const INLINE_CSS_PROP_RE = /(?:"--[a-zA-Z0-9_-]+"|'--[a-zA-Z0-9_-]+')\s*:/;

function toPosix(filePath: string): string {
	return filePath.split(path.sep).join("/");
}

function isTestOrStory(relPath: string): boolean {
	return /\.(?:test|stories)\.[^.]+$/.test(relPath);
}

export function isCssVarUsageCheckedFile(relPath: string): boolean {
	if (!/\.(?:ts|tsx)$/.test(relPath) || isTestOrStory(relPath)) {
		return false;
	}
	if (ALLOWED_FILES.has(relPath)) {
		return false;
	}
	if (relPath === "src/router.tsx") {
		return true;
	}
	if (
		relPath.startsWith("src/features/") ||
		relPath.startsWith("src/components/patterns/")
	) {
		return true;
	}
	return /^src\/components\/(?!(?:ui|patterns)\/)[^/]+(?:\/[^/]+)*\.tsx$/.test(
		relPath,
	);
}

export function findCssVarUsageViolations(
	relPath: string,
	content: string,
): string[] {
	if (ALLOWED_FILES.has(relPath)) {
		return [];
	}

	const violations: string[] = [];
	const lines = content.split(/\r?\n/);

	for (let idx = 0; idx < lines.length; idx++) {
		const line = lines[idx];
		if (line.trimStart().startsWith("//")) {
			continue;
		}
		const lineNumber = idx + 1;

		const directVarMatch = DIRECT_CSS_VAR_RE.exec(line);
		if (directVarMatch) {
			violations.push(
				`${relPath}:${lineNumber}: direct CSS variable "${directVarMatch[0]}" is forbidden; use semantic Tailwind classes mapped in @theme inline in src/index.css.`,
			);
		}

		const shorthandMatch = TAILWIND_VAR_SHORTHAND_RE.exec(line);
		if (shorthandMatch) {
			violations.push(
				`${relPath}:${lineNumber}: Tailwind CSS variable shorthand "${shorthandMatch[0]}" is forbidden; use semantic Tailwind classes mapped in @theme inline in src/index.css.`,
			);
		}

		const inlinePropMatch = INLINE_CSS_PROP_RE.exec(line);
		if (inlinePropMatch) {
			const propName = inlinePropMatch[0].replace(/\s*:$/, "");
			violations.push(
				`${relPath}:${lineNumber}: inline CSS custom property assignment ${propName} is forbidden; use semantic Tailwind classes mapped in @theme inline in src/index.css.`,
			);
		}
	}

	return violations;
}

function collectCheckedFiles(dir: string): string[] {
	if (!fs.existsSync(dir)) {
		return [];
	}
	const results: string[] = [];
	for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
		const fullPath = path.join(dir, entry.name);
		if (entry.isDirectory()) {
			results.push(...collectCheckedFiles(fullPath));
		} else if (entry.isFile()) {
			const relPath = toPosix(path.relative(ROOT, fullPath));
			if (isCssVarUsageCheckedFile(relPath)) {
				results.push(fullPath);
			}
		}
	}
	return results.sort();
}

function main(): void {
	const files = [
		...collectCheckedFiles(path.join(ROOT, "src", "features")),
		...collectCheckedFiles(path.join(ROOT, "src", "components")),
	];
	const routerPath = path.join(ROOT, "src", "router.tsx");
	if (fs.existsSync(routerPath) && isCssVarUsageCheckedFile("src/router.tsx")) {
		files.push(routerPath);
	}
	files.sort();

	const violations: string[] = [];
	for (const absPath of files) {
		const relPath = toPosix(path.relative(ROOT, absPath));
		const content = fs.readFileSync(absPath, "utf8");
		violations.push(...findCssVarUsageViolations(relPath, content));
	}

	if (violations.length > 0) {
		for (const violation of violations) {
			console.error(violation);
		}
		process.exit(1);
	}
	console.log(`check-css-var-usage: ok (${files.length} files checked)`);
}

if (import.meta.main) {
	main();
}
