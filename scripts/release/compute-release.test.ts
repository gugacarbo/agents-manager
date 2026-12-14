import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { describe, expect, it } from "vitest";
import {
	analyzeCommits,
	assertReleaseTagMatchesFiles,
	bumpSemver,
	isStrictReleaseTag,
	readFileVersions,
	selectLatestAncestorTag,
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

	it("treats a BREAKING CHANGE footer in the trailer block as major", () => {
		const footer = analyzeCommits("0.2.0", [
			{
				hash: "4444444",
				subject: "feat(api): drop v1 endpoints",
				body: "Removes the legacy endpoints.\n\nBREAKING CHANGE: v1 endpoints removed",
			},
		]);
		expect(footer.bump).toBe("major");
		const hyphenFooter = analyzeCommits("0.2.0", [
			{
				hash: "5555555",
				subject: "fix(api): change payload shape",
				body: "Details.\n\nReviewed-by: Ada\nBREAKING-CHANGE: payload shape changed\nRefs: #42",
			},
		]);
		expect(hyphenFooter.bump).toBe("major");
	});

	it("accepts a leading BREAKING CHANGE footer whose value wraps into prose", () => {
		const result = analyzeCommits("0.2.0", [
			{
				hash: "1212121",
				subject: "feat(api): drop v1 endpoints",
				body: "BREAKING CHANGE: api removed\nPlease update all callers.",
			},
		]);
		expect(result.bump).toBe("major");
	});

	it("does not treat BREAKING CHANGE after prose or in an earlier paragraph as breaking", () => {
		const afterProse = analyzeCommits("0.2.0", [
			{
				hash: "3434343",
				subject: "feat(docs): show a footer example",
				body: "For example:\nBREAKING CHANGE: example only",
			},
		]);
		expect(afterProse.bump).toBe("minor");
		const earlierParagraph = analyzeCommits("0.2.0", [
			{
				hash: "5656565",
				subject: "feat(docs): show a footer example",
				body: "BREAKING CHANGE: example in prose\n\nReviewed-by: Ada",
			},
		]);
		expect(earlierParagraph.bump).toBe("minor");
	});

	it("does not treat BREAKING CHANGE cited in prose as breaking", () => {
		const result = analyzeCommits("0.2.0", [
			{
				hash: "6666666",
				subject: "feat(docs): document the footer convention",
				body: "Contributors may add a BREAKING CHANGE: footer to force a major bump.\n\nThis paragraph explains the BREAKING CHANGE: syntax in prose.",
			},
			{
				hash: "7777777",
				subject: "fix: cite the format then continue prose",
				body: "BREAKING CHANGE: described here as an example.\n\nFollowed by ordinary prose, not trailers.",
			},
		]);
		expect(result.bump).toBe("minor");
		expect(result.notes).not.toContain("### Breaking Changes");
	});

	it("normalizes type case and accepts empty and wildcard scopes", () => {
		const result = analyzeCommits("0.2.0", [
			{ hash: "8888888", subject: "Feat: add import wizard", body: "" },
			{ hash: "9999999", subject: "FIX(): repair tray icon", body: "" },
			{ hash: "aaaaaaa", subject: "fix(*): repair tray icon", body: "" },
			{ hash: "bbbbbbb", subject: "FEAT(ui)!: redesign panel", body: "" },
		]);
		expect(result.bump).toBe("major");
		expect(result.notes).toContain("### Features\n\n- add import wizard");
		expect(result.notes).toContain("### Breaking Changes");
		expect(result.notes).toContain("**ui:** redesign panel (bbbbbbb)");
		const minorOnly = analyzeCommits("0.2.0", [
			{ hash: "ccccccc", subject: "Feat(): add import wizard", body: "" },
			{ hash: "ddddddd", subject: "fix(*): repair tray icon", body: "" },
		]);
		expect(minorOnly.bump).toBe("minor");
		expect(minorOnly.notes).toContain("- add import wizard (ccccccc)");
		expect(minorOnly.notes).not.toContain("**");
	});

	it("accepts only strict vX.Y.Z tags as release bases", () => {
		expect(isStrictReleaseTag("v1.2.3")).toBe(true);
		expect(isStrictReleaseTag("v1.2.3-beta.1")).toBe(false);
		expect(isStrictReleaseTag("v1.2.3.4")).toBe(false);
		expect(isStrictReleaseTag("release-1.2.3")).toBe(false);
		expect(
			selectLatestAncestorTag(["v0.9.0", "v1.2.3-beta.1", "v1.2.3", "v0.10.0"]),
		).toBe("v1.2.3");
		expect(selectLatestAncestorTag([])).toBeNull();
		// Prerelease/malformed tags among candidates are ignored by select,
		// even when they would sort higher than every strict tag.
		expect(
			selectLatestAncestorTag([
				"v9.9.9-beta.1",
				"v1.2.3.4",
				"v2.0",
				"not-a-version",
				" v0.5.0 ",
			]),
		).toBe("v0.5.0");
		expect(
			selectLatestAncestorTag(["v1.0.0-alpha", "v1.0.0.1", "v1.0+build"]),
		).toBeNull();
	});

	it("aborts when the ancestor tag disagrees with the version files", () => {
		const versions = {
			packageJson: "0.2.0",
			tauriConf: "0.2.0",
			cargoToml: "0.2.0",
		};
		expect(() => assertReleaseTagMatchesFiles("v0.1.0", versions)).toThrow(
			/does not match/,
		);
		expect(() =>
			assertReleaseTagMatchesFiles("v0.2.0", {
				...versions,
				cargoToml: "0.1.0",
			}),
		).toThrow(/disagree/);
		expect(() =>
			assertReleaseTagMatchesFiles("v0.2.0", versions),
		).not.toThrow();
		expect(() => assertReleaseTagMatchesFiles(null, versions)).not.toThrow();
	});

	it("reads version files from a fixture tree", () => {
		const tempDir = fs.mkdtempSync(path.join(os.tmpdir(), "release-test-"));
		fs.mkdirSync(path.join(tempDir, "src-tauri"), { recursive: true });
		fs.writeFileSync(
			path.join(tempDir, "package.json"),
			'{"name": "x", "version": "0.3.1"}',
		);
		fs.writeFileSync(
			path.join(tempDir, "Cargo.toml"),
			'[workspace.package]\nversion = "0.3.1"\n',
		);
		fs.writeFileSync(
			path.join(tempDir, "src-tauri", "tauri.conf.json"),
			'{"version": "0.3.1"}',
		);
		expect(readFileVersions(tempDir)).toEqual({
			packageJson: "0.3.1",
			tauriConf: "0.3.1",
			cargoToml: "0.3.1",
		});
		fs.rmSync(tempDir, { recursive: true, force: true });
	});

	it("regenerates Cargo.lock when asked (fixture workspace)", {
		skip: spawnSync("cargo", ["--version"]).status !== 0,
	}, () => {
		const tempDir = fs.mkdtempSync(path.join(os.tmpdir(), "release-lock-"));
		fs.mkdirSync(path.join(tempDir, "src-tauri"), { recursive: true });
		fs.mkdirSync(path.join(tempDir, "src"), { recursive: true });
		fs.writeFileSync(path.join(tempDir, "src", "lib.rs"), "");
		fs.writeFileSync(
			path.join(tempDir, "package.json"),
			'{\n\t"name": "x",\n\t"version": "0.1.0"\n}\n',
		);
		fs.writeFileSync(
			path.join(tempDir, "Cargo.toml"),
			'[package]\nname = "fixture-rel"\nversion.workspace = true\nedition = "2021"\n\n[workspace]\nmembers = ["."]\n\n[workspace.package]\nversion = "0.1.0"\n',
		);
		fs.writeFileSync(
			path.join(tempDir, "src-tauri", "tauri.conf.json"),
			'{\n  "productName": "x",\n  "version": "0.1.0"\n}\n',
		);
		updateVersionFiles(tempDir, "0.2.0", { regenerateLockfile: true });
		const lock = fs.readFileSync(path.join(tempDir, "Cargo.lock"), "utf8");
		expect(lock).toContain('name = "fixture-rel"');
		expect(lock).toContain('version = "0.2.0"');
		fs.rmSync(tempDir, { recursive: true, force: true });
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
