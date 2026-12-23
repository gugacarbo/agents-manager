import fs from "node:fs";
import path from "node:path";
import { failIfNoFilesChecked, ROOT, toPosix, walkFiles } from "./lib";

const ALLOWLIST = new Set(["src/components/shell/BrandMark.tsx"]);

const PALETTE_NAMES =
	"slate|gray|zinc|neutral|stone|red|orange|amber|yellow|lime|green|emerald|teal|cyan|sky|blue|indigo|violet|purple|fuchsia|pink|rose";
/**
 * Any utility or variant prefix (`bg-`, `divide-`, `shadow-`, `border-l-`, `accent-`, `hover:`...)
 * followed by a palette step, with optional opacity. The `(?<![\w-])` guard keeps CSS variable
 * names such as `--color-red-500` out of scope.
 */
const TAILWIND_PALETTE_CLASS_RE = new RegExp(
	`(?<![\\w-])(?:[a-z]+(?:-[a-z]+)*-)?(?:${PALETTE_NAMES})-\\d{2,3}(?:\\/\\d+)?(?![\\w-])`,
	"g",
);
const TAILWIND_BLACK_WHITE_CLASS_RE =
	/(?<![\w-])[a-z]+(?:-[a-z]+)*-(?:white|black)(?:\/\d+)?(?![\w-])/g;
const COLOR_ATTRIBUTE_RE =
	/\b(?:color|fill|stroke|stopColor|backgroundColor|borderColor)=\{?["'`]([a-zA-Z]+)["'`]/g;
/** CSS named colors (keywords other than `transparent`/`currentColor`). */
const CSS_NAMED_COLORS = new Set(
	"aliceblue antiquewhite aqua aquamarine azure beige bisque black blanchedalmond blue blueviolet brown burlywood cadetblue chartreuse chocolate coral cornflowerblue cornsilk crimson cyan darkblue darkcyan darkgoldenrod darkgray darkgreen darkgrey darkkhaki darkmagenta darkolivegreen darkorange darkorchid darkred darksalmon darkseagreen darkslateblue darkslategray darkslategrey darkturquoise darkviolet deeppink deepskyblue dimgray dimgrey dodgerblue firebrick floralwhite forestgreen fuchsia gainsboro ghostwhite gold goldenrod gray green greenyellow grey honeydew hotpink indianred indigo ivory khaki lavender lavenderblush lawngreen lemonchiffon lightblue lightcoral lightcyan lightgoldenrodyellow lightgray lightgreen lightgrey lightpink lightsalmon lightseagreen lightskyblue lightslategray lightslategrey lightsteelblue lightyellow lime limegreen linen magenta maroon mediumaquamarine mediumblue mediumorchid mediumpurple mediumseagreen mediumslateblue mediumspringgreen mediumturquoise mediumvioletred midnightblue mintcream mistyrose moccasin navajowhite navy oldlace olive olivedrab orange orangered orchid palegoldenrod palegreen paleturquoise palevioletred papayawhip peachpuff peru pink plum powderblue purple rebeccapurple red rosybrown royalblue saddlebrown salmon sandybrown seagreen seashell sienna silver skyblue slateblue slategray slategrey snow springgreen steelblue tan teal thistle tomato turquoise violet wheat white whitesmoke yellow yellowgreen".split(
		" ",
	),
);
const HEX_COLOR_RE = /#[0-9a-fA-F]{3,8}\b/g;
const CSS_COLOR_FN_RE = /\b(?:rgb|rgba|hsl|hsla|oklch|oklab|color-mix)\(/g;

const TOKEN_HINT =
	"use semantic design tokens from src/index.css (e.g., bg-card, text-muted-foreground, border-border, text-destructive).";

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
		const c = source[i] ?? "";
		if (c === "\\" && i + 1 < source.length) {
			out.push(c, source[i + 1] ?? "");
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
		const ch = source[i] ?? "";
		const next = source[i + 1];

		if (ch === '"' || ch === "'") {
			out.push(ch);
			i++;
			while (i < source.length) {
				const c = source[i] ?? "";
				out.push(c);
				if (c === "\\" && i + 1 < source.length) {
					i++;
					out.push(source[i] ?? "");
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
			const top = templateBraceDepths[templateBraceDepths.length - 1] ?? 0;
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
			templateBraceDepths[templateBraceDepths.length - 1] =
				(templateBraceDepths[templateBraceDepths.length - 1] ?? 0) + 1;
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
	if (hashIndex > 0 && /[A-Za-z0-9_/.?&-]/.test(line[hashIndex - 1] ?? "")) {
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
		const line = lines[idx] ?? "";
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

		for (const match of line.matchAll(COLOR_ATTRIBUTE_RE)) {
			const name = (match[1] ?? "").toLowerCase();
			if (CSS_NAMED_COLORS.has(name)) {
				violations.push(
					`${relPath}:${lineNumber}: named CSS color "${match[1]}" is forbidden; ${TOKEN_HINT}`,
				);
			}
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
	return walkFiles(dir, isRawColorsCheckedFile);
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

	failIfNoFilesChecked("check-raw-colors", files.length);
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
