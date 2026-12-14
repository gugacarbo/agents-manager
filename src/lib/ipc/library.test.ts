import { beforeEach, describe, expect, it, vi } from "vitest";
import { coreErrorSchema, library } from "./library";

const discoverCommandMock = vi.fn();

vi.mock("@/bindings/tauri", () => ({
	commands: {
		discoverLibraryImportCandidates: () => discoverCommandMock(),
	},
}));

describe("coreErrorSchema", () => {
	it("accepts known unit variants", () => {
		for (const variant of [
			"RemoteDestinationChanged",
			"RemoteUnconfirmed",
			"ProtectedField",
			"SecretConfirmationRequired",
			"ExternalConflict",
		]) {
			expect(coreErrorSchema.safeParse(variant).success, variant).toBe(true);
		}
	});

	it("accepts object variants with their typed fields", () => {
		expect(
			coreErrorSchema.safeParse({
				SshError: { kind: "host-key", message: "verification failed" },
			}).success,
		).toBe(true);
		expect(
			coreErrorSchema.safeParse({ IoError: { message: "disk full" } }).success,
		).toBe(true);
		expect(
			coreErrorSchema.safeParse({
				DuplicateProject: { id: "abc", root_path: "/workspace/app" },
			}).success,
		).toBe(true);
		expect(
			coreErrorSchema.safeParse({ NotFound: { target: "mcp.json" } }).success,
		).toBe(true);
	});

	it("rejects malformed payloads instead of passing them through unchecked", () => {
		for (const payload of [
			"UnknownVariant",
			42,
			{},
			{ IoError: { message: 42 } },
			{ IoError: {} },
			{ SshError: { kind: "bogus-kind", message: "x" } },
			{ SshError: { kind: "timeout" } },
			{ DuplicateProject: { id: "abc" } },
			{ NotFound: { target: 7 } },
		]) {
			expect(
				coreErrorSchema.safeParse(payload).success,
				JSON.stringify(payload),
			).toBe(false);
		}
	});
});

const validCandidate = {
	candidateId: "cand-1",
	category: "mcps",
	name: "demo",
	slug: "demo",
	targetItemId: "mcps--demo",
	agent: "claude-code",
	sourceKind: "global",
	sourceLabel: "Global",
	projectId: null,
	sshEnvId: null,
	sourcePath: "/home/u/.claude.json",
	mcpServerName: "demo",
	conflictStatus: "existing",
	hasLiteralSecrets: false,
	previewContent: '{"command":"npx"}',
	sourceSha256: "abc123",
};

describe("library.discoverImportCandidates (real zod schema)", () => {
	beforeEach(() => {
		discoverCommandMock.mockReset();
	});

	it("parses the new {candidates, warnings} shape and preserves warnings", async () => {
		discoverCommandMock.mockResolvedValueOnce({
			candidates: [validCandidate],
			warnings: [
				{
					sourceLabel: "Global",
					sourcePath: "/home/u/.claude.json",
					message: "1 server skipped: invalid slug",
				},
			],
		});
		const result = await library.discoverImportCandidates();
		expect(result.candidates).toHaveLength(1);
		expect(result.candidates[0]?.candidateId).toBe("cand-1");
		expect(result.candidates[0]?.sourceSha256).toBe("abc123");
		expect(result.warnings).toEqual([
			{
				sourceLabel: "Global",
				sourcePath: "/home/u/.claude.json",
				message: "1 server skipped: invalid slug",
			},
		]);
	});

	it("defaults warnings to [] when the backend omits them", async () => {
		discoverCommandMock.mockResolvedValueOnce({
			candidates: [validCandidate],
		});
		const result = await library.discoverImportCandidates();
		expect(result.warnings).toEqual([]);
	});

	it("rejects the frozen bare-array shape and malformed candidates", async () => {
		// Old (pre-freeze) backend shape: a bare candidates array.
		discoverCommandMock.mockResolvedValueOnce([validCandidate]);
		await expect(library.discoverImportCandidates()).rejects.toThrow();
		// Candidate missing required fields must not pass through.
		discoverCommandMock.mockResolvedValueOnce({
			candidates: [{ candidateId: "x" }],
			warnings: [],
		});
		await expect(library.discoverImportCandidates()).rejects.toThrow();
		// Warning with a non-string message must not pass through.
		discoverCommandMock.mockResolvedValueOnce({
			candidates: [],
			warnings: [{ sourceLabel: "Global", sourcePath: "/x", message: 7 }],
		});
		await expect(library.discoverImportCandidates()).rejects.toThrow();
	});
});
