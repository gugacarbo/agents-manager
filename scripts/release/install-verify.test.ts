import { execFileSync, spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { afterEach, beforeEach, describe, expect, it } from "vitest";

const INSTALLER = path.resolve("install.sh");
// Only these are visible to the installer, so a system minisign never leaks in.
const TOOLS = [
	"base64",
	"bash",
	"cat",
	"chmod",
	"cp",
	"grep",
	"head",
	"mkdir",
	"mktemp",
	"mv",
	"rm",
	"sed",
];
const ASSET = "agents-manager_1.0.0_amd64.AppImage";
const URL_BASE = `https://example.invalid/${ASSET}`;

let dir: string;
let bin: string;

function fakeBin(name: string, body: string): void {
	fs.writeFileSync(path.join(bin, name), `#!/usr/bin/env bash\n${body}\n`, {
		mode: 0o755,
	});
}

// Behaves like `minisign -V -Q`: prints the verified trusted comment.
function fakeMinisign(file = ASSET, version = "1.0.0"): void {
	fakeBin(
		"minisign",
		`printf 'timestamp:1\\tfile:%s\\tversion:%s\\n' '${file}' '${version}'`,
	);
}

function install(extra: Record<string, string> = {}, args: string[] = []) {
	const result = spawnSync(
		"bash",
		[INSTALLER, "--dir", `${dir}/install`, ...args],
		{ encoding: "utf8", env: { PATH: bin, HOME: dir, ...extra } },
	);
	return {
		status: result.status,
		output: `${result.stdout}${result.stderr}`,
		installed: fs.existsSync(`${dir}/install/agents-manager`),
	};
}

beforeEach(() => {
	dir = fs.mkdtempSync(path.join(os.tmpdir(), "install-"));
	bin = path.join(dir, "bin");
	fs.mkdirSync(bin);
	for (const tool of TOOLS) {
		const found = execFileSync("bash", ["-c", `command -v ${tool}`], {
			encoding: "utf8",
		}).trim();
		fs.symlinkSync(found, path.join(bin, tool));
	}
	fakeBin("uname", '[[ "$1" == -s ]] && echo Linux || echo x86_64');
	fakeBin(
		"curl",
		`out=""; url=""
while [[ $# -gt 0 ]]; do
  case "$1" in -o) out="$2"; shift ;; https://*) url="$1" ;; esac
  shift
done
case "$url" in
  */releases/latest | */releases/tags/*) echo '{"tag_name": "v1.0.0", "browser_download_url": "${URL_BASE}"}' ;;
  *.sig) echo c2lnbmF0dXJl > "$out" ;;
  *) echo package > "$out" ;;
esac`,
	);
});

afterEach(() => {
	fs.rmSync(dir, { recursive: true, force: true });
});

// The installer's Linux path; macOS shells are not exercised here.
describe.skipIf(process.platform !== "linux")("install.sh signature", () => {
	it("embeds the same public key as the Tauri updater", () => {
		const conf = JSON.parse(
			fs.readFileSync("src-tauri/tauri.conf.json", "utf8"),
		);
		expect(fs.readFileSync(INSTALLER, "utf8")).toContain(
			`UPDATER_PUBKEY="${conf.plugins.updater.pubkey}"`,
		);
	});

	it("installs a package whose signature verifies", () => {
		fakeMinisign();
		const result = install();
		expect(result.output).toContain("Signature verified.");
		expect(result.installed).toBe(true);
	});

	it("installs nothing when verification fails", () => {
		fakeBin("minisign", "exit 1");
		const result = install();
		expect(result.status).not.toBe(0);
		expect(result.output).toContain("verification FAILED");
		expect(result.installed).toBe(false);
	});

	it("says the package is unverified without minisign", () => {
		const result = install();
		expect(result.output).toContain("signature NOT verified");
		expect(result.installed).toBe(true);
	});

	it("aborts without minisign when a signature is required", () => {
		const result = install({ AGENTS_MANAGER_REQUIRE_SIGNATURE: "1" });
		expect(result.status).not.toBe(0);
		expect(result.installed).toBe(false);
	});

	it.each([
		["another file", "agents-manager_1.0.0_amd64.deb", "1.0.0"],
		["another version", ASSET, "0.9.0"],
	])("rejects a signature made for %s", (_, file, version) => {
		fakeMinisign(file, version);
		const result = install();
		expect(result.status).not.toBe(0);
		expect(result.output).toContain("Signature was made for");
		expect(result.installed).toBe(false);
	});

	it("holds the release to the requested --version", () => {
		fakeMinisign();
		const result = install({}, ["--version", "v0.9.0"]);
		expect(result.output).toContain("not 0.9.0");
		expect(result.installed).toBe(false);
	});

	describe("with a local package", () => {
		const local = () => {
			const file = path.join(dir, ASSET);
			fs.writeFileSync(file, "package");
			return file;
		};
		const required = (file: string) =>
			install({
				AGENTS_MANAGER_LOCAL_ASSET: file,
				AGENTS_MANAGER_REQUIRE_SIGNATURE: "1",
			});

		it("installs it unchecked by default", () => {
			const result = install({ AGENTS_MANAGER_LOCAL_ASSET: local() });
			expect(result.output).toContain("signature not checked");
			expect(result.installed).toBe(true);
		});

		it("aborts when a required signature is missing", () => {
			fakeMinisign();
			const result = required(local());
			expect(result.status).not.toBe(0);
			expect(result.installed).toBe(false);
		});

		it("installs it when the .sig next to it verifies", () => {
			fakeMinisign();
			const file = local();
			fs.writeFileSync(`${file}.sig`, "c2lnbmF0dXJl");
			const result = required(file);
			expect(result.output).toContain("Signature verified.");
			expect(result.installed).toBe(true);
		});
	});
});
