import { spawnSync } from "node:child_process";
import path from "node:path";

const UI_GUARD_SCRIPTS = [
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

const GUARD_SCRIPTS = [
	"scripts/guards/check-feature-boundaries.ts",
	...UI_GUARD_SCRIPTS,
	"scripts/guards/check-tanstack-conventions.ts",
	"scripts/guards/check-rust-file-size.ts",
];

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

function hasCommand(command: string): boolean {
	return spawnSync(command, ["--version"], { stdio: "ignore" }).status === 0;
}

/** Runs a step that CI enforces, but only when its tool is installed locally. */
function runCiParityStep(
	label: string,
	tool: string,
	command: string,
	args: string[],
): boolean {
	if (!hasCommand(tool)) {
		console.warn(`\n==> ${label}: skipped (${tool} not installed; CI runs it)`);
		return true;
	}
	return runStep(label, command, args);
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
	const tsTestStep: [string, string, string[]] = changedBase
		? [
				`vitest run --changed ${changedBase}`,
				"bunx",
				["vitest", "run", "--changed", changedBase],
			]
		: ["bun run test:ts", "bun", ["run", "test:ts"]];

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
		tsTestStep,
	];

	for (const [label, command, args] of trailingSteps) {
		if (!runStep(label, command, args)) {
			return false;
		}
	}

	return true;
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
	const parityOk =
		runCiParityStep("shellcheck", "shellcheck", "shellcheck", [
			"install.sh",
			"scripts/install-smoke.sh",
			"extras/gnome-extension/install.sh",
		]) &&
		runCiParityStep("cargo deny check", "cargo-deny", "cargo", [
			"deny",
			"check",
		]) &&
		runCiParityStep("cargo machete", "cargo-machete", "cargo", ["machete"]);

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

main();
