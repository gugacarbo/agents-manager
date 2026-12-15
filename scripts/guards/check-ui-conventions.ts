import fs from "node:fs";
import path from "node:path";
import { failIfNoFilesChecked, ROOT, toPosix, walkFiles } from "./lib";

export const MAX_PAGE_SHELL_DESCRIPTION_LENGTH = 110;
export const MAX_PAGE_SHELL_TITLE_WORDS = 3;

const PLACEHOLDER_RE = /\{\{[^}]*\}\}/g;
const TRANSLATION_CALL_RE = /\bt\s*\(\s*(["'])([^"'\n]+)\1/;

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
			while (i < source.length && !/[\s/>]/.test(source[i] ?? "")) {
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
			(i === 0 || /[\s;(]/.test(source[i - 1] ?? ""))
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

let cachedTranslationCatalogs: Record<string, unknown> | null = null;

function loadTranslationCatalogs(): Record<string, unknown> {
	if (cachedTranslationCatalogs) {
		return cachedTranslationCatalogs;
	}
	const catalogs: Record<string, unknown> = {};
	for (const locale of ["en", "pt-BR"]) {
		const catalogPath = path.join(
			ROOT,
			"src",
			"locales",
			locale,
			"translation.json",
		);
		try {
			catalogs[locale] = JSON.parse(fs.readFileSync(catalogPath, "utf8"));
		} catch (error) {
			// Fail loud: a missing/corrupt catalog must never turn this guard
			// into a silent pass (missing keys are still left to check-i18n).
			throw new Error(
				`check-ui-conventions: cannot read i18n catalog ${catalogPath}: ${
					error instanceof Error ? error.message : String(error)
				}`,
			);
		}
	}
	cachedTranslationCatalogs = catalogs;
	return catalogs;
}

function resolveTranslation(catalog: unknown, key: string): string | null {
	if (!catalog || typeof catalog !== "object") {
		return null;
	}
	const flat = (catalog as Record<string, unknown>)[key];
	if (typeof flat === "string") {
		return flat;
	}
	let current: unknown = catalog;
	for (const part of key.split(".")) {
		if (!current || typeof current !== "object" || !(part in current)) {
			return null;
		}
		current = (current as Record<string, unknown>)[part];
	}
	return typeof current === "string" ? current : null;
}

function stripPlaceholders(text: string): string {
	return text.replace(PLACEHOLDER_RE, " ");
}

function normalizeForCopyBudget(text: string): string {
	return stripPlaceholders(text).replace(/\s+/g, " ").trim();
}

function countWordsOutsidePlaceholders(text: string): number {
	return stripPlaceholders(text)
		.split(/\s+/)
		.filter((token) => /[\p{L}\p{N}]/u.test(token)).length;
}

/**
 * Known regex limitation: copy budget only resolves inline literals and
 * inline `t("key")` calls. Copy passed via a variable (`description={DESC}`)
 * or `defaultValue` is not measured here (check-i18n still covers keys).
 */
function extractTranslationKey(attr: JsxAttribute): string | null {
	if (attr.kind !== "expression") {
		return null;
	}
	const match = TRANSLATION_CALL_RE.exec(attr.value.trim());
	return match?.[2] ?? null;
}

export function findUiConventionViolations(
	relPath: string,
	content: string,
	catalogs?: Record<string, unknown>,
): string[] {
	const resolvedCatalogs = catalogs ?? loadTranslationCatalogs();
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
			if (attr.name === "title") {
				const lineNumber = lineNumberAt(content, attr.offset);
				const staticTitle = extractStaticStringLiteral(attr);
				if (staticTitle !== null) {
					const wordCount = countWordsOutsidePlaceholders(staticTitle);
					if (wordCount > MAX_PAGE_SHELL_TITLE_WORDS) {
						violations.push(
							`${relPath}:${lineNumber}: <PageShell> title is ${wordCount} words, exceeding the Copy Budget limit of ${MAX_PAGE_SHELL_TITLE_WORDS} words; shorten the title.`,
						);
					}
				} else {
					// Pages pass titles via t("key", {...}); resolve the key in the
					// en/pt-BR catalogs. Missing keys are already reported by the
					// i18n guard, so they are skipped here instead of duplicated.
					const translationKey = extractTranslationKey(attr);
					if (translationKey !== null) {
						for (const [locale, catalog] of Object.entries(resolvedCatalogs)) {
							const translated = resolveTranslation(catalog, translationKey);
							if (translated === null) {
								continue;
							}
							const wordCount = countWordsOutsidePlaceholders(translated);
							if (wordCount > MAX_PAGE_SHELL_TITLE_WORDS) {
								violations.push(
									`${relPath}:${lineNumber}: <PageShell> title (${locale}: "${translationKey}") is ${wordCount} words, exceeding the Copy Budget limit of ${MAX_PAGE_SHELL_TITLE_WORDS} words; shorten the title.`,
								);
							}
						}
					}
				}
			}

			if (attr.name === "description") {
				const lineNumber = lineNumberAt(content, attr.offset);
				const staticDescription = extractStaticStringLiteral(attr);
				if (staticDescription !== null) {
					const normalized = normalizeForCopyBudget(staticDescription);
					if (normalized.length > MAX_PAGE_SHELL_DESCRIPTION_LENGTH) {
						violations.push(
							`${relPath}:${lineNumber}: <PageShell> description is ${normalized.length} chars, exceeding the Copy Budget limit of ${MAX_PAGE_SHELL_DESCRIPTION_LENGTH}; move technical details to a Tooltip, contextual Alert, or confirmation dialog.`,
						);
					}
				} else {
					// Same resolution as title: description={t("key", {...})}.
					// Placeholders are removed before measuring because the
					// interpolated values are runtime data, not authored copy.
					const translationKey = extractTranslationKey(attr);
					if (translationKey !== null) {
						for (const [locale, catalog] of Object.entries(resolvedCatalogs)) {
							const translated = resolveTranslation(catalog, translationKey);
							if (translated === null) {
								continue;
							}
							const normalized = normalizeForCopyBudget(translated);
							if (normalized.length > MAX_PAGE_SHELL_DESCRIPTION_LENGTH) {
								violations.push(
									`${relPath}:${lineNumber}: <PageShell> description (${locale}: "${translationKey}") is ${normalized.length} chars, exceeding the Copy Budget limit of ${MAX_PAGE_SHELL_DESCRIPTION_LENGTH}; move technical details to a Tooltip, contextual Alert, or confirmation dialog.`,
								);
							}
						}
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
	return walkFiles(dir, isUiConventionsCheckedFile);
}

function main(): void {
	const files = collectCheckedFiles(path.join(ROOT, "src", "features"));
	failIfNoFilesChecked("check-ui-conventions", files.length);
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
