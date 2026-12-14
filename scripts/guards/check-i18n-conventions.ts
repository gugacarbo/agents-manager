import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { failIfNoFilesChecked, ROOT, toPosix, walkFiles } from "./lib";

/**
 * i18n guard (SPEC-0020/ADR-0020). Fails when the React layer keeps visible copy outside the
 * catalogs, calls t("key") with a key missing from the `en` catalog, lets `en`/`pt-BR` diverge
 * (keys or {{placeholders}}), concatenates translated fragments, or formats dates/numbers with the
 * environment locale instead of the locale resolved from i18next. Conditional (ternary/logical)
 * and template-literal copy is extracted in the visible positions (JSX children, visible attrs,
 * toast messages, description/message on PageShell/LoadingState/ErrorState, label variables).
 *
 * Output follows the sibling guards: `file:line: message` on stderr, exit 1. Siblings have no
 * warning channel and `check:guards` only inspects the exit code, so the locale rule fails the
 * build too — a warning here would never be seen.
 */
const SRC_DIR = "src";
const EN_CATALOG = "src/locales/en/translation.json";
const PT_BR_CATALOG = "src/locales/pt-BR/translation.json";

const VISIBLE_ATTR_RE =
	/(?<![\w$.-])(aria-label|placeholder|title|alt)\s*=\s*/g;
const JSX_TEXT_RE = /(?<![\w$])<(?:[A-Za-z][^<>]*)?>([^<>]+)(?=<)/g;
const STATE_COMPONENT_RE =
	/<(?<component>PageShell|LoadingState|ErrorState)(?![\w$])/g;
const STATE_ATTR_RE = /(?<![\w$.-])(description|message)\s*=\s*/g;
const LABEL_ASSIGNMENT_RE = /\b(?:const|let|var)\s+([A-Za-z_$][\w$]*)\s*=\s*/g;
const LABEL_NAME_RE =
	/^(?:label|title|message|description|caption|tooltip|heading|ariaLabel)|(?:Label|Title|Message|Description|Caption|Tooltip|Heading|AriaLabel)$/i;
const TOAST_RE = /(?<![\w$])toast\s*\.\s*[\w$]+\s*\(/g;
const T_CALL_RE = /(?<![\w$])(?:(?:i18n|i18next)\s*\.\s*)?t\s*\(/g;
const PLUS_RE = /\+(?!\+)/g;
const T_CALLEE_RE = /(?:^|[^\w$])t$/;
const I18N_IMPORT_RE = /react-i18next|@\/lib\/i18n/;
const PLACEHOLDER_RE = /\{\{\s*([\w.$-]+)/g;
const LOCALE_REFERENCE_RE = /(?:^|\.)(?:language|resolvedLanguage|lng|locale)$/;
const LOCALE_CALL_RE =
	/^(?:[\w$]+\.)*(?:getLocale|useLocale|getCurrentLocale)\(\)$/;

/** [pattern, argument position of the locale, advice]. */
const LOCALE_RULES: ReadonlyArray<readonly [RegExp, number, string]> = [
	[
		/\.\s*(?:toLocaleString|toLocaleDateString|toLocaleTimeString)\s*\(/g,
		0,
		"pass the locale resolved from i18next, not the environment default",
	],
	[
		/(?<![\w$])Intl\s*\.\s*[\w$]+Format\s*\(/g,
		0,
		"pass the locale resolved from i18next instead of undefined",
	],
	[
		/\.\s*localeCompare\s*\(/g,
		1,
		"pass the locale resolved from i18next as the second argument",
	],
];

export type I18nRule =
	| "jsx-text"
	| "attr"
	| "toast"
	| "missing-key"
	| "concat"
	| "locale"
	| "assignment";

const RULES: readonly I18nRule[] = [
	"jsx-text",
	"attr",
	"toast",
	"missing-key",
	"concat",
	"locale",
	"assignment",
];

export interface I18nViolation {
	readonly offset: number;
	readonly rule: I18nRule;
	readonly value: string;
	readonly message: string;
}

export interface AllowlistEntry {
	readonly rule: I18nRule;
	/** Exact path or path suffix, e.g. `src/components/ui/button.tsx`. */
	readonly file: string;
	/** Literal substring of the offending copy. */
	readonly match: string;
}

// Copy that SPEC-0020 keeps literal (product names, file paths, technical identifiers).
// One entry per line, and the line right above it must be exactly
// `// justification: <reason>` — an unjustified entry is itself a guard error.
export const ALLOWLIST: readonly AllowlistEntry[] = [];

function skipStringLiteral(source: string, start: number): number {
	let i = start + 1;
	while (i < source.length) {
		if (source[i] === "\\") {
			i += 2;
			continue;
		}
		if (source[i] === source[start]) {
			return i + 1;
		}
		i++;
	}
	return source.length;
}

/** A quote between two letters is JSX copy ("Don't"), not a string delimiter. */
function isStringStart(source: string, index: number): boolean {
	const ch = source[index];
	if (ch === "`" || ch === '"') {
		return true;
	}
	if (ch !== "'") {
		return false;
	}
	return !(
		/\p{L}/u.test(source[index - 1] ?? "") &&
		/\p{L}/u.test(source[index + 1] ?? "")
	);
}

/** Blanks comments and string literals, keeping every offset stable. */
export function maskNonCode(source: string): string {
	const chars = source.split("");
	let i = 0;
	while (i < source.length) {
		if (source[i] === "/" && source[i + 1] === "/") {
			while (i < source.length && source[i] !== "\n") {
				chars[i++] = " ";
			}
			continue;
		}
		if (source[i] === "/" && source[i + 1] === "*") {
			const close = source.indexOf("*/", i + 2);
			const stop = close === -1 ? source.length : close + 2;
			for (; i < stop; i++) {
				chars[i] = source[i] === "\n" ? "\n" : " ";
			}
			continue;
		}
		if (isStringStart(source, i)) {
			const stop = skipStringLiteral(source, i);
			for (; i < stop; i++) {
				chars[i] = source[i] === "\n" ? "\n" : " ";
			}
			continue;
		}
		i++;
	}
	return chars.join("");
}

function skipTrivia(source: string, index: number): number {
	let i = index;
	while (i < source.length) {
		if (/\s/.test(source[i] ?? "")) {
			i++;
			continue;
		}
		if (source[i] === "/" && source[i + 1] === "/") {
			while (i < source.length && source[i] !== "\n") {
				i++;
			}
			continue;
		}
		if (source[i] === "/" && source[i + 1] === "*") {
			const close = source.indexOf("*/", i + 2);
			i = close === -1 ? source.length : close + 2;
			continue;
		}
		break;
	}
	return i;
}

export function readCallArguments(source: string, openParen: number): string[] {
	const args: string[] = [];
	let depth = 0;
	let start = openParen + 1;
	let i = openParen + 1;
	const flush = (stop: number) => {
		const raw = source.slice(start, stop).trim();
		if (raw) {
			args.push(raw);
		}
	};
	while (i < source.length) {
		const ch = source[i];
		if (ch === '"' || ch === "'" || ch === "`") {
			i = skipStringLiteral(source, i);
			continue;
		}
		if (ch === "(" || ch === "[" || ch === "{") {
			depth++;
		} else if (ch === ")" || ch === "]" || ch === "}") {
			if (depth === 0) {
				flush(i);
				return args;
			}
			depth--;
		} else if (ch === "," && depth === 0) {
			flush(i);
			start = i + 1;
		}
		i++;
	}
	flush(source.length);
	return args;
}

function readBracedExpression(source: string, braceIndex: number): string {
	let depth = 1;
	let i = braceIndex + 1;
	while (i < source.length) {
		if (source[i] === '"' || source[i] === "'" || source[i] === "`") {
			i = skipStringLiteral(source, i);
			continue;
		}
		if (source[i] === "{") {
			depth++;
		} else if (source[i] === "}" && --depth === 0) {
			return source.slice(braceIndex + 1, i);
		}
		i++;
	}
	return source.slice(braceIndex + 1);
}

function literalString(raw: string | undefined): string | undefined {
	const trimmed = raw?.trim() ?? "";
	const quote = trimmed[0];
	if (quote !== '"' && quote !== "'" && quote !== "`") {
		return undefined;
	}
	if (skipStringLiteral(trimmed, 0) !== trimmed.length) {
		return undefined;
	}
	const inner = trimmed.slice(1, -1);
	return quote === "`" && inner.includes("${") ? undefined : inner;
}

function skipTemplateLiteral(source: string, start: number): number {
	let i = start + 1;
	while (i < source.length) {
		if (source[i] === "\\") {
			i += 2;
			continue;
		}
		if (source[i] === "`") {
			return i + 1;
		}
		if (source[i] === "$" && source[i + 1] === "{") {
			let depth = 1;
			i += 2;
			while (i < source.length && depth > 0) {
				const ch = source[i] ?? "";
				if (ch === '"' || ch === "'") {
					i = skipStringLiteral(source, i);
					continue;
				}
				if (ch === "`") {
					i = skipTemplateLiteral(source, i);
					continue;
				}
				if (ch === "{") {
					depth++;
				} else if (ch === "}") {
					depth--;
				}
				i++;
			}
			continue;
		}
		i++;
	}
	return source.length;
}

function skipAnyStringLiteral(source: string, start: number): number {
	return source[start] === "`"
		? skipTemplateLiteral(source, start)
		: skipStringLiteral(source, start);
}

export interface VisibleLiteral {
	readonly value: string;
	/** Offset relative to the start of the expression passed in. */
	readonly offset: number;
}

/** Index of the top-level operator occurrence, or -1. Skips strings/templates. */
function findTopLevelOperator(
	expr: string,
	operators: readonly string[],
): number {
	let depth = 0;
	let i = 0;
	while (i < expr.length) {
		const ch = expr[i] ?? "";
		if (ch === '"' || ch === "'" || ch === "`") {
			i = skipAnyStringLiteral(expr, i);
			continue;
		}
		if (ch === "/" && expr[i + 1] === "/") {
			const stop = expr.indexOf("\n", i);
			i = stop === -1 ? expr.length : stop;
			continue;
		}
		if (ch === "/" && expr[i + 1] === "*") {
			const close = expr.indexOf("*/", i + 2);
			i = close === -1 ? expr.length : close + 2;
			continue;
		}
		// `??`/`?.` are two-char units, never a ternary `?`: skip both chars so
		// the second `?` cannot be misparsed as the ternary question (unless
		// `??` itself is the operator being searched for at the top level).
		if (ch === "?" && (expr[i + 1] === "?" || expr[i + 1] === ".")) {
			if (depth === 0 && expr[i + 1] === "?" && operators.includes("??")) {
				return i;
			}
			i += 2;
			continue;
		}
		if (ch === "(" || ch === "[" || ch === "{") {
			depth++;
		} else if (ch === ")" || ch === "]" || ch === "}") {
			depth--;
		} else if (depth === 0) {
			for (const op of operators) {
				if (!expr.startsWith(op, i)) {
					continue;
				}
				if (op === "+" && (expr[i + 1] === "+" || expr[i - 1] === "+")) {
					break;
				}
				return i;
			}
		}
		i++;
	}
	return -1;
}

/** Matching `)` for the `(` at `open`, or -1. */
function matchingParen(expr: string, open: number): number {
	let depth = 0;
	let i = open;
	while (i < expr.length) {
		const ch = expr[i] ?? "";
		if (ch === '"' || ch === "'" || ch === "`") {
			i = skipAnyStringLiteral(expr, i);
			continue;
		}
		if (ch === "(") {
			depth++;
		} else if (ch === ")" && --depth === 0) {
			return i;
		}
		i++;
	}
	return -1;
}

/** Index of the `:` matching the ternary `?` at `question`, or -1. */
function matchingColon(expr: string, question: number): number {
	let depth = 0;
	let nested = 0;
	let i = question + 1;
	while (i < expr.length) {
		const ch = expr[i] ?? "";
		if (ch === '"' || ch === "'" || ch === "`") {
			i = skipAnyStringLiteral(expr, i);
			continue;
		}
		// `??`/`?.` are two-char units, never a nested ternary `?`.
		if (ch === "?" && (expr[i + 1] === "?" || expr[i + 1] === ".")) {
			i += 2;
			continue;
		}
		if (ch === "(" || ch === "[" || ch === "{") {
			depth++;
		} else if (ch === ")" || ch === "]" || ch === "}") {
			depth--;
		} else if (depth === 0 && ch === "?") {
			nested++;
		} else if (depth === 0 && ch === ":") {
			if (nested === 0) {
				return i;
			}
			nested--;
		}
		i++;
	}
	return -1;
}

/**
 * Visible string literals in a value expression: pure literals, ternary/logical/
 * concatenation branches and template-literal static text (plus literals nested
 * in template interpolations). Ternary conditions, t() calls (their argument is
 * a key) and other calls/identifiers contribute nothing — that keeps class-name
 * ternaries, comparisons and formatter calls out of the visible-text rules.
 */
export function extractVisibleLiterals(expr: string): VisibleLiteral[] {
	const lead = expr.length - expr.trimStart().length;
	const core = expr.trim();
	if (!core) {
		return [];
	}
	const at = (inner: string, innerBase: number): VisibleLiteral[] =>
		extractVisibleLiterals(inner).map((literal) => ({
			value: literal.value,
			offset: innerBase + literal.offset,
		}));
	// Parenthesized expression.
	if (core.startsWith("(") && matchingParen(core, 0) === core.length - 1) {
		return at(core.slice(1, -1), lead + 1);
	}
	// Ternary: only the branches are copy, never the condition.
	const question = findTopLevelOperator(core, ["?"]);
	if (question !== -1) {
		const colon = matchingColon(core, question);
		if (colon === -1) {
			return [];
		}
		return [
			...at(core.slice(question + 1, colon), lead + question + 1),
			...at(core.slice(colon + 1), lead + colon + 1),
		];
	}
	for (const operators of [["&&", "||", "??"], ["+"]] as const) {
		const opIndex = findTopLevelOperator(core, operators);
		if (opIndex !== -1) {
			const op = operators[0] === "+" ? "+" : core.slice(opIndex, opIndex + 2);
			return [
				...at(core.slice(0, opIndex), lead),
				...at(core.slice(opIndex + op.length), lead + opIndex + op.length),
			];
		}
	}
	const quote = core[0] ?? "";
	if (quote === '"' || quote === "'") {
		if (skipStringLiteral(core, 0) !== core.length) {
			return [];
		}
		const inner = core.slice(1, -1);
		return /\p{L}/u.test(inner) ? [{ value: inner, offset: lead }] : [];
	}
	if (quote === "`") {
		if (skipTemplateLiteral(core, 0) !== core.length) {
			return [];
		}
		const literals: VisibleLiteral[] = [];
		let statics = "";
		let i = 1;
		while (i < core.length - 1) {
			const ch = core[i] ?? "";
			if (ch === "\\") {
				statics += core.slice(i, i + 2);
				i += 2;
				continue;
			}
			if (ch === "$" && core[i + 1] === "{") {
				let depth = 1;
				let j = i + 2;
				while (j < core.length && depth > 0) {
					const innerCh = core[j] ?? "";
					if (innerCh === '"' || innerCh === "'" || innerCh === "`") {
						j = skipAnyStringLiteral(core, j);
						continue;
					}
					if (innerCh === "{") {
						depth++;
					} else if (innerCh === "}") {
						depth--;
					}
					j++;
				}
				literals.push(...at(core.slice(i + 2, j - 1), lead + i + 2));
				statics += " ";
				i = j;
				continue;
			}
			statics += ch;
			i++;
		}
		const text = statics.replace(/\s+/g, " ").trim();
		if (/\p{L}/u.test(text)) {
			literals.unshift({ value: text, offset: lead });
		}
		return literals;
	}
	return [];
}

/** Copy a user reads: letters left after removing interpolations and entities. */
function visibleText(raw: string): string | undefined {
	const withoutExpressions = raw.replace(/\{[^{}<]*\}/g, " ");
	if (/[{}=;]|=>|&&|\|\|/.test(withoutExpressions)) {
		return undefined;
	}
	const text = withoutExpressions
		.replace(/&(?:[a-z]+|#\d+);/gi, " ")
		.replace(/\s+/g, " ")
		.trim();
	// JSX fragments that are really code between elements (object props after a
	// masked string, ternary branches) start with punctuation, not copy.
	if (/^[,;:)\]]/.test(text)) {
		return undefined;
	}
	return /^\p{L}/u.test(text) ? text : undefined;
}

export function lineNumberAt(content: string, offset: number): number {
	let line = 1;
	for (let i = 0; i < offset && i < content.length; i++) {
		if (content.charCodeAt(i) === 10) {
			line++;
		}
	}
	return line;
}

export function isLocaleArgument(argument: string | undefined): boolean {
	const compact = (argument ?? "").replace(/\s+/g, "");
	if (!compact || compact === "undefined" || compact === '""') {
		return false;
	}
	return LOCALE_REFERENCE_RE.test(compact) || LOCALE_CALL_RE.test(compact);
}

/** Open paren of the call that closes at `closeParen`, or -1. */
function openParenOf(masked: string, closeParen: number): number {
	let depth = 0;
	for (let i = closeParen; i >= 0; i--) {
		if (masked[i] === ")") {
			depth++;
		} else if (masked[i] === "(" && --depth === 0) {
			return i;
		}
	}
	return -1;
}

function isTCallAt(masked: string, index: number): boolean {
	const i = skipTrivia(masked, index);
	const callee = /^(?:(?:i18n|i18next)\s*\.\s*)?t\s*\(/.exec(masked.slice(i));
	if (callee) {
		return true;
	}
	// Strings are masked: a `+` here is a literal glued between two fragments.
	return masked[i] === "+" ? isTCallAt(masked, i + 1) : false;
}

function isTCallEndingBefore(masked: string, index: number): boolean {
	let i = index - 1;
	while (i >= 0 && /\s/.test(masked[i] ?? "")) {
		i--;
	}
	if (masked[i] !== ")") {
		return false;
	}
	const open = openParenOf(masked, i);
	return (
		open !== -1 && T_CALLEE_RE.test(masked.slice(Math.max(0, open - 8), open))
	);
}

export function findI18nViolations(
	_relPath: string,
	source: string,
	keys: ReadonlyMap<string, string>,
): I18nViolation[] {
	const masked = maskNonCode(source);
	const violations: I18nViolation[] = [];
	const push = (
		offset: number,
		rule: I18nRule,
		value: string,
		message: string,
	) => violations.push({ offset, rule, value, message });

	for (const match of masked.matchAll(JSX_TEXT_RE)) {
		const captured = match[1] ?? "";
		const text = visibleText(captured);
		if (text) {
			push(
				match.index,
				"jsx-text",
				text,
				`JSX text "${text}" is hardcoded; resolve it from the catalog with t("key").`,
			);
		}
		// Expression containers between tags: ternary/template branches are copy
		// even though visibleText() drops the whole `{...}` (strings are masked).
		// JSX_TEXT_RE ends in a (?=<) lookahead, so match[0] does not consume
		// the trailing `<` and the captured text ends exactly at match end.
		const segmentStart = match.index + match[0].length - captured.length;
		const segment = source.slice(segmentStart, segmentStart + captured.length);
		const maskedSegment = masked.slice(
			segmentStart,
			segmentStart + captured.length,
		);
		for (let i = 0; i < maskedSegment.length; i++) {
			if (maskedSegment[i] !== "{") {
				continue;
			}
			let depth = 1;
			let j = i + 1;
			while (j < maskedSegment.length && depth > 0) {
				if (maskedSegment[j] === "{") {
					depth++;
				} else if (maskedSegment[j] === "}" && --depth === 0) {
					break;
				}
				j++;
			}
			if (depth !== 0) {
				continue;
			}
			for (const literal of extractVisibleLiterals(segment.slice(i + 1, j))) {
				push(
					segmentStart + i + 1 + literal.offset,
					"jsx-text",
					literal.value,
					`JSX text "${literal.value}" is hardcoded; resolve it from the catalog with t("key").`,
				);
			}
			i = j;
		}
	}

	const pushAttrLiterals = (
		attrName: string,
		attrOffset: number,
		valueStart: number,
	) => {
		let literals: VisibleLiteral[] = [];
		if (source[valueStart] === '"' || source[valueStart] === "'") {
			const stop = skipStringLiteral(source, valueStart);
			const literal = source.slice(valueStart + 1, stop - 1);
			if (/\p{L}/u.test(literal)) {
				literals = [{ value: literal, offset: valueStart }];
			}
		} else if (source[valueStart] === "{") {
			const expression = readBracedExpression(source, valueStart);
			literals = extractVisibleLiterals(expression).map((literal) => ({
				value: literal.value,
				offset: valueStart + 1 + literal.offset,
			}));
		}
		for (const literal of literals) {
			push(
				literal.offset === valueStart ? attrOffset : literal.offset,
				"attr",
				literal.value,
				`${attrName}="${literal.value}" is a hardcoded visible string; resolve it from the catalog.`,
			);
		}
	};

	for (const match of source.matchAll(VISIBLE_ATTR_RE)) {
		const start = match.index;
		if (masked[start] !== source[start]) {
			continue;
		}
		pushAttrLiterals(match[1] ?? "", start, start + match[0].length);
	}

	// description=/message= literals on the state shells render as copy, but are
	// not in VISIBLE_ATTR_RE (the same prop names elsewhere are not scanned).
	for (const match of masked.matchAll(STATE_COMPONENT_RE)) {
		const tagStart = match.index;
		let depth = 0;
		let tagEnd = -1;
		for (let i = tagStart + match[0].length; i < source.length; i++) {
			const ch = source[i] ?? "";
			if (ch === '"' || ch === "'" || ch === "`") {
				i = skipAnyStringLiteral(source, i) - 1;
				continue;
			}
			if (ch === "{") {
				depth++;
			} else if (ch === "}") {
				depth--;
			} else if (ch === ">" && depth === 0) {
				tagEnd = i;
				break;
			}
		}
		if (tagEnd === -1) {
			continue;
		}
		const tagMasked = masked.slice(tagStart, tagEnd + 1);
		for (const attrMatch of tagMasked.matchAll(STATE_ATTR_RE)) {
			const attrStart = tagStart + attrMatch.index;
			if (masked[attrStart] !== source[attrStart]) {
				continue;
			}
			// The masked match's trailing \s* eats the blanked string value;
			// recompute the value start in the original source.
			let valueStart = source.indexOf("=", attrStart) + 1;
			while (/\s/.test(source[valueStart] ?? "")) {
				valueStart++;
			}
			pushAttrLiterals(attrMatch[1] ?? "", attrStart, valueStart);
		}
	}

	for (const match of masked.matchAll(TOAST_RE)) {
		const [first] = readCallArguments(
			source,
			match.index + match[0].length - 1,
		);
		for (const literal of extractVisibleLiterals(first ?? "")) {
			push(
				match.index,
				"toast",
				literal.value,
				`toast message "${literal.value}" is hardcoded; resolve it from the catalog.`,
			);
		}
	}

	// `const label = cond ? "Dark" : "Light"` feeding aria-label/title/{label}:
	// visible-position scans cannot see through the variable.
	for (const match of masked.matchAll(LABEL_ASSIGNMENT_RE)) {
		const name = match[1] ?? "";
		if (!LABEL_NAME_RE.test(name)) {
			continue;
		}
		// Recompute in the original source: the masked match's trailing \s*
		// would eat a blanked string literal right after `=`.
		let valueStart = source.indexOf("=", match.index) + 1;
		while (/\s/.test(source[valueStart] ?? "")) {
			valueStart++;
		}
		let depth = 0;
		let valueEnd = source.length;
		for (let i = valueStart; i < source.length; i++) {
			const ch = source[i] ?? "";
			if (ch === '"' || ch === "'" || ch === "`") {
				i = skipAnyStringLiteral(source, i) - 1;
				continue;
			}
			if (ch === "(" || ch === "[" || ch === "{") {
				depth++;
			} else if (ch === ")" || ch === "]" || ch === "}") {
				if (depth === 0) {
					valueEnd = i;
					break;
				}
				depth--;
			} else if (ch === ";" && depth === 0) {
				valueEnd = i;
				break;
			} else if (
				ch === "\n" &&
				depth === 0 &&
				/^\s*(?:const|let|var|return|if|for|while|import|export|await|toast)\b/.test(
					source.slice(i + 1, i + 40),
				)
			) {
				valueEnd = i;
				break;
			}
		}
		for (const literal of extractVisibleLiterals(
			source.slice(valueStart, valueEnd),
		)) {
			// Heuristic context: only phrases (with a space) count as copy here.
			// Single tokens on label/title variables are usually data values,
			// internal keys or proper product names, never translated.
			if (!/\s/.test(literal.value.trim())) {
				continue;
			}
			push(
				valueStart + literal.offset,
				"assignment",
				literal.value,
				`${name}="${literal.value}" is a hardcoded visible string; resolve it from the catalog.`,
			);
		}
	}

	if (keys.size > 0 && I18N_IMPORT_RE.test(source)) {
		for (const match of masked.matchAll(T_CALL_RE)) {
			const [first] = readCallArguments(
				source,
				match.index + match[0].length - 1,
			);
			const raw = literalString(first);
			if (raw === undefined) {
				continue;
			}
			const separator = raw.indexOf(":");
			const key = separator === -1 ? raw : raw.slice(separator + 1);
			// Plural keys resolve to <key>_<category> (i18next CLDR plurals): a base
			// key is present when any of its plural forms exists.
			const hasKey =
				keys.has(key) ||
				["_zero", "_one", "_two", "_few", "_many", "_other"].some((suffix) =>
					keys.has(`${key}${suffix}`),
				);
			if (!hasKey) {
				push(
					match.index,
					"missing-key",
					key,
					`t("${key}") is not in ${EN_CATALOG}; add the key and its pt-BR entry.`,
				);
			}
		}
	}

	for (const match of masked.matchAll(PLUS_RE)) {
		if (
			isTCallEndingBefore(masked, match.index) &&
			isTCallAt(masked, match.index + 1)
		) {
			push(
				match.index,
				"concat",
				source.slice(match.index, match.index + 2),
				"t() output is concatenated with t(); translate one key and interpolate its value.",
			);
		}
	}

	for (const [pattern, position, advice] of LOCALE_RULES) {
		for (const match of masked.matchAll(pattern)) {
			const args = readCallArguments(source, match.index + match[0].length - 1);
			if (isLocaleArgument(args[position])) {
				continue;
			}
			const name = match[0].replace(/\s+/g, "").replace("(", "");
			push(match.index, "locale", name, `${name}() must ${advice}.`);
		}
	}

	return violations;
}

export function formatViolation(
	relPath: string,
	source: string,
	violation: I18nViolation,
): string {
	return `${relPath}:${lineNumberAt(source, violation.offset)}: ${violation.message}`;
}

/** Every allowlist entry needs a `// justification:` line directly above it. */
export function findAllowlistViolations(source: string): string[] {
	const lines = source.split(/\r?\n/);
	const start = lines.findIndex((line) =>
		line.startsWith("export const ALLOWLIST"),
	);
	if (start === -1) {
		return ["check-i18n-conventions: ALLOWLIST declaration not found."];
	}
	const violations: string[] = [];
	for (
		let i = start + 1;
		i < lines.length && !lines[i]?.startsWith("];");
		i++
	) {
		if (!lines[i]?.trim().startsWith("{")) {
			continue;
		}
		const previous = lines[i - 1]?.trim() ?? "";
		const reason = previous.replace("// justification:", "").trim();
		if (!previous.startsWith("// justification:") || reason.length === 0) {
			violations.push(
				`check-i18n-conventions:${i + 1}: allowlist entry needs a "// justification: <reason>" comment on the line above.`,
			);
		}
	}
	return violations;
}

export function invalidAllowlistEntries(
	entries: readonly AllowlistEntry[],
): string[] {
	return entries
		.filter((entry) => !RULES.includes(entry.rule))
		.map((entry) => `allowlist entry "${entry.match}" has an unknown rule.`);
}

export function isAllowlisted(
	entries: readonly AllowlistEntry[],
	relPath: string,
	rule: I18nRule,
	value: string,
): boolean {
	return entries.some(
		(entry) =>
			entry.rule === rule &&
			(relPath === entry.file || relPath.endsWith(entry.file)) &&
			value.includes(entry.match),
	);
}

function flattenInto(
	value: unknown,
	prefix: string,
	keys: Map<string, string>,
) {
	if (typeof value === "string") {
		if (prefix) {
			keys.set(prefix, value);
		}
		return;
	}
	if (!value || typeof value !== "object" || Array.isArray(value)) {
		return;
	}
	for (const [key, child] of Object.entries(value as Record<string, unknown>)) {
		flattenInto(child, prefix ? `${prefix}.${key}` : key, keys);
	}
}

export function parseCatalog(value: unknown): Map<string, string> {
	const keys = new Map<string, string>();
	flattenInto(value, "", keys);
	return keys;
}

export type CatalogResult = { keys: Map<string, string> } | { error: string };

export function readCatalog(relPath: string): CatalogResult {
	const absPath = path.join(ROOT, relPath);
	if (!fs.existsSync(absPath)) {
		return { error: `check-i18n-conventions: catalog missing: ${relPath}.` };
	}
	try {
		return { keys: parseCatalog(JSON.parse(fs.readFileSync(absPath, "utf8"))) };
	} catch (error) {
		return {
			error: `check-i18n-conventions: catalog unusable: ${relPath} (${String(error)}).`,
		};
	}
}

function placeholders(text: string): Set<string> {
	return new Set(Array.from(text.matchAll(PLACEHOLDER_RE), (m) => m[1] ?? ""));
}

export function compareCatalogs(
	en: ReadonlyMap<string, string>,
	ptBR: ReadonlyMap<string, string>,
): string[] {
	const issues: string[] = [];
	for (const [key, enText] of en) {
		const ptText = ptBR.get(key);
		if (ptText === undefined) {
			issues.push(
				`${PT_BR_CATALOG}: missing key "${key}" (present in ${EN_CATALOG}).`,
			);
			continue;
		}
		const enSet = placeholders(enText);
		const ptSet = placeholders(ptText);
		const missing = [...enSet].filter((name) => !ptSet.has(name));
		const extra = [...ptSet].filter((name) => !enSet.has(name));
		if (missing.length > 0 || extra.length > 0) {
			const detail = [
				missing.length > 0 ? `missing in pt-BR: ${missing.join(", ")}` : "",
				extra.length > 0 ? `extra in pt-BR: ${extra.join(", ")}` : "",
			]
				.filter(Boolean)
				.join("; ");
			issues.push(
				`${PT_BR_CATALOG}: placeholders diverge for "${key}" (${detail}).`,
			);
		}
	}
	for (const key of ptBR.keys()) {
		if (!en.has(key)) {
			issues.push(
				`${EN_CATALOG}: missing key "${key}" (present in ${PT_BR_CATALOG}).`,
			);
		}
	}
	return issues.sort();
}

export function isCheckedSourceFile(relPath: string): boolean {
	if (
		!/\.(?:ts|tsx)$/.test(relPath) ||
		/\.(?:test|spec|stories)\.[^.]+$/.test(relPath)
	) {
		return false;
	}
	return !(
		relPath.startsWith("src/bindings/") || relPath.startsWith("src/test/")
	);
}

function collectSourceFiles(dir: string): string[] {
	return walkFiles(dir, isCheckedSourceFile);
}

export function checkRepo(): string[] {
	const problems: string[] = [
		...findAllowlistViolations(
			fs.readFileSync(fileURLToPath(import.meta.url), "utf8"),
		),
		...invalidAllowlistEntries(ALLOWLIST),
	];
	const en = readCatalog(EN_CATALOG);
	const ptBR = readCatalog(PT_BR_CATALOG);
	for (const result of [en, ptBR]) {
		if ("error" in result) {
			problems.push(result.error);
		}
	}
	const keys = "keys" in en ? en.keys : new Map<string, string>();
	if ("keys" in en && "keys" in ptBR) {
		problems.push(...compareCatalogs(en.keys, ptBR.keys));
	}

	const counts = new Map<I18nRule, number>();
	for (const absPath of collectSourceFiles(path.join(ROOT, SRC_DIR))) {
		const relPath = toPosix(path.relative(ROOT, absPath));
		const source = fs.readFileSync(absPath, "utf8");
		for (const violation of findI18nViolations(relPath, source, keys)) {
			if (isAllowlisted(ALLOWLIST, relPath, violation.rule, violation.value)) {
				continue;
			}
			counts.set(violation.rule, (counts.get(violation.rule) ?? 0) + 1);
			problems.push(formatViolation(relPath, source, violation));
		}
	}
	if (counts.size > 0) {
		const summary = [...counts.entries()]
			.sort(([a], [b]) => (a < b ? -1 : 1))
			.map(([rule, count]) => `${rule}: ${count}`)
			.join(", ");
		problems.push(`check-i18n-conventions: by rule: ${summary}.`);
	}
	return problems;
}

function main(): void {
	failIfNoFilesChecked(
		"check-i18n-conventions",
		collectSourceFiles(path.join(ROOT, SRC_DIR)).length,
	);
	const problems = checkRepo();
	if (problems.length > 0) {
		for (const problem of problems) {
			console.error(problem);
		}
		process.exit(1);
	}
	console.log("check-i18n-conventions: ok");
}

if (import.meta.main) {
	main();
}
