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
const URL_BASE = "https://example.invalid/agents-manager_1.0.0_amd64.AppImage";

let dir: string;
let bin: string;

function fakeBin(name: string, body: string): void {
	fs.writeFileSync(path.join(bin, name), `#!/usr/bin/env bash\n${body}\n`, {
		mode: 0o755,
	});
}

function install(extra: Record<string, string> = {}) {
	const result = spawnSync("bash", [INSTALLER, "--dir", `${dir}/install`], {
		encoding: "utf8",
		env: { PATH: bin, HOME: dir, ...extra },
	});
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
  */releases/latest) echo '{"tag_name": "v1.0.0", "browser_download_url": "${URL_BASE}"}' ;;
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
		fakeBin("minisign", "exit 0");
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
});
