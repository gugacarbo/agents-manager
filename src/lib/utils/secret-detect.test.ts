// cspell:ignore sêcret
import { existsSync, readFileSync } from "node:fs";
import { resolve } from "node:path";
import { describe, expect, it } from "vitest";
import { detectSecretSpans, maskContent } from "./editor-secrets";

const ref = (name: string) => `${"$"}{${name}}`;

function secrets(content: string) {
	const bytes = new TextEncoder().encode(content);
	return detectSecretSpans(content).map((span) =>
		new TextDecoder().decode(bytes.slice(span.startByte, span.endByte)),
	);
}

const cases: Array<[string, string, string[]]> = [
	[
		"env block mixing a reference and a literal",
		JSON.stringify({ env: { HOST: ref("HOST"), GITHUB_PAT: "ghp_abc" } }),
		["ghp_abc"],
	],
	[
		"flag followed by its value in args",
		JSON.stringify({ args: ["--api-key", "literal-value", "--port", "80"] }),
		["literal-value"],
	],
	[
		"inline assignment and header in args",
		JSON.stringify({
			args: ["--token=abc123", "-H", "Authorization: Bearer xyz"],
		}),
		["abc123", "Bearer xyz"],
	],
	[
		"key and password inside a URL",
		'{"url":"https://me:hunter2@host/mcp?apiKey=abc&page=2"}',
		["hunter2", "abc"],
	],
	[
		"codex http_headers table",
		'[mcp_servers.x.http_headers]\nX-Custom = "literal"\n',
		["literal"],
	],
	[
		"section header with a trailing comment",
		'[mcp_servers.x.env] # prod\nGITHUB_PAT = "literal"\n[other]\na = "b"\n',
		["literal"],
	],
	["inline table", 'env = { A = "one", B = "two" }\n', ["one", "two"]],
	[
		"names of variables and token counters",
		'bearer_token_env_var = "GITHUB_TOKEN"\nmax_output_tokens = 4096\n',
		[],
	],
	[
		"references only",
		JSON.stringify({
			headers: { Authorization: `Bearer ${ref("TOKEN")}` },
		}),
		[],
	],
	["half-typed JSON", '{"env":{"A":"abc', ["abc"]],
	["markdown prose", "# Setup\n\napi_key: abc123\n", ["abc123"]],
	[
		"TOML starting with an array of tables",
		'[[hooks]]\napi_key = "abc"\n',
		["abc"],
	],
	["TOML starting with a quoted table", '["a.b"]\ntoken = "abc"\n', ["abc"]],
	[
		"JSON with leading and inner comments",
		'// local\n{\n  /* "x": */\n  "env": {"A": "lit"}\n}',
		["lit"],
	],
	[
		"header and flag inside a command string",
		'{"command":"curl -H \'Authorization: Bearer abcdefgh\' --token=xyz"}',
		["Bearer abcdefgh", "xyz"],
	],
	["non-ASCII before the secret", '{"ção":"é","token":"sêcret"}', ["sêcret"]],
];

describe("parser-based secret detection", () => {
	it.each(cases)("handles %s", (_name, content, expected) => {
		expect(secrets(content).sort()).toEqual([...expected].sort());
	});

	it("stays linear on large files", () => {
		const content = JSON.stringify({
			env: Object.fromEntries(
				Array.from({ length: 4000 }, (_, i) => [
					`K${i}`,
					`value-${"x".repeat(200)}${i}`,
				]),
			),
		});
		const started = performance.now();
		expect(maskContent(content, detectSecretSpans(content))).not.toContain(
			"value-",
		);
		expect(performance.now() - started).toBeLessThan(3000);
	});
});

it("does not backtrack over a long unbroken run", () => {
	const content = `# x\n${"A".repeat(120_000)}`;
	const started = performance.now();
	detectSecretSpans(content);
	expect(performance.now() - started).toBeLessThan(2000);
});

const sharedPath = resolve("crates/core/tests/fixtures/secret-detection.json");
const shared: Array<{ name: string; content: string; secrets: string[] }> =
	existsSync(sharedPath) ? JSON.parse(readFileSync(sharedPath, "utf8")) : [];

describe.skipIf(shared.length === 0)("fixtures shared with Rust", () => {
	it.each(shared)("$name", ({ content, secrets: expected }) => {
		expect(secrets(content).sort()).toEqual([...expected].sort());
	});
});
