import fs from "node:fs";
import path from "node:path";

import { failIfNoFilesChecked, ROOT, walkFiles } from "./lib";

const SCOPES = ["src/components", "src/features", "src/lib"];
const SHADCN_DIR = "src/components/ui";
// Closed, flat set: the path-scoped guards (style drift, raw colors, CSS vars, story
// coverage, UI catalog) enumerate exactly these folders and their direct files; a new or
// nested folder would silently escape them.
const COMPONENT_DIRS = ["patterns", "shell", "ui", "widgets"];
const KEBAB_CASE = /^[a-z0-9]+(-[a-z0-9]+)*$/;
const PASCAL_CASE = /^[A-Z][A-Za-z0-9]*$/;
const TSX_SUFFIX = /(?:\.(?:stories|test))?\.tsx$/;
const TS_SUFFIX = /(?:\.(?:stories|test))?\.ts$/;

function isShadcnPath(relPath: string): boolean {
	return relPath === SHADCN_DIR || relPath.startsWith(`${SHADCN_DIR}/`);
}

export function namingViolation(
	relPath: string,
	hasTsSibling: boolean,
	isDirectory = false,
): string | undefined {
	const scope = SCOPES.find((dir) => relPath.startsWith(`${dir}/`));
	if (!scope || isShadcnPath(relPath)) {
		return undefined;
	}

	const parts = relPath.slice(scope.length + 1).split("/");
	const fileName = isDirectory ? undefined : parts.pop();
	const invalidDir = parts.find((part) => !KEBAB_CASE.test(part));
	if (invalidDir) {
		return `${relPath}: directory "${invalidDir}" must use kebab-case.`;
	}
	if (scope === "src/components" && isDirectory) {
		if (parts.length > 1) {
			return `${relPath}: src/components folders are flat; keep files directly inside ${parts[0]}.`;
		}
		if (!COMPONENT_DIRS.includes(parts[0] ?? "")) {
			return `${relPath}: unexpected folder in src/components; use ${COMPONENT_DIRS.join(", ")}.`;
		}
	}
	if (scope === "src/components" && parts.length === 0) {
		return `${relPath}: files belong inside one of ${COMPONENT_DIRS.join(", ")}; src/components/ holds folders only.`;
	}
	if (!fileName) {
		return undefined;
	}

	if (scope !== "src/lib" && fileName.endsWith(".tsx")) {
		const base = fileName.replace(TSX_SUFFIX, "");
		const pattern = hasTsSibling ? KEBAB_CASE : PASCAL_CASE;
		const convention = hasTsSibling ? "kebab-case" : "PascalCase";
		return pattern.test(base)
			? undefined
			: `${relPath}: TSX base name must use ${convention}.`;
	}

	if (
		fileName.endsWith(".ts") &&
		fileName !== "index.ts" &&
		!fileName.endsWith(".d.ts") &&
		!KEBAB_CASE.test(fileName.replace(TS_SUFFIX, ""))
	) {
		return `${relPath}: TypeScript base name must use kebab-case.`;
	}
	return undefined;
}

export function hasTsSibling(
	fileNames: ReadonlySet<string>,
	fileName: string,
): boolean {
	return (
		fileName.endsWith(".tsx") &&
		fileNames.has(`${fileName.replace(TSX_SUFFIX, "")}.ts`)
	);
}

function collectViolations(dir: string): string[] {
	if (!fs.existsSync(path.join(ROOT, dir))) {
		return [];
	}

	const entries = fs.readdirSync(path.join(ROOT, dir), { withFileTypes: true });
	const fileNames = new Set(
		entries.filter((entry) => entry.isFile()).map((entry) => entry.name),
	);
	const violations: string[] = [];
	for (const entry of entries) {
		const relPath = `${dir}/${entry.name}`;
		if (isShadcnPath(relPath) || (!entry.isDirectory() && !entry.isFile())) {
			continue;
		}
		const violation = namingViolation(
			relPath,
			hasTsSibling(fileNames, entry.name),
			entry.isDirectory(),
		);
		if (violation) {
			violations.push(violation);
		} else if (entry.isDirectory()) {
			violations.push(...collectViolations(relPath));
		}
	}
	return violations;
}

function main(): void {
	failIfNoFilesChecked(
		"check-naming-conventions",
		SCOPES.flatMap((dir) => walkFiles(path.join(ROOT, dir))).length,
	);
	const violations = SCOPES.flatMap(collectViolations).sort();
	if (violations.length > 0) {
		for (const violation of violations) {
			console.error(violation);
		}
		process.exit(1);
	}
	console.log("check-naming-conventions: ok");
}

if (import.meta.main) {
	main();
}
