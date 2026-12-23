import { execFileSync, spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import {
	buildManifest,
	collectAssets,
	releaseAssets,
	signAssets,
} from "./release-assets";

const SCRIPTS = path.resolve("scripts/release");
const TAURI = path.resolve("node_modules/@tauri-apps/cli/tauri.js");
const VERSION = "1.2.3";

let dir: string;
let downloads: string;
let assetsDir: string;

function writePackages(): void {
	for (const { build, source } of releaseAssets(VERSION)) {
		const target = path.join(downloads, `unsigned-${build}`);
		fs.mkdirSync(target, { recursive: true });
		fs.writeFileSync(path.join(target, source), `${build}/${source}`);
	}
}

beforeEach(() => {
	dir = fs.mkdtempSync(path.join(os.tmpdir(), "release-assets-"));
	downloads = path.join(dir, "unsigned");
	assetsDir = path.join(dir, "assets");
	writePackages();
});

afterEach(() => {
	fs.rmSync(dir, { recursive: true, force: true });
});

describe("collectAssets", () => {
	it("copies every package under its release name", () => {
		collectAssets(VERSION, downloads, assetsDir);
		expect(fs.readdirSync(assetsDir).sort()).toEqual([
			"agents-manager-1.2.3-1.x86_64.rpm",
			"agents-manager_1.2.3_aarch64.dmg",
			"agents-manager_1.2.3_amd64.AppImage",
			"agents-manager_1.2.3_amd64.deb",
			"agents-manager_1.2.3_x64.dmg",
			"agents-manager_aarch64.app.tar.gz",
			"agents-manager_x64.app.tar.gz",
		]);
		expect(
			fs.readFileSync(
				path.join(assetsDir, "agents-manager_x64.app.tar.gz"),
				"utf8",
			),
		).toBe("darwin-x86_64/agents-manager.app.tar.gz");
	});

	it("rejects a missing package", () => {
		fs.rmSync(
			path.join(downloads, "unsigned-darwin-aarch64/agents-manager.app.tar.gz"),
		);
		expect(() => collectAssets(VERSION, downloads, assetsDir)).toThrow(
			/Missing: unsigned-darwin-aarch64\/agents-manager\.app\.tar\.gz/,
		);
	});

	it("rejects packages of another version", () => {
		expect(() => collectAssets("1.2.4", downloads, assetsDir)).toThrow(
			/Unexpected: .*1\.2\.3/,
		);
	});

	it("rejects an extra file and a link", () => {
		const extra = path.join(downloads, "unsigned-linux-x86_64/latest.json");
		fs.writeFileSync(extra, "{}");
		expect(() => collectAssets(VERSION, downloads, assetsDir)).toThrow(
			/Unexpected: unsigned-linux-x86_64\/latest\.json/,
		);
		fs.rmSync(extra);
		fs.symlinkSync("/etc/hostname", extra);
		expect(() => collectAssets(VERSION, downloads, assetsDir)).toThrow(
			/Not a regular file/,
		);
	});
});

describe("buildManifest", () => {
	it("serves every updater platform with its signature and public URL", () => {
		collectAssets(VERSION, downloads, assetsDir);
		for (const { name, platforms } of releaseAssets(VERSION)) {
			if (platforms.length > 0) {
				fs.writeFileSync(path.join(assetsDir, `${name}.sig`), `sig ${name}\n`);
			}
		}
		const manifest = buildManifest(VERSION, assetsDir, "notes", "o/r");
		expect(manifest.version).toBe(VERSION);
		expect(manifest.notes).toBe("notes");
		expect(Object.keys(manifest.platforms).sort()).toEqual([
			"darwin-aarch64",
			"darwin-aarch64-app",
			"darwin-x86_64",
			"darwin-x86_64-app",
			"linux-x86_64",
			"linux-x86_64-appimage",
			"linux-x86_64-deb",
			"linux-x86_64-rpm",
		]);
		expect(manifest.platforms["darwin-x86_64"]).toEqual({
			signature: "sig agents-manager_x64.app.tar.gz",
			url: "https://github.com/o/r/releases/download/v1.2.3/agents-manager_x64.app.tar.gz",
		});
	});

	it("fails without a signature", () => {
		collectAssets(VERSION, downloads, assetsDir);
		expect(() => buildManifest(VERSION, assetsDir, "notes", "o/r")).toThrow();
	});
});

describe("signAssets", () => {
	const saved = { ...process.env };
	afterEach(() => {
		process.env = { ...saved };
	});

	it("signs updater packages with the file name and version", () => {
		const key = path.join(dir, "throwaway.key");
		execFileSync(
			process.execPath,
			[TAURI, "signer", "generate", "--ci", "-p", "test", "-w", key],
			{ stdio: "ignore" },
		);
		process.env.TAURI_SIGNING_PRIVATE_KEY = fs.readFileSync(key, "utf8");
		process.env.TAURI_SIGNING_PRIVATE_KEY_PASSWORD = "test";
		collectAssets(VERSION, downloads, assetsDir);
		signAssets(VERSION, assetsDir);
		for (const { name, platforms } of releaseAssets(VERSION)) {
			const sig = path.join(assetsDir, `${name}.sig`);
			expect(fs.existsSync(sig)).toBe(platforms.length > 0);
			if (platforms.length === 0) continue;
			const text = Buffer.from(fs.readFileSync(sig, "utf8"), "base64");
			expect(text.toString("utf8")).toContain(
				`\tfile:${name}\tversion:${VERSION}\n`,
			);
		}
	});

	it("fails without a usable key", () => {
		process.env.TAURI_SIGNING_PRIVATE_KEY = "not a key";
		collectAssets(VERSION, downloads, assetsDir);
		expect(() => signAssets(VERSION, assetsDir)).toThrow(/Could not sign/);
	});
});

describe("command line", () => {
	it("refuses a version that is not a release", () => {
		const result = spawnSync(
			"bun",
			[path.join(SCRIPTS, "release-assets.ts"), "sign", "main", assetsDir],
			{ encoding: "utf8" },
		);
		expect(result.status).toBe(1);
		expect(result.stderr).toContain("::error::Usage");
	});
});
