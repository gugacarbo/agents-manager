import fs from "node:fs";
import path from "node:path";
import { countLines, ROOT } from "./lib";

const CSS_PATH = path.join(ROOT, "src", "index.css");
// Single mandatory stylesheet (check-css-files): holds the full light (:root) and
// dark (.dark) token sets plus base rules, so the cap leaves headroom for new
// tokens instead of forcing cramped formatting that Biome would re-expand.
export const MAX_CSS_LINES = 180;
const REQUIRED_TOKENS = [
	"--background",
	"--foreground",
	"--card",
	"--border",
	"--primary",
	"--destructive",
];

const LITERAL_COLOR_VALUE_RE = /^(?:#|(?:rgb|rgba|hsl|hsla|oklch)\()/i;
const HARDCODED_COLOR_RE =
	/(#[0-9a-fA-F]{3,8}\b|\b(?:rgb|rgba|hsl|hsla|oklch)\()/gi;
const VAR_REFERENCE_RE = /^var\(\s*(--[\w-]+)\s*(?:,[\s\S]*)?\)$/;

interface CssBlock {
	prelude: string;
	body: string;
	start: number;
	end: number;
}

function stripCommentsPreservingNewlines(content: string): string {
	return content.replace(/\/\*[\s\S]*?\*\//g, (match) =>
		match.replace(/[^\n]/g, " "),
	);
}

function parseCssBlocks(css: string): CssBlock[] {
	const blocks: CssBlock[] = [];
	const stack: Array<{
		prelude: string;
		preludeStart: number;
		openBraceIdx: number;
	}> = [];
	let statementStart = 0;
	let quote: '"' | "'" | null = null;

	for (let i = 0; i < css.length; i++) {
		const ch = css[i];
		if (quote !== null) {
			if (ch === "\\") {
				i++;
			} else if (ch === quote) {
				quote = null;
			}
			continue;
		}

		if (ch === '"' || ch === "'") {
			quote = ch;
			continue;
		}

		if (ch === ";") {
			statementStart = i + 1;
			continue;
		}

		if (ch === "{") {
			const prelude = css.slice(statementStart, i).trim().replace(/\s+/g, " ");
			stack.push({ prelude, preludeStart: statementStart, openBraceIdx: i });
			statementStart = i + 1;
			continue;
		}

		if (ch === "}") {
			const current = stack.pop();
			if (current) {
				blocks.push({
					prelude: current.prelude,
					body: css.slice(current.openBraceIdx + 1, i),
					start: current.preludeStart,
					end: i + 1,
				});
			}
			statementStart = i + 1;
		}
	}

	return blocks;
}

function hasExactSelector(prelude: string, target: string): boolean {
	return prelude.split(",").some((part) => part.trim() === target);
}

function extractCustomProperties(
	blocks: CssBlock[],
	predicate: (block: CssBlock) => boolean,
): Map<string, string> {
	const props = new Map<string, string>();
	for (const block of blocks) {
		if (!predicate(block)) {
			continue;
		}
		for (const decl of block.body.split(";")) {
			const match = /^\s*(--[\w-]+)\s*:\s*([^{}]+?)\s*$/.exec(decl);
			if (match?.[1] !== undefined && match[2] !== undefined) {
				props.set(match[1], match[2]);
			}
		}
	}
	return props;
}

function maskRanges(text: string, ranges: Array<[number, number]>): string {
	if (ranges.length === 0) {
		return text;
	}
	const chars = text.split("");
	for (const [start, end] of ranges) {
		for (let i = start; i < end; i++) {
			if (chars[i] !== "\n") {
				chars[i] = " ";
			}
		}
	}
	return chars.join("");
}

/**
 * Validates design-system invariants for `src/index.css` content.
 */
export function findDesignSystemViolations(content: string): string[] {
	const violations: string[] = [];
	const lines = countLines(content);

	if (lines > MAX_CSS_LINES) {
		violations.push(
			`src/index.css: ${lines} lines exceeds the ${MAX_CSS_LINES}-line limit.`,
		);
	}

	const noComments = stripCommentsPreservingNewlines(content);

	for (const token of REQUIRED_TOKENS) {
		const tokenDecl = new RegExp(`${token}\\s*:`);
		if (!tokenDecl.test(noComments)) {
			violations.push(
				`src/index.css: missing required design token "${token}".`,
			);
		}
	}

	const blocks = parseCssBlocks(noComments);
	const isRootBlock = (block: CssBlock) =>
		hasExactSelector(block.prelude, ":root");
	const isDarkBlock = (block: CssBlock) =>
		hasExactSelector(block.prelude, ".dark");

	const rootTokens = extractCustomProperties(blocks, isRootBlock);
	const darkTokens = extractCustomProperties(blocks, isDarkBlock);

	for (const [token, value] of rootTokens) {
		if (LITERAL_COLOR_VALUE_RE.test(value) && !darkTokens.has(token)) {
			violations.push(
				`src/index.css: color token "${token}" in :root is missing in .dark.`,
			);
		}
	}

	for (const token of darkTokens.keys()) {
		if (!rootTokens.has(token)) {
			violations.push(
				`src/index.css: token "${token}" in .dark is missing in :root.`,
			);
		}
	}

	const themeInlineTokens = extractCustomProperties(
		blocks,
		(block) => block.prelude === "@theme inline",
	);
	for (const [name, value] of themeInlineTokens) {
		if (!name.startsWith("--color-")) {
			continue;
		}
		const varMatch = VAR_REFERENCE_RE.exec(value);
		if (varMatch?.[1] !== undefined && !rootTokens.has(varMatch[1])) {
			violations.push(
				`src/index.css: @theme inline token "${name}" references "${varMatch[1]}", which is not declared in :root.`,
			);
		}
	}

	const themeBlockRanges: Array<[number, number]> = blocks
		.filter((block) => isRootBlock(block) || isDarkBlock(block))
		.map((block) => [block.start, block.end]);
	const outsideThemeCss = maskRanges(noComments, themeBlockRanges);

	const outsideLines = outsideThemeCss.split(/\r?\n/);
	for (let i = 0; i < outsideLines.length; i++) {
		for (const match of (outsideLines[i] ?? "").matchAll(HARDCODED_COLOR_RE)) {
			violations.push(
				`src/index.css:${i + 1}: hardcoded color literal "${match[0]}" outside :root and .dark.`,
			);
		}
	}

	return violations;
}

function main(): void {
	if (!fs.existsSync(CSS_PATH)) {
		console.error("src/index.css: file does not exist.");
		process.exit(1);
	}

	const content = fs.readFileSync(CSS_PATH, "utf8");
	const lines = countLines(content);
	const violations = findDesignSystemViolations(content);

	if (violations.length > 0) {
		for (const violation of violations) {
			console.error(violation);
		}
		process.exit(1);
	}
	console.log(
		`check-design-system: ok (${lines} lines, ${REQUIRED_TOKENS.length} required tokens, theme parity & reference checks passed)`,
	);
}

if (import.meta.main) {
	main();
}
