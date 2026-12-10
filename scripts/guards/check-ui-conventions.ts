import fs from "node:fs";
import path from "node:path";

export const MAX_PAGE_SHELL_DESCRIPTION_LENGTH = 110;

const ROOT = process.cwd();

const PAGE_SHELL_MAX_WIDTH_RE = /\bmax-w-[^\s"'`}]+/;
const BUTTON_HEIGHT_OVERRIDE_RE = /\bh-(?:10|11|12)\b/;
const ATTR_NAME_RE = /^[A-Za-z_][\w-]*/;

interface JsxAttribute {
	name: string;
	kind: "boolean" | "string" | "expression";
	value: string;
	offset: number;
}

interface JsxOpeningTag {
	start: number;
	end: number;
	attributes: JsxAttribute[];
}

function toPosix(filePath: string): string {
	return filePath.split(path.sep).join("/");
}

function isTestOrStory(relPath: string): boolean {
	return /\.(?:test|stories)\.[^.]+$/.test(relPath);
}

export function isUiConventionsCheckedFile(relPath: string): boolean {
	if (!relPath.endsWith(".tsx") || isTestOrStory(relPath)) {
		return false;
	}
	return relPath.startsWith("src/features/");
}

function lineNumberAt(content: string, offset: number): number {
	let line = 1;
	for (let i = 0; i < offset && i < content.length; i++) {
		if (content.charCodeAt(i) === 10) {
			line++;
		}
	}
	return line;
}

function skipWhitespaceAndComments(source: string, index: number): number {
	let i = index;
	while (i < source.length) {
		const ch = source[i];
		if (ch === " " || ch === "\t" || ch === "\r" || ch === "\n") {
			i++;
			continue;
		}
		if (ch === "/" && source[i + 1] === "/") {
			i += 2;
			while (i < source.length && source[i] !== "\n") {
				i++;
			}
			continue;
		}
		if (ch === "/" && source[i + 1] === "*") {
			i += 2;
			while (
				i < source.length &&
				!(source[i] === "*" && source[i + 1] === "/")
			) {
				i++;
			}
			i = Math.min(source.length, i + 2);
			continue;
		}
		break;
	}
	return i;
}

function skipJsStringLiteral(source: string, start: number): number {
	const quote = source[start];
	let i = start + 1;
	while (i < source.length) {
		const ch = source[i];
		if (ch === "\\") {
			i += 2;
			continue;
		}
		if (quote === "`" && ch === "$" && source[i + 1] === "{") {
			i = skipBalancedBraces(source, i + 1);
			continue;
		}
		if (ch === quote) {
			return i + 1;
		}
		i++;
	}
	return source.length;
}

function skipBalancedBraces(source: string, openBraceIndex: number): number {
	let i = openBraceIndex + 1;
	let depth = 1;
	while (i < source.length && depth > 0) {
		const ch = source[i];
		if (ch === '"' || ch === "'" || ch === "`") {
			i = skipJsStringLiteral(source, i);
			continue;
		}
		if (ch === "/" && source[i + 1] === "/") {
			i += 2;
			while (i < source.length && source[i] !== "\n") {
				i++;
			}
			continue;
		}
		if (ch === "/" && source[i + 1] === "*") {
			i += 2;
			while (
				i < source.length &&
				!(source[i] === "*" && source[i + 1] === "/")
			) {
				i++;
			}
			i = Math.min(source.length, i + 2);
			continue;
		}
		if (ch === "{") {
			depth++;
		} else if (ch === "}") {
			depth--;
		}
		i++;
	}
	return i;
}

function parseJsxOpeningTag(
	source: string,
	tagStart: number,
	tagName: string,
): JsxOpeningTag | null {
	let i = tagStart + 1 + tagName.length;
	const attributes: JsxAttribute[] = [];

	while (i < source.length) {
		i = skipWhitespaceAndComments(source, i);
		if (i >= source.length) {
			return null;
		}
		if (source[i] === ">") {
			return { start: tagStart, end: i + 1, attributes };
		}
		if (source[i] === "/" && source[i + 1] === ">") {
			return { start: tagStart, end: i + 2, attributes };
		}
		if (source[i] === "{") {
			i = skipBalancedBraces(source, i);
			continue;
		}

		const nameMatch = ATTR_NAME_RE.exec(source.slice(i));
		if (!nameMatch) {
			i++;
			continue;
		}

		const attrStart = i;
		const name = nameMatch[0];
		i += name.length;
		i = skipWhitespaceAndComments(source, i);

		if (source[i] !== "=") {
			attributes.push({ name, kind: "boolean", value: "", offset: attrStart });
			continue;
		}

		i = skipWhitespaceAndComments(source, i + 1);
		const ch = source[i];
		if (ch === '"' || ch === "'") {
			const valueStart = i + 1;
			i++;
			while (i < source.length && source[i] !== ch) {
				i++;
			}
			const value = source.slice(valueStart, i);
			if (i < source.length) {
				i++;
			}
			attributes.push({ name, kind: "string", value, offset: attrStart });
		} else if (ch === "{") {
			const exprStart = i + 1;
			const exprEnd = skipBalancedBraces(source, i);
			const value = source.slice(exprStart, Math.max(exprStart, exprEnd - 1));
			i = exprEnd;
			attributes.push({ name, kind: "expression", value, offset: attrStart });
		} else {
			while (i < source.length && !/[\s/>]/.test(source[i])) {
				i++;
			}
		}
	}

	return null;
}

function findJsxOpeningTags(source: string, tagName: string): JsxOpeningTag[] {
	const tags: JsxOpeningTag[] = [];
	const needle = `<${tagName}`;
	let i = 0;

	while (i < source.length) {
		if (source[i] === "/" && source[i + 1] === "*") {
			i += 2;
			while (
				i < source.length &&
				!(source[i] === "*" && source[i + 1] === "/")
			) {
				i++;
			}
			i = Math.min(source.length, i + 2);
			continue;
		}
		if (
			source[i] === "/" &&
			source[i + 1] === "/" &&
			(i === 0 || /[\s;(]/.test(source[i - 1]))
		) {
			i += 2;
			while (i < source.length && source[i] !== "\n") {
				i++;
			}
			continue;
		}

		if (source.startsWith(needle, i)) {
			const nextChar = source[i + needle.length];
			if (
				nextChar === undefined ||
				nextChar === ">" ||
				nextChar === "/" ||
				/\s/.test(nextChar)
			) {
				const tag = parseJsxOpeningTag(source, i, tagName);
				if (tag) {
					tags.push(tag);
					i = tag.start + needle.length;
					continue;
				}
			}
		}
		i++;
	}

	return tags;
}

function extractStaticStringLiteral(attr: JsxAttribute): string | null {
	if (attr.kind === "string") {
		return attr.value;
	}
	if (attr.kind !== "expression") {
		return null;
	}
	const trimmed = attr.value.trim();
	if (trimmed.length < 2) {
		return null;
	}
	const quote = trimmed[0];
	if (quote !== '"' && quote !== "'" && quote !== "`") {
		return null;
	}
	if (quote === "`" && trimmed.includes("${")) {
		return null;
	}
	const end = skipJsStringLiteral(trimmed, 0);
	if (end !== trimmed.length) {
		return null;
	}
	return trimmed.slice(1, -1);
}

export function findUiConventionViolations(
	relPath: string,
	content: string,
): string[] {
	const pageShellTags = findJsxOpeningTags(content, "PageShell");
	if (pageShellTags.length === 0) {
		if (path.posix.basename(relPath).endsWith("Page.tsx")) {
			return [
				`${relPath}:1: *Page.tsx components must wrap their page layout with <PageShell> from "@/components/patterns".`,
			];
		}
		return [];
	}

	const violations: string[] = [];

	for (const tag of pageShellTags) {
		for (const attr of tag.attributes) {
			if (attr.name === "description") {
				const staticDescription = extractStaticStringLiteral(attr);
				if (staticDescription !== null) {
					const normalized = staticDescription.replace(/\s+/g, " ").trim();
					if (normalized.length > MAX_PAGE_SHELL_DESCRIPTION_LENGTH) {
						const lineNumber = lineNumberAt(content, attr.offset);
						violations.push(
							`${relPath}:${lineNumber}: <PageShell> description is ${normalized.length} chars, exceeding the Copy Budget limit of ${MAX_PAGE_SHELL_DESCRIPTION_LENGTH}; move technical details to a Tooltip, contextual Alert, or confirmation dialog.`,
						);
					}
				}
			}

			if (attr.name === "className") {
				const maxWidthMatch = PAGE_SHELL_MAX_WIDTH_RE.exec(attr.value);
				if (maxWidthMatch) {
					const lineNumber = lineNumberAt(content, attr.offset);
					violations.push(
						`${relPath}:${lineNumber}: <PageShell> className must not pass "${maxWidthMatch[0]}"; use the width="narrow" | "standard" | "wide" prop instead.`,
					);
				}
			}
		}
	}

	const buttonTags = findJsxOpeningTags(content, "Button");
	for (const tag of buttonTags) {
		for (const attr of tag.attributes) {
			if (attr.name !== "className") {
				continue;
			}
			const heightMatch = BUTTON_HEIGHT_OVERRIDE_RE.exec(attr.value);
			if (heightMatch) {
				const lineNumber = lineNumberAt(content, attr.offset);
				violations.push(
					`${relPath}:${lineNumber}: <Button> className must not pass ad-hoc height override "${heightMatch[0]}" on PageShell pages; use the standard Button size variants instead.`,
				);
			}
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
			if (isUiConventionsCheckedFile(relPath)) {
				results.push(fullPath);
			}
		}
	}
	return results.sort();
}

function main(): void {
	const files = collectCheckedFiles(path.join(ROOT, "src", "features"));
	const violations: string[] = [];

	for (const absPath of files) {
		const relPath = toPosix(path.relative(ROOT, absPath));
		const content = fs.readFileSync(absPath, "utf8");
		violations.push(...findUiConventionViolations(relPath, content));
	}

	if (violations.length > 0) {
		for (const violation of violations) {
			console.error(violation);
		}
		process.exit(1);
	}
	console.log(`check-ui-conventions: ok (${files.length} files checked)`);
}

if (import.meta.main) {
	main();
}
