import { describe, expect, it } from "vitest";
import { type EnvironmentDraft, validateEnvironment } from "./environments";

const alias = (value: string): EnvironmentDraft => ({
	name: "Server",
	connection: { mode: "alias", alias: value },
});
const manual = (host: string, user: string, port = 22): EnvironmentDraft => ({
	name: "Server",
	connection: { mode: "manual", host, user, port },
});

describe("validateEnvironment matches the backend predicate", () => {
	it("accepts backend-valid aliases and rejects suggested-but-invalid ones", () => {
		expect(validateEnvironment(alias("ok_name-1"))).toBeNull();
		expect(validateEnvironment(alias("work"))).toBeNull();
		// Previously suggested by discovery but refused by valid() in Rust.
		expect(validateEnvironment(alias("user@server"))).toMatch(/valid alias/);
		expect(validateEnvironment(alias("höst"))).toMatch(/valid alias/);
		expect(validateEnvironment(alias("srv:2222"))).toMatch(/valid alias/);
		expect(validateEnvironment(alias("-bad"))).toMatch(/valid alias/);
		expect(validateEnvironment(alias("has space"))).toMatch(/valid alias/);
		expect(validateEnvironment(alias(""))).toMatch(/valid alias/);
		expect(validateEnvironment(alias("a".repeat(256)))).toMatch(/valid alias/);
	});

	it("accepts IPv6/zone-id hosts that the backend host predicate allows", () => {
		expect(validateEnvironment(manual("[::1]", "alice"))).toBeNull();
		expect(validateEnvironment(manual("example.org", "alice"))).toBeNull();
		expect(validateEnvironment(manual("fe80::1%eth0", "alice"))).toBeNull();
		expect(validateEnvironment(manual("-bad", "alice"))).not.toBeNull();
		expect(validateEnvironment(manual("exa mple", "alice"))).not.toBeNull();
		// User uses the stricter alias predicate (no @, :, brackets).
		expect(validateEnvironment(manual("example.org", "a@b"))).not.toBeNull();
		expect(
			validateEnvironment(manual("example.org", "user@server")),
		).not.toBeNull();
	});

	it("keeps port and name rules aligned with the backend", () => {
		expect(validateEnvironment(manual("example.org", "alice", 0))).toMatch(
			/port between/,
		);
		expect(validateEnvironment(manual("example.org", "alice", 65536))).toMatch(
			/port between/,
		);
		expect(validateEnvironment({ ...alias("work"), name: "  " })).toMatch(
			/display name/,
		);
		expect(
			validateEnvironment({ ...alias("work"), name: "a".repeat(256) }),
		).toMatch(/display name/);
	});
});
