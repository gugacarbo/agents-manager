import { Decoration } from "@codemirror/view";
import { describe, expect, it } from "vitest";
import {
	detectSecretSpans,
	maskedConfig,
	normalizeSecretSpans,
	redactSecrets,
} from "./editor-secrets";

function values(content: string) {
	// ASCII-only fixtures: byte offsets coincide with string indices.
	return detectSecretSpans(content).map((span) =>
		content.slice(span.startByte, span.endByte),
	);
}

describe("detectSecretSpans", () => {
	it("detects secrets under sensitive keys and inside env objects", () => {
		const content =
			'{"api_key":"abc123","env":{"FOO":"bar-value"},"name":"demo"}';
		const masked = maskedConfig(content, detectSecretSpans(content));
		expect(masked).toContain("••••••");
		expect(masked).not.toContain("abc123");
		expect(masked).not.toContain("bar-value");
		expect(masked).toContain("demo");
	});

	it("detects bare TOML values and ${VAR} references are not masked", () => {
		const envRef = `${"$"}{KEY}`;
		const content = `[x.env]\nTOKEN = literal-secret\nKEY = "${envRef}"\n`;
		const masked = maskedConfig(content, detectSecretSpans(content));
		expect(masked).not.toContain("literal-secret");
		expect(masked).toContain(envRef);
	});

	it("masks the value (not the key) when value equals the key name", () => {
		// Probe: password="password" — indexOf(value) used to resolve to
		// the key occurrence, masking `password` and leaking the value.
		const content = '{"password":"password","name":"demo"}';
		expect(values(content)).toEqual(["password"]);
		const masked = maskedConfig(content, detectSecretSpans(content));
		expect(masked).toContain('"password":"••••••"');
		expect(masked).toContain("demo");
	});

	it("detects secrets under a bare [env] section", () => {
		const content = "[env]\nMY_TOKEN = bare-secret\n[other]\nOTHER = visible\n";
		const masked = maskedConfig(content, detectSecretSpans(content));
		expect(masked).not.toContain("bare-secret");
		expect(masked).toContain("visible");
	});

	it("normalizes unsorted, overlapping and out-of-range spans", () => {
		const content = "0123456789abcdef";
		// Out of order, overlapping, adjacent, empty, beyond the end and
		// negative starts: all clipped/merged, never malformed output.
		const spans = [
			{ startByte: 10, endByte: 13, kind: "b" },
			{ startByte: 2, endByte: 5, kind: "a" },
			{ startByte: 4, endByte: 8, kind: "overlap" },
			{ startByte: 8, endByte: 10, kind: "adjacent" },
			{ startByte: 20, endByte: 30, kind: "clipped-away" },
			{ startByte: 14, endByte: 99, kind: "clipped-to-end" },
			{ startByte: -3, endByte: 1, kind: "negative" },
			{ startByte: 3, endByte: 3, kind: "empty" },
		];
		expect(normalizeSecretSpans(content, spans)).toEqual([
			[0, 1],
			[2, 13],
			[14, 16],
		]);
		const masked = maskedConfig(content, spans);
		expect(masked).toBe(
			"•".repeat(6) + "1" + "•".repeat(6) + "d" + "•".repeat(6),
		);
		expect(masked).not.toContain("23456789");
	});

	it("redactSecrets skips ranges ending at/before the cursor (no duplicate mask)", () => {
		// Overlapping ranges handed straight to redactSecrets: the
		// fully-overlapped [4,6) range ends at the cursor advanced by
		// [2,6) and must not emit an extra mask or slice backwards.
		const content = "0123456789";
		const ranges = Decoration.set(
			[
				Decoration.replace({}).range(2, 6),
				Decoration.replace({}).range(4, 6),
				Decoration.replace({}).range(8, 9),
			],
			true,
		);
		expect(redactSecrets(content, ranges)).toBe(
			"01" + "••••••" + "67" + "••••••" + "9",
		);
	});

	it("detects new secrets in a locally edited draft", () => {
		const before = '{"name":"demo"}';
		const after = '{"name":"demo","password":"new-secret"}';
		expect(detectSecretSpans(before)).toEqual([]);
		expect(maskedConfig(after, detectSecretSpans(after))).not.toContain(
			"new-secret",
		);
		expect(values(after)).toEqual(["new-secret"]);
	});
});
