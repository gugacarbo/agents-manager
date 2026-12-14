import { describe, expect, it } from "vitest";
import { isTauriRuntime, listAgents } from "./agents";
import { agentSummarySchema } from "./schemas";

describe("listAgents fallback", () => {
	it("returns unknown (no invented inventory) outside Tauri", async () => {
		expect(isTauriRuntime()).toBe(false);
		await expect(listAgents()).resolves.toEqual([]);
	});
});

describe("agentSummarySchema", () => {
	it("accepts detected, missing, and unavailable shapes", () => {
		expect(
			agentSummarySchema.parse({
				kind: "codex",
				name: "Codex",
				detection: { status: "detected", path: "/home/user/.codex" },
			}).detection,
		).toEqual({ status: "detected", path: "/home/user/.codex" });
		expect(
			agentSummarySchema.parse({
				kind: "codex",
				name: "Codex",
				detection: { status: "missing" },
			}).detection,
		).toEqual({ status: "missing" });
		expect(
			agentSummarySchema.parse({
				kind: "codex",
				name: "Codex",
				detection: { status: "unavailable", reason: "permission denied" },
			}).detection,
		).toEqual({ status: "unavailable", reason: "permission denied" });
	});

	it("rejects invalid tri-state shapes", () => {
		for (const detection of [
			{ status: "detected" },
			{ status: "detected", path: "" },
			{ status: "detected", path: null },
			{ status: "missing", path: "/x" },
			{ status: "unavailable" },
			{ status: "unavailable", reason: "" },
			{ status: "unknown" },
			"detected",
		]) {
			expect(() =>
				agentSummarySchema.parse({
					kind: "codex",
					name: "Codex",
					detection,
				}),
			).toThrow();
		}
		// Legacy bool/null shape is no longer accepted.
		expect(() =>
			agentSummarySchema.parse({
				kind: "codex",
				name: "Codex",
				detected: true,
				configPath: "/home/user/.codex",
			}),
		).toThrow();
	});
});
