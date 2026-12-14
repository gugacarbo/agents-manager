import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";

export type BumpLevel = "major" | "minor" | "patch";

export type ParsedCommit = {
	hash: string;
	subject: string;
	body: string;
};

export type ReleaseAnalysis = {
	currentVersion: string;
	nextVersion: string | null;
	bump: BumpLevel | null;
	notes: string;
};

// Type is case-insensitive ("Feat:"/"FIX:"); empty scope `feat():` and the
// wildcard scope `feat(*):` are accepted and normalized to "no scope".
const HEADER_PATTERN = /^([A-Za-z]+)(?:\(([^)]*)\))?(!)?:\s+(.+)$/;

// A footer line starts with a trailer token ("Reviewed-by:", "Refs #12").
// `BREAKING CHANGE` / `BREAKING-CHANGE` are the only tokens with a space.
const FOOTER_LINE_PATTERN =
	/^(BREAKING[ -]CHANGE|[A-Za-z][A-Za-z0-9-]*)(: | #|\s+#)/i;

/**
 * Returns the leading run of footer-like lines of the final paragraph of
 * a commit body (blank lines are kept: only the paragraph after the last
 * blank line counts, so a `BREAKING CHANGE:` in an earlier paragraph can
 * never be joined to a later trailer paragraph). A leading `BREAKING
 * CHANGE:` line counts even when prose follows it in the same paragraph
 * (its value may wrap), but a `BREAKING CHANGE:` preceded by prose in the
 * final paragraph — or in any earlier paragraph — does not.
 */
export function trailerBlock(body: string): string[] {
	const trimmed = body.trim();
	if (!trimmed) {
		return [];
	}
	const lines = trimmed.split(/\r?\n/);
	let paragraphStart = 0;
	for (let i = lines.length - 1; i >= 0; i -= 1) {
		if ((lines[i] ?? "").trim() === "") {
			paragraphStart = i + 1;
			break;
		}
	}
	const block: string[] = [];
	for (let i = paragraphStart; i < lines.length; i += 1) {
		const line = lines[i] ?? "";
		if (!FOOTER_LINE_PATTERN.test(line)) {
			break;
		}
		block.push(line);
	}
	return block;
}

export function hasBreakingFooter(body: string): boolean {
	return trailerBlock(body).some((line) => /^BREAKING[ -]CHANGE:/i.test(line));
}

export function parseSemver(version: string): [number, number, number] {
	const match = /^v?(\d+)\.(\d+)\.(\d+)$/.exec(version.trim());
	if (!match) {
		throw new Error(`Invalid semantic version: "${version}"`);
	}
	return [Number(match[1]), Number(match[2]), Number(match[3])];
}

export function bumpSemver(version: string, bump: BumpLevel): string {
	const [major, minor, patch] = parseSemver(version);
	if (bump === "major") {
		return `${major + 1}.0.0`;
	}
	if (bump === "minor") {
		return `${major}.${minor + 1}.0`;
	}
	return `${major}.${minor}.${patch + 1}`;
}

function higherBump(
	current: BumpLevel | null,
	candidate: BumpLevel,
): BumpLevel {
	const rank: Record<BumpLevel, number> = { patch: 1, minor: 2, major: 3 };
	if (!current || rank[candidate] > rank[current]) {
		return candidate;
	}
	return current;
}

export function analyzeCommits(
	currentVersion: string,
	commits: ParsedCommit[],
): ReleaseAnalysis {
	let bump: BumpLevel | null = null;
	const breaking: string[] = [];
	const features: string[] = [];
	const fixes: string[] = [];

	for (const commit of commits) {
		const subject = commit.subject.trim();
		const match = HEADER_PATTERN.exec(subject);
		if (!match) {
			continue;
		}
		const type = (match[1] ?? "").toLowerCase();
		const rawScope = (match[2] ?? "").trim();
		// Empty (`feat():`) and wildcard (`feat(*):`) scopes mean "no scope".
		const scope = rawScope === "" || rawScope === "*" ? undefined : rawScope;
		const hasBang = Boolean(match[3]);
		const description = (match[4] ?? "").trim();

		if (type === "chore" && scope?.toLowerCase() === "release") {
			continue;
		}

		const isBreaking = hasBang || hasBreakingFooter(commit.body);
		const prefix = scope ? `**${scope}:** ` : "";
		const shortHash = commit.hash.slice(0, 7);
		const line = `- ${prefix}${description} (${shortHash})`;

		if (isBreaking) {
			bump = higherBump(bump, "major");
			breaking.push(line);
		} else if (type === "feat") {
			bump = higherBump(bump, "minor");
			features.push(line);
		} else if (type === "fix" || type === "perf") {
			bump = higherBump(bump, "patch");
			fixes.push(line);
		}
	}

	if (!bump) {
		return {
			currentVersion,
			nextVersion: null,
			bump: null,
			notes: "",
		};
	}

	const nextVersion = bumpSemver(currentVersion, bump);
	const sections: string[] = [];
	if (breaking.length > 0) {
		sections.push(`### Breaking Changes\n\n${breaking.join("\n")}`);
	}
	if (features.length > 0) {
		sections.push(`### Features\n\n${features.join("\n")}`);
	}
	if (fixes.length > 0) {
		sections.push(`### Fixes & Improvements\n\n${fixes.join("\n")}`);
	}

	return {
		currentVersion,
		nextVersion,
		bump,
		notes: sections.join("\n\n"),
	};
}

export function updateVersionFiles(
	rootDir: string,
	nextVersion: string,
	options: { regenerateLockfile?: boolean } = {},
): void {
	const packageJsonPath = path.join(rootDir, "package.json");
	const packageJson = fs.readFileSync(packageJsonPath, "utf8");
	const updatedPackageJson = packageJson.replace(
		/("version"\s*:\s*")[^"]+(")/,
		`$1${nextVersion}$2`,
	);
	if (updatedPackageJson === packageJson) {
		throw new Error("Could not update version in package.json");
	}
	fs.writeFileSync(packageJsonPath, updatedPackageJson, "utf8");

	const tauriConfPath = path.join(rootDir, "src-tauri", "tauri.conf.json");
	const tauriConf = fs.readFileSync(tauriConfPath, "utf8");
	const updatedTauriConf = tauriConf.replace(
		/("version"\s*:\s*")[^"]+(")/,
		`$1${nextVersion}$2`,
	);
	if (updatedTauriConf === tauriConf) {
		throw new Error("Could not update version in src-tauri/tauri.conf.json");
	}
	fs.writeFileSync(tauriConfPath, updatedTauriConf, "utf8");

	const cargoTomlPath = path.join(rootDir, "Cargo.toml");
	const cargoToml = fs.readFileSync(cargoTomlPath, "utf8");
	const updatedCargoToml = cargoToml.replace(
		/(\[workspace\.package\][\s\S]*?\nversion\s*=\s*")[^"]+(")/,
		`$1${nextVersion}$2`,
	);
	if (updatedCargoToml === cargoToml) {
		throw new Error("Could not update workspace version in Cargo.toml");
	}
	fs.writeFileSync(cargoTomlPath, updatedCargoToml, "utf8");

	if (options.regenerateLockfile) {
		// Keep Cargo.lock in sync with the bumped workspace version; without
		// this the lockfile stays behind (e.g. stuck at an older release) and
		// `--locked` builds break.
		execFileSync("cargo", ["update", "--workspace"], {
			cwd: rootDir,
			stdio: "inherit",
		});
	}
}

export function isStrictReleaseTag(tag: string): boolean {
	return /^v\d+\.\d+\.\d+$/.test(tag.trim());
}

/**
 * Picks the highest strict `vX.Y.Z` tag from a candidate list. Callers must
 * pass only tags merged into HEAD (`git tag --merged HEAD`) so a stray
 * manual/prerelease/high tag elsewhere never becomes the release base.
 */
export function selectLatestAncestorTag(tags: string[]): string | null {
	const valid = tags.map((tag) => tag.trim()).filter(isStrictReleaseTag);
	valid.sort((a, b) => {
		const [aMajor, aMinor, aPatch] = parseSemver(a);
		const [bMajor, bMinor, bPatch] = parseSemver(b);
		return bMajor - aMajor || bMinor - aMinor || bPatch - aPatch;
	});
	return valid[0] ?? null;
}

function readLatestAncestorTag(rootDir: string): string | null {
	const output = execFileSync(
		"git",
		["tag", "--merged", "HEAD", "--sort=-v:refname"],
		{ cwd: rootDir, encoding: "utf8" },
	);
	return selectLatestAncestorTag(output.split("\n"));
}

export type FileVersions = {
	packageJson: string;
	tauriConf: string;
	cargoToml: string;
};

export function readFileVersions(rootDir: string): FileVersions {
	const pkg = JSON.parse(
		fs.readFileSync(path.join(rootDir, "package.json"), "utf8"),
	) as { version?: string };
	if (!pkg.version) {
		throw new Error("Missing version field in package.json");
	}
	const tauriConf = JSON.parse(
		fs.readFileSync(path.join(rootDir, "src-tauri", "tauri.conf.json"), "utf8"),
	) as { version?: string };
	if (!tauriConf.version) {
		throw new Error("Missing version field in src-tauri/tauri.conf.json");
	}
	const cargoToml = fs.readFileSync(path.join(rootDir, "Cargo.toml"), "utf8");
	const cargoMatch =
		/\[workspace\.package\][\s\S]*?\nversion\s*=\s*"([^"]+)"/.exec(cargoToml);
	if (!cargoMatch?.[1]) {
		throw new Error("Missing workspace version in Cargo.toml");
	}
	return {
		packageJson: pkg.version,
		tauriConf: tauriConf.version,
		cargoToml: cargoMatch[1],
	};
}

/**
 * Aborts when the latest ancestor tag disagrees with the version files (a
 * manual bump without a tag, or a tag without a bump, must never silently
 * rebase the next release onto the wrong version).
 */
export function assertReleaseTagMatchesFiles(
	latestTag: string | null,
	versions: FileVersions,
): void {
	const unique = new Set([
		versions.packageJson,
		versions.tauriConf,
		versions.cargoToml,
	]);
	if (unique.size !== 1) {
		throw new Error(
			`Version files disagree (package.json=${versions.packageJson}, tauri.conf.json=${versions.tauriConf}, Cargo.toml=${versions.cargoToml}); aborting release computation.`,
		);
	}
	if (latestTag) {
		const tagVersion = latestTag.replace(/^v/, "");
		if (tagVersion !== versions.packageJson) {
			throw new Error(
				`Latest ancestor tag ${latestTag} does not match version files (${versions.packageJson}); aborting release computation.`,
			);
		}
	}
}

function readCommitsSince(rootDir: string, tag: string | null): ParsedCommit[] {
	const range = tag ? `${tag}..HEAD` : "HEAD";
	const raw = execFileSync(
		"git",
		["log", range, "--format=%H%x1f%s%x1f%b%x1e"],
		{ cwd: rootDir, encoding: "utf8" },
	);
	return raw
		.split("\x1e")
		.map((entry) => entry.trim())
		.filter((entry) => entry.length > 0)
		.map((entry) => {
			const [hash = "", subject = "", body = ""] = entry.split("\x1f");
			return { hash: hash.trim(), subject: subject.trim(), body: body.trim() };
		});
}

function readCurrentVersion(rootDir: string, latestTag: string | null): string {
	const versions = readFileVersions(rootDir);
	assertReleaseTagMatchesFiles(latestTag, versions);
	return versions.packageJson;
}

function main(): void {
	const args = process.argv.slice(2);
	const apply = args.includes("--apply");
	const githubOutputIndex = args.indexOf("--github-output");
	const githubOutputPath =
		githubOutputIndex >= 0 ? args[githubOutputIndex + 1] : undefined;
	const notesFileIndex = args.indexOf("--notes-file");
	const notesFilePath =
		notesFileIndex >= 0 ? args[notesFileIndex + 1] : undefined;

	const rootDir = process.cwd();
	const latestTag = readLatestAncestorTag(rootDir);
	const currentVersion = readCurrentVersion(rootDir, latestTag);
	const commits = readCommitsSince(rootDir, latestTag);
	const analysis = analyzeCommits(currentVersion, commits);

	if (apply && analysis.nextVersion) {
		updateVersionFiles(rootDir, analysis.nextVersion, {
			regenerateLockfile: true,
		});
	}

	if (notesFilePath && analysis.nextVersion) {
		fs.writeFileSync(notesFilePath, `${analysis.notes}\n`, "utf8");
	}

	if (githubOutputPath) {
		const lines = [
			`should_release=${analysis.nextVersion ? "true" : "false"}`,
			`current_version=${analysis.currentVersion}`,
			`version=${analysis.nextVersion ?? ""}`,
			`tag=${analysis.nextVersion ? `v${analysis.nextVersion}` : ""}`,
		];
		fs.appendFileSync(githubOutputPath, `${lines.join("\n")}\n`, "utf8");
	}

	console.log(
		JSON.stringify(
			{
				latestTag,
				shouldRelease: Boolean(analysis.nextVersion),
				currentVersion: analysis.currentVersion,
				nextVersion: analysis.nextVersion,
				bump: analysis.bump,
			},
			null,
			2,
		),
	);
}

if (import.meta.main) {
	main();
}
