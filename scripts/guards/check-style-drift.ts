import fs from "node:fs";
import path from "node:path";
import { failIfNoFilesChecked, ROOT, toPosix, walkFiles } from "./lib";

/** Any `style={...}` prop, including variables and expressions split across lines. */
const INLINE_STYLE_RE = /(?<![\w-])style\s*=\s*\{/g;
const RAW_BUTTON_RE = /<button\b/;

/**
 * Variant-selector prefixes whose `-[...]` argument is a selector, not an
 * arbitrary utility value (e.g. `data-[state=open]:bg-accent`,
 * `group-data-[state=collapsed]/sidebar:md:hidden`, `md:has-[section]:flex`).
 * `has-data-*` / `group-has-data-*` and peers are combinations of the listed
 * `has-`/`peer-` prefixes with `data-`/`aria-`.
 */
const VARIANT_SELECTOR_PREFIXES = new Set([
	"data",
	"aria",
	"group-data",
	"group-aria",
	"group-has",
	"group-has-data",
	"group-has-aria",
	"has",
	"has-data",
	"has-aria",
	"peer",
	"peer-data",
	"peer-aria",
	"supports",
	"nth",
	"nth-last",
	"nth-of-type",
	"nth-last-of-type",
	"group-nth",
	"group-nth-last",
	"peer-nth",
	"peer-nth-last",
	"in",
	"not",
]);

/**
 * Pontual allowlist for legitimate arbitrary values already in production
 * (checked files only; `src/components/ui/` is out of scope):
 * - `grid-cols-[minmax(...)]` in the quota layouts: track sizing with
 *   `minmax()` (including the `@2xl:` container variant) has no scale
 *   equivalent, so it stays confined to those two files.
 * - `animate-[settings-dialog-open_160ms_ease-out]` in the preferences
 *   dialog: references the `settings-dialog-open` keyframes defined in
 *   `src/index.css`; there is no token utility for that named animation.
 */
function isAllowlistedArbitraryValue(
	relPath: string,
	segment: string,
	value: string,
): boolean {
	if (
		(relPath === "src/components/patterns/AccountQuotaLayout.tsx" ||
			relPath === "src/features/app-settings/QuotaGaugePreview.tsx") &&
		segment === "grid-cols" &&
		value.startsWith("minmax(")
	) {
		return true;
	}
	if (
		relPath === "src/features/app-settings/AppPreferencesMenu.tsx" &&
		segment === "animate" &&
		value === "settings-dialog-open_160ms_ease-out"
	) {
		return true;
	}
	return false;
}

/**
 * Extra arbitrary forms that the generic `-[...]` scan cannot see, each with
 * a pontual allowlist for the one legitimate use already in production:
 * - arbitrary properties (`[mask-type:luminance]`, `[--foo:bar]`): only
 *   `[overflow-wrap:anywhere]` in ErrorState (long unbroken words).
 * - CSS-variable shorthand (`bg-(--brand)`): only `min-h-(--title-bar-height)`
 *   in DesktopTitleBar (native title-bar height var; same exception as
 *   check-css-var-usage).
 * - arbitrary opacity (`bg-red-500/[0.37]`): no current uses.
 */
const ARBITRARY_PROPERTY_RE = /(^|[\s"'`:])\[(-{0,2}[a-zA-Z][\w-]*):[^\]]*\]/g;
const CSS_VAR_SHORTHAND_RE = /\b[a-z][a-z-]*-\(--[a-zA-Z0-9_-]+\)/g;
const ARBITRARY_OPACITY_RE = /[\w%)]\/\[\d[^\]]*\]/g;

function findExtraArbitraryViolations(
	relPath: string,
	line: string,
	lineNumber: number,
): string[] {
	const violations: string[] = [];
	for (const match of line.matchAll(ARBITRARY_PROPERTY_RE)) {
		const fragment = match[0].trim();
		if (
			relPath === "src/components/patterns/ErrorState.tsx" &&
			fragment.includes("[overflow-wrap:anywhere]")
		) {
			continue;
		}
		violations.push(
			`${relPath}:${lineNumber}: arbitrary property "${fragment}" is forbidden; use semantic Tailwind classes.`,
		);
	}
	for (const match of line.matchAll(CSS_VAR_SHORTHAND_RE)) {
		if (
			relPath === "src/components/shell/DesktopTitleBar.tsx" &&
			match[0] === "min-h-(--title-bar-height)"
		) {
			continue;
		}
		violations.push(
			`${relPath}:${lineNumber}: CSS variable shorthand "${match[0]}" is forbidden; use semantic design tokens.`,
		);
	}
	for (const match of line.matchAll(ARBITRARY_OPACITY_RE)) {
		violations.push(
			`${relPath}:${lineNumber}: arbitrary opacity "${match[0]}" is forbidden; use design system tokens or scale classes.`,
		);
	}
	return violations;
}

function tokenBounds(
	line: string,
	start: number,
	end: number,
): { tokenStart: number; tokenEnd: number } {
	let tokenStart = start;
	while (tokenStart > 0 && !/[\s"'`]/.test(line[tokenStart - 1] ?? "")) {
		tokenStart--;
	}
	let tokenEnd = end;
	while (tokenEnd < line.length && !/[\s"'`]/.test(line[tokenEnd] ?? "")) {
		tokenEnd++;
	}
	return { tokenStart, tokenEnd };
}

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

	for (const match of content.matchAll(INLINE_STYLE_RE)) {
		const lineNumber = content.slice(0, match.index).split("\n").length;
		violations.push(
			`${relPath}:${lineNumber}: inline style={...} is forbidden; use semantic Tailwind classes.`,
		);
	}

	for (let idx = 0; idx < lines.length; idx++) {
		const line = lines[idx] ?? "";
		const lineNumber = idx + 1;

		// Generic arbitrary-value detection: every `-[...]` occurrence (any
		// utility prefix, responsive/state variants included), with balanced
		// brackets so nested selectors like `has-[>[data-slot=x]]:` parse.
		for (let i = 0; i < line.length - 1; i++) {
			if (line[i] !== "-" || line[i + 1] !== "[") {
				continue;
			}
			let depth = 0;
			let closeIndex = -1;
			for (let j = i + 1; j < line.length; j++) {
				if (line[j] === "[") {
					depth++;
				} else if (line[j] === "]") {
					depth--;
					if (depth === 0) {
						closeIndex = j;
						break;
					}
				}
			}
			if (closeIndex === -1) {
				break;
			}
			const value = line.slice(i + 2, closeIndex);
			const matchEnd = closeIndex + 1;
			const { tokenStart, tokenEnd } = tokenBounds(line, i, matchEnd);
			const prefix = line.slice(tokenStart, i);
			const segmentStart = prefix.lastIndexOf(":") + 1;
			const segment = prefix.slice(segmentStart);
			const suffix = line.slice(matchEnd, tokenEnd);

			// Variant selector (`data-[...]:`, `group-data-[...]/x:...`):
			// the bracketed part is a selector argument, not a value.
			const isVariantSuffix =
				suffix.startsWith(":") || /^\/[\w-]+:/.test(suffix);
			if (isVariantSuffix && VARIANT_SELECTOR_PREFIXES.has(segment)) {
				i = closeIndex;
				continue;
			}
			if (isAllowlistedArbitraryValue(relPath, segment, value)) {
				i = closeIndex;
				continue;
			}
			const fragment = line.slice(tokenStart + segmentStart, matchEnd);
			violations.push(
				`${relPath}:${lineNumber}: arbitrary Tailwind class "${fragment}" is forbidden; use design system tokens or scale classes.`,
			);
			i = closeIndex;
		}

		violations.push(...findExtraArbitraryViolations(relPath, line, lineNumber));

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
