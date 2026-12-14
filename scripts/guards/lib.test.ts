import { execFileSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { describe, expect, it } from "vitest";
import { ROOT } from "./lib";

describe("guard ROOT", () => {
	it("resolves to the repository root regardless of cwd", () => {
		expect(fs.existsSync(path.join(ROOT, "package.json"))).toBe(true);
		expect(fs.existsSync(path.join(ROOT, "scripts", "guards", "lib.ts"))).toBe(
			true,
		);
	});

	it("runs a guard from a foreign cwd instead of scanning an empty tree", {
		timeout: 30_000,
	}, () => {
		const guard = path.join(
			ROOT,
			"scripts",
			"guards",
			"check-css-var-usage.ts",
		);
		const output = execFileSync("bun", [guard], {
			cwd: os.tmpdir(),
			encoding: "utf8",
		});
		expect(output).toContain("ok (");
		expect(output).not.toContain("(0 files checked)");
	});
});
