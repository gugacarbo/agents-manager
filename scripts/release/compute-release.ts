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

const HEADER_PATTERN = /^([a-z]+)(?:\(([^)]+)\))?(!)?:\s+(.+)$/;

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
		const type = match[1];
		const scope = match[2];
		const hasBang = Boolean(match[3]);
		const description = (match[4] ?? "").trim();

		if (type === "chore" && scope === "release") {
			continue;
		}

		const isBreaking =
			hasBang || /^BREAKING[ -]CHANGE:/m.test(commit.body.trim());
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

export function updateVersionFiles(rootDir: string, nextVersion: string): void {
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
}

function readLatestSemverTag(rootDir: string): string | null {
	const output = execFileSync(
		"git",
		["tag", "--list", "v[0-9]*.[0-9]*.[0-9]*", "--sort=-v:refname"],
		{ cwd: rootDir, encoding: "utf8" },
	).trim();
	const first = output.split("\n").find((line) => line.trim().length > 0);
	return first ? first.trim() : null;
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
	if (latestTag) {
		return latestTag.replace(/^v/, "");
	}
	const pkg = JSON.parse(
		fs.readFileSync(path.join(rootDir, "package.json"), "utf8"),
	) as { version?: string };
	if (!pkg.version) {
		throw new Error("Missing version field in package.json");
	}
	return pkg.version;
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
	const latestTag = readLatestSemverTag(rootDir);
	const currentVersion = readCurrentVersion(rootDir, latestTag);
	const commits = readCommitsSince(rootDir, latestTag);
	const analysis = analyzeCommits(currentVersion, commits);

	if (apply && analysis.nextVersion) {
		updateVersionFiles(rootDir, analysis.nextVersion);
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
