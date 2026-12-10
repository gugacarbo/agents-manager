import fs from "node:fs";
import path from "node:path";

const ROOT = process.cwd();

const ALLOWLIST = new Set(["src/components/shell/BrandMark.tsx"]);

const TAILWIND_PALETTE_CLASS_RE =
	/\b(?:bg|text|border|ring|fill|stroke|outline|from|to|via)-(?:slate|gray|zinc|neutral|stone|red|orange|amber|yellow|lime|green|emerald|teal|cyan|sky|blue|indigo|violet|purple|fuchsia|pink|rose)-\d{2,3}\b/g;
const TAILWIND_BLACK_WHITE_CLASS_RE =
	/\b(?:bg|text|border|ring|fill|stroke|outline)-(?:white|black)\b/g;
const HEX_COLOR_RE = /#[0-9a-fA-F]{3,8}\b/g;
const CSS_COLOR_FN_RE = /\b(?:rgb|rgba|hsl|hsla|oklch|oklab|color-mix)\(/g;

const TOKEN_HINT =
	"use semantic design tokens from src/index.css (e.g., bg-card, text-muted-foreground, border-border, text-destructive).";

function toPosix(filePath: string): string {
	return filePath.split(path.sep).join("/");
}

function isTestOrStory(relPath: string): boolean {
	return /\.(?:test|stories)\.[^.]+$/.test(relPath);
}

export function isRawColorsCheckedFile(relPath: string): boolean {
	if (ALLOWLIST.has(relPath)) {
		return false;
	}
	if (!/\.(?:ts|tsx)$/.test(relPath) || isTestOrStory(relPath)) {
		return false;
	}
	if (
		relPath === "src/router.tsx" ||
		relPath.startsWith("src/features/") ||
		relPath.startsWith("src/components/patterns/")
	) {
		return true;
	}
	return /^src\/components\/(?!(?:ui|patterns)\/)[^/]+(?:\/[^/]+)*\.tsx$/.test(
		relPath,
	);
}

function consumeTemplateBody(
	source: string,
	start: number,
	out: string[],
	templateBraceDepths: number[],
): number {
	let i = start;
	while (i < source.length) {
		const c = source[i];
		if (c === "\\" && i + 1 < source.length) {
			out.push(c, source[i + 1]);
			i += 2;
			continue;
		}
		if (c === "$" && source[i + 1] === "{") {
			out.push("${");
			templateBraceDepths.push(1);
			return i + 2;
		}
		out.push(c);
		i++;
		if (c === "`") {
			return i;
		}
	}
	return i;
}

function stripCommentsPreservingLines(source: string): string {
	const out: string[] = [];
	const templateBraceDepths: number[] = [];
	let i = 0;

	while (i < source.length) {
		const ch = source[i];
		const next = source[i + 1];

		if (ch === '"' || ch === "'") {
			out.push(ch);
			i++;
			while (i < source.length) {
				const c = source[i];
				out.push(c);
				if (c === "\\" && i + 1 < source.length) {
					i++;
					out.push(source[i]);
					i++;
					continue;
				}
				i++;
				if (c === ch || c === "\n") {
					break;
				}
			}
			continue;
		}

		if (ch === "`") {
			out.push(ch);
			i++;
			i = consumeTemplateBody(source, i, out, templateBraceDepths);
			continue;
		}

		if (ch === "}" && templateBraceDepths.length > 0) {
			const top = templateBraceDepths[templateBraceDepths.length - 1];
			if (top === 1) {
				templateBraceDepths.pop();
				out.push(ch);
				i++;
				i = consumeTemplateBody(source, i, out, templateBraceDepths);
				continue;
			}
			templateBraceDepths[templateBraceDepths.length - 1] = top - 1;
			out.push(ch);
			i++;
			continue;
		}

		if (ch === "{" && templateBraceDepths.length > 0) {
			templateBraceDepths[templateBraceDepths.length - 1]++;
			out.push(ch);
			i++;
			continue;
		}

		if (ch === "/" && next === "/" && (i === 0 || source[i - 1] !== ":")) {
			i += 2;
			while (i < source.length && source[i] !== "\n") {
				i++;
			}
			continue;
		}

		if (ch === "/" && next === "*") {
			i += 2;
			while (
				i < source.length &&
				!(source[i] === "*" && source[i + 1] === "/")
			) {
				if (source[i] === "\n") {
					out.push("\n");
				}
				i++;
			}
			i = Math.min(source.length, i + 2);
			continue;
		}

		out.push(ch);
		i++;
	}

	return out.join("");
}

function isUrlFragment(line: string, hashIndex: number): boolean {
	const before = line.slice(0, hashIndex);
	if (
		/(?:^|[\s"'`(,=])(?:https?:\/\/|mailto:|\/|\.\.?\/)[^\s"'`<>()]*$/i.test(
			before,
		)
	) {
		return true;
	}
	if (/(?:href|to)\s*=\s*["']$/.test(before)) {
		return true;
	}
	if (hashIndex > 0 && /[A-Za-z0-9_/.?&-]/.test(line[hashIndex - 1])) {
		return true;
	}
	return false;
}

export function findRawColorViolations(
	relPath: string,
	content: string,
): string[] {
	const violations: string[] = [];
	const stripped = stripCommentsPreservingLines(content);
	const lines = stripped.split(/\r?\n/);

	for (let idx = 0; idx < lines.length; idx++) {
		const line = lines[idx];
		const lineNumber = idx + 1;

		for (const match of line.matchAll(TAILWIND_PALETTE_CLASS_RE)) {
			violations.push(
				`${relPath}:${lineNumber}: raw Tailwind color class "${match[0]}" is forbidden; ${TOKEN_HINT}`,
			);
		}

		for (const match of line.matchAll(TAILWIND_BLACK_WHITE_CLASS_RE)) {
			violations.push(
				`${relPath}:${lineNumber}: raw Tailwind color class "${match[0]}" is forbidden; ${TOKEN_HINT}`,
			);
		}

		for (const match of line.matchAll(HEX_COLOR_RE)) {
			if (match.index !== undefined && isUrlFragment(line, match.index)) {
				continue;
			}
			violations.push(
				`${relPath}:${lineNumber}: literal hex color "${match[0]}" is forbidden; ${TOKEN_HINT}`,
			);
		}

		for (const match of line.matchAll(CSS_COLOR_FN_RE)) {
			violations.push(
				`${relPath}:${lineNumber}: CSS color function "${match[0]}...)" is forbidden; ${TOKEN_HINT}`,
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
			if (isRawColorsCheckedFile(relPath)) {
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
	if (
		fs.existsSync(routerPath) &&
		isRawColorsCheckedFile(toPosix(path.relative(ROOT, routerPath)))
	) {
		files.push(routerPath);
	}
	files.sort();

	const violations: string[] = [];
	for (const absPath of files) {
		const relPath = toPosix(path.relative(ROOT, absPath));
		const content = fs.readFileSync(absPath, "utf8");
		violations.push(...findRawColorViolations(relPath, content));
	}

	if (violations.length > 0) {
		for (const violation of violations) {
			console.error(violation);
		}
		process.exit(1);
	}
	console.log(`check-raw-colors: ok (${files.length} files checked)`);
}

if (import.meta.main) {
	main();
}
