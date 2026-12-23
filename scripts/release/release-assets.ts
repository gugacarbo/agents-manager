/**
 * Turns the unsigned packages of the release build jobs into release assets.
 * Runs in the `sign` job of release.yml, the only one that signs packages.
 *
 * Usage: bun scripts/release/release-assets.ts <command> <version> ...
 *   collect  <version> <downloads> <assets>  check the packages, copy them under their release name
 *   sign     <version> <assets>              write a .sig next to every updater package
 *   manifest <version> <assets>              write latest.json from the .sig files
 *
 * The packages come from jobs that run third-party build code, so they are only
 * read as data here: nothing from them is executed, and any missing or
 * unexpected file stops the release.
 */
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";

const APP = "agents-manager";
/** Prefix of the workflow artifacts uploaded by the build jobs. */
const ARTIFACT_PREFIX = "unsigned-";
/** Run by path: `node_modules/.bin/tauri` could belong to another package. */
const TAURI_CLI = "node_modules/@tauri-apps/cli/tauri.js";

export interface ReleaseAsset {
	/** Build job (`matrix.artifact`) that produced the file. */
	build: string;
	/** File name written by the Tauri bundler. */
	source: string;
	/** File name in the GitHub release. */
	name: string;
	/** latest.json entries served by this file; empty when it is not signed. */
	platforms: string[];
}

export function releaseAssets(version: string): ReleaseAsset[] {
	const linux = (name: string, platforms: string[]): ReleaseAsset => ({
		build: "linux-x86_64",
		source: name,
		name,
		platforms,
	});
	const macos = (arch: string, target: string): ReleaseAsset[] => {
		const dmg = `${APP}_${version}_${arch}.dmg`;
		return [
			{ build: target, source: dmg, name: dmg, platforms: [] },
			{
				build: target,
				source: `${APP}.app.tar.gz`,
				// Both architectures produce the same name.
				name: `${APP}_${arch}.app.tar.gz`,
				platforms: [target, `${target}-app`],
			},
		];
	};
	return [
		linux(`${APP}_${version}_amd64.AppImage`, [
			"linux-x86_64",
			"linux-x86_64-appimage",
		]),
		linux(`${APP}_${version}_amd64.deb`, ["linux-x86_64-deb"]),
		linux(`${APP}-${version}-1.x86_64.rpm`, ["linux-x86_64-rpm"]),
		...macos("aarch64", "darwin-aarch64"),
		...macos("x64", "darwin-x86_64"),
	];
}

export function collectAssets(
	version: string,
	downloads: string,
	assetsDir: string,
): void {
	const assets = releaseAssets(version);
	const expected = assets
		.map(({ build, source }) => `${ARTIFACT_PREFIX}${build}/${source}`)
		.sort();
	const found = fs
		.readdirSync(downloads, { recursive: true, withFileTypes: true })
		.filter((entry) => !entry.isDirectory())
		.map((entry) => {
			const file = path.join(entry.parentPath, entry.name);
			if (!entry.isFile()) {
				throw new Error(`Not a regular file: ${file}`);
			}
			return path.relative(downloads, file);
		})
		.sort();
	const missing = expected.filter((file) => !found.includes(file));
	const unexpected = found.filter((file) => !expected.includes(file));
	if (missing.length > 0 || unexpected.length > 0) {
		throw new Error(
			`Build packages do not match the release. Missing: ${missing.join(", ") || "none"}. Unexpected: ${unexpected.join(", ") || "none"}.`,
		);
	}
	fs.mkdirSync(assetsDir, { recursive: true });
	for (const { build, source, name } of assets) {
		fs.copyFileSync(
			path.join(downloads, `${ARTIFACT_PREFIX}${build}`, source),
			path.join(assetsDir, name),
			fs.constants.COPYFILE_EXCL,
		);
	}
}

/** Same signature as `tauri bundle` writes, including the version it binds. */
export function signAssets(version: string, assetsDir: string): void {
	for (const { name, platforms } of releaseAssets(version)) {
		if (platforms.length === 0) continue;
		const file = path.join(assetsDir, name);
		const result = spawnSync(
			process.execPath,
			[TAURI_CLI, "signer", "sign", "--app-version", version, file],
			{ stdio: ["ignore", "inherit", "inherit"] },
		);
		if (result.status !== 0 || !fs.existsSync(`${file}.sig`)) {
			throw new Error(`Could not sign ${name}.`);
		}
	}
}

export function buildManifest(
	version: string,
	assetsDir: string,
	notes: string,
	repository: string,
	now = new Date(),
) {
	const platforms: Record<string, { signature: string; url: string }> = {};
	for (const asset of releaseAssets(version)) {
		if (asset.platforms.length === 0) continue;
		const signature = fs
			.readFileSync(path.join(assetsDir, `${asset.name}.sig`), "utf8")
			.trim();
		if (!signature) {
			throw new Error(`Empty signature for ${asset.name}.`);
		}
		const url = `https://github.com/${repository}/releases/download/v${version}/${asset.name}`;
		for (const platform of asset.platforms) {
			platforms[platform] = { signature, url };
		}
	}
	return { version, notes, pub_date: now.toISOString(), platforms };
}

function main([command, rawVersion, ...dirs]: string[]): void {
	const version = (rawVersion ?? "").replace(/^v/, "");
	const [first, second] = dirs;
	if (!/^\d+\.\d+\.\d+$/.test(version) || !first) {
		throw new Error(
			"Usage: release-assets.ts <collect|sign|manifest> <version> <dir...>",
		);
	}
	if (command === "collect" && second) {
		collectAssets(version, first, second);
	} else if (command === "sign") {
		signAssets(version, first);
	} else if (command === "manifest") {
		const { RELEASE_NOTES: notes, GITHUB_REPOSITORY: repository } = process.env;
		if (!notes?.trim() || !repository) {
			throw new Error("RELEASE_NOTES and GITHUB_REPOSITORY are required.");
		}
		const manifest = buildManifest(version, first, notes, repository);
		fs.writeFileSync(
			path.join(first, "latest.json"),
			JSON.stringify(manifest, null, 2),
		);
	} else {
		throw new Error(`Unknown or incomplete command: ${command}`);
	}
}

if (import.meta.main) {
	try {
		main(process.argv.slice(2));
	} catch (err) {
		console.error(
			`::error::${err instanceof Error ? err.message : String(err)}`,
		);
		process.exit(1);
	}
}
