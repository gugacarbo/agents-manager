import { execFileSync, spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { afterEach, beforeEach, describe, expect, it } from "vitest";

const SCRIPTS = path.resolve("scripts/release");

let dir: string;
let repo: string;

function git(...args: string[]): string {
	return execFileSync(
		"git",
		["-c", "user.name=t", "-c", "user.email=t@example.invalid", ...args],
		{ cwd: repo, encoding: "utf8" },
	).trim();
}

function commit(subject: string): string {
	git("commit", "--allow-empty", "--no-verify", "-m", subject);
	return git("rev-parse", "HEAD");
}

function fakeBin(name: string, body: string): void {
	const file = path.join(dir, "bin", name);
	fs.writeFileSync(file, `#!/usr/bin/env bash\n${body}\n`, { mode: 0o755 });
}

function env(extra: Record<string, string>) {
	return {
		PATH: `${path.join(dir, "bin")}:${process.env.PATH}`,
		HOME: dir,
		...extra,
	};
}

function resolve(releaseSha: string, tag: string, shouldRelease = "true") {
	const output = path.join(dir, "output");
	const notes = path.join(dir, "notes.md");
	fs.writeFileSync(output, "");
	fs.writeFileSync(notes, "### Features\n\n- thing\n");
	const result = spawnSync(
		"bash",
		[path.join(SCRIPTS, "resolve-release.sh"), notes],
		{
			cwd: repo,
			encoding: "utf8",
			env: env({
				RELEASE_SHA: releaseSha,
				SHOULD_RELEASE: shouldRelease,
				TAG: tag,
				GITHUB_OUTPUT: output,
			}),
		},
	);
	const written = fs.readFileSync(output, "utf8");
	return {
		status: result.status,
		mode: /^mode=(\w+)$/m.exec(written)?.[1],
		output: written,
	};
}

beforeEach(() => {
	dir = fs.mkdtempSync(path.join(os.tmpdir(), "release-"));
	repo = path.join(dir, "repo");
	fs.mkdirSync(repo);
	fs.mkdirSync(path.join(dir, "bin"));
	git("init", "-q");
	fakeBin("gh", 'echo "release not found" >&2; exit 1');
});

afterEach(() => {
	fs.rmSync(dir, { recursive: true, force: true });
});

describe("resolve-release.sh", () => {
	it("starts a new release and exports the notes", () => {
		const sha = commit("feat: a");
		const result = resolve(sha, "v0.2.0");
		expect(result.mode).toBe("new");
		expect(result.output).toContain("should_release=true");
		expect(result.output).toContain("- thing");
	});

	it("does nothing without releasable commits", () => {
		const result = resolve(commit("chore: a"), "", "false");
		expect(result.mode).toBe("none");
		expect(result.output).toContain("should_release=false");
	});

	it("resumes an unpublished release tagged for the same commit", () => {
		const sha = commit("feat: a");
		commit("chore(release): v0.2.0 [skip ci]");
		git("tag", "v0.2.0");
		expect(resolve(sha, "v0.2.0").mode).toBe("resume");
		fakeBin("gh", "echo true");
		expect(resolve(sha, "v0.2.0").mode).toBe("resume");
	});

	it("does not resume a draft once a newer release is tagged", () => {
		const sha = commit("feat: a");
		commit("chore(release): v0.2.0 [skip ci]");
		git("tag", "v0.2.0");
		commit("fix: b");
		commit("chore(release): v0.10.0 [skip ci]");
		git("tag", "v0.10.0");
		fakeBin("gh", "echo true");
		expect(resolve(sha, "v0.2.0").mode).toBe("none");
	});

	it("skips a release that is already published", () => {
		const sha = commit("feat: a");
		commit("chore(release): v0.2.0 [skip ci]");
		git("tag", "v0.2.0");
		fakeBin("gh", "echo false");
		expect(resolve(sha, "v0.2.0").mode).toBe("none");
	});

	it("skips a commit already covered by a newer release", () => {
		const older = commit("feat: a");
		commit("feat: b");
		commit("chore(release): v0.2.0 [skip ci]");
		git("tag", "v0.2.0");
		expect(resolve(older, "v0.2.0").mode).toBe("none");
		expect(resolve(older, "v0.1.1").mode).toBe("none");
	});

	it("fails when the release state cannot be read", () => {
		const sha = commit("feat: a");
		commit("chore(release): v0.2.0 [skip ci]");
		git("tag", "v0.2.0");
		fakeBin("gh", 'echo "HTTP 502" >&2; exit 1');
		expect(resolve(sha, "v0.2.0").status).not.toBe(0);
	});

	it("fails when the tag belongs to unrelated history", () => {
		commit("feat: a");
		git("tag", "v0.2.0");
		git("checkout", "-q", "--orphan", "other");
		expect(resolve(commit("feat: b"), "v0.2.0").status).not.toBe(0);
	});
});

describe("newest-release-tag.sh", () => {
	const newest = (tags: string) =>
		spawnSync("bash", [path.join(SCRIPTS, "newest-release-tag.sh")], {
			input: tags,
			encoding: "utf8",
		});

	it("compares versions numerically and ignores other tags", () => {
		expect(
			newest("v0.9.0\nv0.10.0\nv0.2.0\nv1.0.0-rc.1\nnightly\n").stdout,
		).toBe("v0.10.0\n");
	});

	it("prints nothing without release tags", () => {
		const result = newest("nightly\n");
		expect(result.status).toBe(0);
		expect(result.stdout).toBe("");
	});
});

describe("tauri-bundle-only.sh", () => {
	const run = (...args: string[]) =>
		spawnSync("bash", [path.join(SCRIPTS, "tauri-bundle-only.sh"), ...args], {
			encoding: "utf8",
			env: env({}),
		});

	it("turns build into bundle and drops the cargo arguments", () => {
		fakeBin("bunx", 'echo "$@"');
		const result = run("build", "--target", "x86_64-apple-darwin", "--", "-v");
		expect(result.stdout.trim()).toBe(
			"tauri bundle --ci --target x86_64-apple-darwin",
		);
		expect(run("build").stdout.trim()).toBe("tauri bundle --ci");
	});

	it("rejects any other command", () => {
		expect(run("dev").status).not.toBe(0);
	});
});
