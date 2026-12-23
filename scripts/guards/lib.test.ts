import { execFileSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { describe, expect, it } from "vitest";
import { ROOT, stripCommentsPreservingLines } from "./lib";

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

describe("stripCommentsPreservingLines", () => {
	it("keeps code after a URL with // inside a string", () => {
		const out = stripCommentsPreservingLines(
			'fetch("http://x"); bg = "red-500"; // note',
		);
		expect(out).toContain('bg = "red-500";');
		expect(out).not.toContain("note");
	});
	it("removes line and block comments while keeping line numbers", () => {
		const out = stripCommentsPreservingLines("a // gone\n/* x\ny */ b");
		expect(out.split("\n")).toHaveLength(3);
		expect(out).not.toContain("gone");
		expect(out).toContain("b");
	});
	it("does not treat comment markers inside template literals as comments", () => {
		expect(stripCommentsPreservingLines("`https://a` + z // c")).toContain(
			"+ z",
		);
	});
});
