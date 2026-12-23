import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

/**
 * Repository root derived from this module's location (not `process.cwd()`),
 * so guards keep working — and never silently scan an empty tree — when
 * invoked from a different working directory.
 */
export const ROOT = path.resolve(
	path.dirname(fileURLToPath(import.meta.url)),
	"..",
	"..",
);

/** Fails the guard when it collected files but the count is zero (false-green). */
export function failIfNoFilesChecked(guardName: string, count: number): void {
	if (count === 0) {
		console.error(
			`${guardName}: no files checked (ROOT=${ROOT}); refusing to pass over an empty tree.`,
		);
		process.exit(1);
	}
}

export function toPosix(filePath: string): string {
	return filePath.split(path.sep).join("/");
}

export function countLines(content: string): number {
	if (content.length === 0) {
		return 0;
	}
	return content.replace(/\r?\n$/, "").split(/\r?\n/).length;
}

/**
 * Blanks `/* *\/` and `//` comments while keeping line numbers stable. Comment markers inside
 * string or template literals (e.g. `"https://..."`) are kept, so code after them is still checked.
 * Template literals may nest: `${...}` opens code that can hold further literals, and the template
 * resumes after its closing brace.
 */
export function stripCommentsPreservingLines(source: string): string {
	type Frame =
		| { kind: "string"; quote: string }
		| { kind: "interpolation"; depth: number };
	const stack: Frame[] = [];
	let out = "";
	let i = 0;
	while (i < source.length) {
		const ch = source[i] ?? "";
		const next = source[i + 1];
		const top = stack[stack.length - 1];
		if (top?.kind === "string") {
			if (ch === "\\") {
				out += ch + (next ?? "");
				i += 2;
				continue;
			}
			if (top.quote === "`" && ch === "$" && next === "{") {
				stack.push({ kind: "interpolation", depth: 0 });
				out += "${";
				i += 2;
				continue;
			}
			if (ch === top.quote || (ch === "\n" && top.quote !== "`")) {
				stack.pop();
			}
			out += ch;
			i++;
			continue;
		}
		if (ch === '"' || ch === "'" || ch === "`") {
			stack.push({ kind: "string", quote: ch });
			out += ch;
			i++;
			continue;
		}
		if (ch === "/" && next === "/") {
			while (i < source.length && source[i] !== "\n") {
				i++;
			}
			continue;
		}
		if (ch === "/" && next === "*") {
			const end = source.indexOf("*/", i + 2);
			const stop = end === -1 ? source.length : end + 2;
			out += source.slice(i, stop).replace(/[^\n]/g, " ");
			i = stop;
			continue;
		}
		if (top?.kind === "interpolation") {
			if (ch === "{") {
				top.depth++;
			} else if (ch === "}") {
				if (top.depth === 0) {
					stack.pop();
				} else {
					top.depth--;
				}
			}
		}
		out += ch;
		i++;
	}
	return out;
}

/**
 * Recursively lists files under `dir` (absolute paths, sorted) whose repo-relative POSIX
 * path satisfies `include`. `skipDir` receives the absolute directory path and prunes it.
 */
export function walkFiles(
	dir: string,
	include: (relPath: string) => boolean = () => true,
	skipDir: (absDir: string) => boolean = () => false,
): string[] {
	if (!fs.existsSync(dir)) {
		return [];
	}
	const results: string[] = [];
	for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
		const fullPath = path.join(dir, entry.name);
		if (entry.isDirectory()) {
			if (!skipDir(fullPath)) {
				results.push(...walkFiles(fullPath, include, skipDir));
			}
		} else if (entry.isFile()) {
			if (include(toPosix(path.relative(ROOT, fullPath)))) {
				results.push(fullPath);
			}
		}
	}
	return results.sort();
}
