import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { describe, expect, it } from "vitest";
import {
	analyzeCommits,
	bumpSemver,
	updateVersionFiles,
} from "./compute-release";

describe("compute-release", () => {
	it("bumps patch, minor, and major versions cleanly", () => {
		expect(bumpSemver("0.1.0", "patch")).toBe("0.1.1");
		expect(bumpSemver("0.1.4", "minor")).toBe("0.2.0");
		expect(bumpSemver("1.2.3", "major")).toBe("2.0.0");
	});

	it("returns no release for non-releaseable commits", () => {
		const result = analyzeCommits("0.1.0", [
			{ hash: "aaaaaaa", subject: "docs: update readme", body: "" },
			{ hash: "bbbbbbb", subject: "chore(release): v0.1.0", body: "" },
			{ hash: "ccccccc", subject: "test: add unit tests", body: "" },
		]);
		expect(result.nextVersion).toBeNull();
		expect(result.bump).toBeNull();
	});

	it("selects the highest bump level across commits and builds release notes", () => {
		const result = analyzeCommits("0.1.0", [
			{ hash: "1111111", subject: "fix(tray): align popover", body: "" },
			{ hash: "2222222", subject: "feat(updater): add auto-update", body: "" },
		]);
		expect(result.bump).toBe("minor");
		expect(result.nextVersion).toBe("0.2.0");
		expect(result.notes).toContain("### Features");
		expect(result.notes).toContain("**updater:** add auto-update (2222222)");
		expect(result.notes).toContain("### Fixes & Improvements");
		expect(result.notes).toContain("**tray:** align popover (1111111)");
	});

	it("treats bang headers and BREAKING CHANGE footers as major bumps", () => {
		const result = analyzeCommits("0.2.0", [
			{
				hash: "3333333",
				subject: "feat!: drop legacy config format",
				body: "",
			},
		]);
		expect(result.bump).toBe("major");
		expect(result.nextVersion).toBe("1.0.0");
		expect(result.notes).toContain("### Breaking Changes");
	});

	it("updates package.json, Cargo.toml, and src-tauri/tauri.conf.json", () => {
		const tempDir = fs.mkdtempSync(path.join(os.tmpdir(), "release-test-"));
		fs.mkdirSync(path.join(tempDir, "src-tauri"), { recursive: true });
		fs.writeFileSync(
			path.join(tempDir, "package.json"),
			'{\n\t"name": "agents-manager",\n\t"version": "0.1.0"\n}\n',
		);
		fs.writeFileSync(
			path.join(tempDir, "Cargo.toml"),
			'[workspace]\nmembers = ["src-tauri"]\n\n[workspace.package]\nedition = "2024"\nversion = "0.1.0"\n',
		);
		fs.writeFileSync(
			path.join(tempDir, "src-tauri", "tauri.conf.json"),
			'{\n  "productName": "agents-manager",\n  "version": "0.1.0"\n}\n',
		);

		updateVersionFiles(tempDir, "0.2.0");

		expect(
			fs.readFileSync(path.join(tempDir, "package.json"), "utf8"),
		).toContain('"version": "0.2.0"');
		expect(fs.readFileSync(path.join(tempDir, "Cargo.toml"), "utf8")).toContain(
			'version = "0.2.0"',
		);
		expect(
			fs.readFileSync(
				path.join(tempDir, "src-tauri", "tauri.conf.json"),
				"utf8",
			),
		).toContain('"version": "0.2.0"');

		fs.rmSync(tempDir, { recursive: true, force: true });
	});
});
