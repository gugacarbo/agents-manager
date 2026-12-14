import { spawnSync } from "node:child_process";
import path from "node:path";

export const UI_GUARD_SCRIPTS = [
	"scripts/guards/check-component-size.ts",
	"scripts/guards/check-style-drift.ts",
	"scripts/guards/check-raw-colors.ts",
	"scripts/guards/check-css-var-usage.ts",
	"scripts/guards/check-css-files.ts",
	"scripts/guards/check-ui-conventions.ts",
	"scripts/guards/check-story-coverage.ts",
	"scripts/guards/check-naming-conventions.ts",
	"scripts/guards/check-design-system.ts",
	"scripts/guards/check-i18n-conventions.ts",
];

export const GUARD_SCRIPTS = [
	"scripts/guards/check-feature-boundaries.ts",
	"scripts/guards/check-capabilities.ts",
	...UI_GUARD_SCRIPTS,
	"scripts/guards/check-tanstack-conventions.ts",
	"scripts/guards/check-rust-file-size.ts",
];

/**
 * Guard scripts present on disk but missing from the registered list (and
 * vice versa). A new guard file that nobody registers here must fail the
 * meta-check instead of silently never running in CI.
 */
export function guardRegistrationDrift(
	registeredScripts: readonly string[],
	diskGuardFiles: readonly string[],
): { unregistered: string[]; missing: string[] } {
	const registered = new Set(
		registeredScripts.map((script) => path.basename(script)),
	);
	const onDisk = new Set(diskGuardFiles);
	return {
		unregistered: [...onDisk].filter((file) => !registered.has(file)).sort(),
		missing: [...registered].filter((file) => !onDisk.has(file)).sort(),
	};
}

function runStep(label: string, command: string, args: string[]): boolean {
	console.log(`\n==> ${label}`);
	const result = spawnSync(command, args, {
		cwd: process.cwd(),
		stdio: "inherit",
		env: process.env,
	});
	if (result.error) {
		console.error(`Failed to run "${label}": ${result.error.message}`);
		return false;
	}
	return result.status === 0;
}

function hasCommand(command: string, args: string[] = ["--version"]): boolean {
	return spawnSync(command, args, { stdio: "ignore" }).status === 0;
}

export type ParityStepResult = {
	label: string;
	tool: string;
	status: "passed" | "failed" | "missing";
};

/** Prominent banner naming every CI-parity tool that could not run locally. */
export function parityMissingWarning(missingTools: readonly string[]): string {
	if (missingTools.length === 0) {
		return "";
	}
	return [
		"",
		"=".repeat(72),
		"WARNING: LOCAL CI-PARITY CHECKS SKIPPED (tool not installed):",
		...missingTools.map((tool) => `  - ${tool}`),
		"These checks still run in CI; a green local run does NOT cover them.",
		"=".repeat(72),
	].join("\n");
}

/**
 * Runs a step that CI enforces, but only when its tool is installed locally.
 * A missing tool is reported (never silently passed over) and every other
 * available step still runs — there is no short-circuit on failure/missing.
 */
function runCiParityStep(
	label: string,
	tool: string,
	probeCommand: string,
	probeArgs: string[],
	command: string,
	args: string[],
): ParityStepResult {
	if (!hasCommand(probeCommand, probeArgs)) {
		console.warn(
			`\n==> ${label}: SKIPPED — ${tool} not installed locally (CI runs it)`,
		);
		return { label, tool, status: "missing" };
	}
	const ok = runStep(label, command, args);
	return { label, tool, status: ok ? "passed" : "failed" };
}

const CARGO_CRATE_BY_PATH: Array<[string, string]> = [
	["crates/claude-accounts/", "agents-manager-claude-accounts"],
	["crates/adapters/", "agents-manager-adapters"],
	["crates/core/", "agents-manager-core"],
	["crates/remote/", "agents-manager-remote"],
	["src-tauri/", "agents-manager"],
];

/**
 * Maps changed paths to the Cargo packages whose tests should run in the
 * fast profile. A root manifest/lockfile change has workspace-wide blast
 * radius, represented by the `"--workspace"` sentinel.
 */
export function changedCargoCrates(changedFiles: string[]): string[] {
	const crates = new Set<string>();
	for (const file of changedFiles) {
		if (file === "Cargo.toml" || file === "Cargo.lock") {
			return ["--workspace"];
		}
		for (const [prefix, crate] of CARGO_CRATE_BY_PATH) {
			if (file.startsWith(prefix)) {
				crates.add(crate);
			}
		}
	}
	return [...crates].sort();
}

/** True when `--changed` matched zero tests despite commits in the range. */
export function shouldRunFullVitestSuite(
	output: string,
	commitCount: number | null,
): boolean {
	if (!output.includes("No affected test files found")) {
		return false;
	}
	return commitCount === null || commitCount > 0;
}

function countCommitsInRange(base: string): number | null {
	const result = spawnSync("git", ["rev-list", "--count", `${base}..HEAD`], {
		encoding: "utf8",
	});
	if (result.status !== 0) {
		return null;
	}
	const count = Number.parseInt(result.stdout.trim(), 10);
	return Number.isFinite(count) ? count : null;
}

function changedFilesSince(base: string): string[] | null {
	const result = spawnSync("git", ["diff", "--name-only", base], {
		encoding: "utf8",
	});
	if (result.status !== 0) {
		return null;
	}
	return result.stdout
		.split("\n")
		.map((line) => line.trim())
		.filter(Boolean);
}

function runChangedCargoTests(base: string): boolean {
	console.log("\n==> cargo test (changed crates)");
	const files = changedFilesSince(base);
	if (files === null) {
		console.warn(
			`Could not list changed files against "${base}"; falling back to the workspace.`,
		);
		return runStep("cargo test --workspace", "cargo", ["test", "--workspace"]);
	}
	const hasRustChanges = files.some(
		(file) =>
			file.endsWith(".rs") ||
			file.endsWith("Cargo.toml") ||
			file === "Cargo.lock",
	);
	if (!hasRustChanges) {
		console.log("No Rust changes; skipping cargo test in fast profile.");
		return true;
	}
	const crates = changedCargoCrates(files);
	if (crates.includes("--workspace") || crates.length === 0) {
		return runStep("cargo test --workspace", "cargo", ["test", "--workspace"]);
	}
	for (const crate of crates) {
		if (!runStep(`cargo test -p ${crate}`, "cargo", ["test", "-p", crate])) {
			return false;
		}
	}
	return true;
}

function runChangedVitest(base: string): boolean {
	console.log(`\n==> vitest run --changed ${base}`);
	const result = spawnSync("bunx", ["vitest", "run", "--changed", base], {
		encoding: "utf8",
		maxBuffer: 64 * 1024 * 1024,
	});
	const output = `${result.stdout ?? ""}${result.stderr ?? ""}`;
	if (output) {
		process.stdout.write(output.endsWith("\n") ? output : `${output}\n`);
	}
	if (result.error) {
		console.error(`Failed to run vitest --changed: ${result.error.message}`);
		return false;
	}
	if (result.status !== 0) {
		return false;
	}
	if (shouldRunFullVitestSuite(output, countCommitsInRange(base))) {
		console.warn(
			"vitest --changed matched no tests but the range has commits; running the full TS suite instead of passing with zero tests.",
		);
		return runStep("bun run test:ts", "bun", ["run", "test:ts"]);
	}
	return true;
}

function runGuardSet(scripts: readonly string[]): boolean {
	const failed: string[] = [];
	for (const script of scripts) {
		const name = path.basename(script, ".ts");
		if (!runStep(name, "bun", [script])) {
			failed.push(script);
		}
	}
	if (failed.length > 0) {
		console.error(`\nFailed guards (${failed.length}):`);
		for (const script of failed) {
			console.error(`- ${script}`);
		}
		return false;
	}
	return true;
}

function runGuards(): boolean {
	return runGuardSet(GUARD_SCRIPTS);
}

function runFast(): boolean {
	const changedBase = process.env.VALIDATE_CHANGED_BASE?.trim();

	const steps: Array<[string, string, string[]]> = [
		["python3 scripts/docs-check", "python3", ["scripts/docs-check"]],
		["bun run check", "bun", ["run", "check"]],
	];

	for (const [label, command, args] of steps) {
		if (!runStep(label, command, args)) {
			return false;
		}
	}

	if (!runGuards()) {
		return false;
	}

	const trailingSteps: Array<[string, string, string[]]> = [
		["bun run spell", "bun", ["run", "spell"]],
		["bun run knip", "bun", ["run", "knip"]],
	];

	for (const [label, command, args] of trailingSteps) {
		if (!runStep(label, command, args)) {
			return false;
		}
	}

	if (changedBase) {
		if (!runChangedVitest(changedBase)) {
			return false;
		}
		return runChangedCargoTests(changedBase);
	}

	if (!runStep("bun run test:ts", "bun", ["run", "test:ts"])) {
		return false;
	}
	// No changed-base: the fast profile cannot narrow to changed crates, so
	// it runs the workspace Rust tests rather than skipping them.
	return runStep("cargo test --workspace", "cargo", ["test", "--workspace"]);
}

function runLocal(): boolean {
	if (!runFast()) {
		return false;
	}

	const localSteps: Array<[string, string, string[]]> = [
		["bun run format:check", "bun", ["run", "format:check"]],
		["bun run test", "bun", ["run", "test"]],
		["bun run build:web", "bun", ["run", "build:web"]],
		["bun run test:storybook", "bun", ["run", "test:storybook"]],
		["bun run test:e2e", "bun", ["run", "test:e2e"]],
	];

	for (const [label, command, args] of localSteps) {
		if (!runStep(label, command, args)) {
			return false;
		}
	}

	// Checks that CI enforces and the local gate would otherwise miss.
	// Array literal evaluates every step: no `&&` short-circuit, so a
	// failure (or a missing tool) never skips the remaining parity checks.
	const parityResults: ParityStepResult[] = [
		runCiParityStep(
			"shellcheck",
			"shellcheck",
			"shellcheck",
			["--version"],
			"shellcheck",
			[
				"install.sh",
				"scripts/install-smoke.sh",
				"extras/gnome-extension/install.sh",
			],
		),
		runCiParityStep(
			"cargo deny check",
			"cargo-deny",
			"cargo",
			["deny", "--version"],
			"cargo",
			["deny", "check"],
		),
		runCiParityStep(
			"cargo machete",
			"cargo-machete",
			"cargo",
			["machete", "--version"],
			"cargo",
			["machete"],
		),
	];

	const missingTools = parityResults
		.filter((result) => result.status === "missing")
		.map((result) => result.tool);
	const warning = parityMissingWarning(missingTools);
	if (warning) {
		console.warn(warning);
	}

	const parityOk = parityResults.every((result) => result.status !== "failed");
	return parityOk;
}

function main(): void {
	const profile = process.argv[2] ?? "local";
	let ok = false;

	switch (profile) {
		case "guards":
			ok = runGuards();
			break;
		case "guards:ui":
			ok = runGuardSet(UI_GUARD_SCRIPTS);
			break;
		case "fast":
			ok = runFast();
			break;
		case "local":
			ok = runLocal();
			break;
		default:
			console.error(
				`Unknown validation profile "${profile}". Expected one of: guards, guards:ui, fast, local.`,
			);
			process.exit(1);
	}

	if (!ok) {
		process.exit(1);
	}
}

if (import.meta.main) {
	main();
}
