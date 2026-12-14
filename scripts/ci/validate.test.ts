import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";
import {
	changedCargoCrates,
	GUARD_SCRIPTS,
	guardRegistrationDrift,
	parityMissingWarning,
	shouldRunFullVitestSuite,
} from "./validate";

describe("changedCargoCrates", () => {
	it("maps changed paths to their crates", () => {
		expect(changedCargoCrates(["crates/core/src/lib.rs"])).toEqual([
			"agents-manager-core",
		]);
		expect(
			changedCargoCrates([
				"src/lib/ipc/tray.ts",
				"crates/remote/src/ssh.rs",
				"crates/remote/tests/x.rs",
			]),
		).toEqual(["agents-manager-remote"]);
		expect(changedCargoCrates(["src-tauri/src/lib.rs"])).toEqual([
			"agents-manager",
		]);
	});

	it("uses the workspace sentinel for root manifest changes", () => {
		expect(changedCargoCrates(["Cargo.toml"])).toEqual(["--workspace"]);
		expect(changedCargoCrates(["Cargo.lock"])).toEqual(["--workspace"]);
	});

	it("returns nothing for non-rust changes", () => {
		expect(changedCargoCrates(["src/App.tsx", "docs/x.md"])).toEqual([]);
	});
});

describe("guard registration meta-check", () => {
	it("registers every guard script present in scripts/guards/", () => {
		const guardsDir = path.join(
			path.dirname(fileURLToPath(import.meta.url)),
			"..",
			"guards",
		);
		const diskGuardFiles = fs
			.readdirSync(guardsDir)
			.filter(
				(file) =>
					file.startsWith("check-") &&
					file.endsWith(".ts") &&
					!file.endsWith(".test.ts"),
			)
			.sort();
		const drift = guardRegistrationDrift(GUARD_SCRIPTS, diskGuardFiles);
		expect(drift.unregistered).toEqual([]);
		expect(drift.missing).toEqual([]);
	});

	it("flags unregistered and missing guard scripts", () => {
		const drift = guardRegistrationDrift(
			["scripts/guards/check-a.ts", "scripts/guards/check-gone.ts"],
			["check-a.ts", "check-new.ts"],
		);
		expect(drift.unregistered).toEqual(["check-new.ts"]);
		expect(drift.missing).toEqual(["check-gone.ts"]);
	});
});

describe("parityMissingWarning", () => {
	it("names missing tools in a prominent banner and stays empty when none miss", () => {
		expect(parityMissingWarning([])).toBe("");
		const warning = parityMissingWarning(["shellcheck", "cargo-deny"]);
		expect(warning).toContain("WARNING: LOCAL CI-PARITY CHECKS SKIPPED");
		expect(warning).toContain("shellcheck");
		expect(warning).toContain("cargo-deny");
		expect(warning).toContain("still run in CI");
	});
});

describe("shouldRunFullVitestSuite", () => {
	const zeroTests = "No affected test files found, exiting with code 0";

	it("runs the full suite when commits exist but --changed matched nothing", () => {
		expect(shouldRunFullVitestSuite(zeroTests, 3)).toBe(true);
		expect(shouldRunFullVitestSuite(zeroTests, null)).toBe(true);
	});

	it("does not force the suite when tests ran or the range is empty", () => {
		expect(shouldRunFullVitestSuite(zeroTests, 0)).toBe(false);
		expect(shouldRunFullVitestSuite("Test Files 2 passed", 3)).toBe(false);
	});
});
