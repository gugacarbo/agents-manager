import { describe, expect, it } from "vitest";
import { favoriteSidebarEntries } from "./favorite-sidebar-entries";
import { favoriteOpenRouterEntries } from "./favorite-tray-accounts-utils";

const quotaIcon = {
	outerPct: 10,
	outerTone: "normal" as const,
	outerTrackTone: "neutral" as const,
	innerPct: 0,
	innerTone: "normal" as const,
	innerTrackTone: "neutral" as const,
	showExclamation: false,
	offline: false,
};

describe("favoriteSidebarEntries", () => {
	it("carries status and problem state for Codex and Platon", () => {
		const entries = favoriteSidebarEntries(
			[
				{
					id: "c1",
					email: "dev@example.com",
					plan: "Plus",
					status: "loginRequired",
					quota: null,
					quotaIcon,
					stale: true,
					error: "needs login",
				} as never,
			],
			[
				{
					id: "p1",
					name: "Platon",
					status: "ready",
					credentialSource: "environment",
					keyAlias: "key-1",
					usage: {
						fetchedAt: "2026-12-07T10:00:00Z",
						keyAlias: "key-1",
						blocked: true,
						totalSpend: null,
						creditsPerUsd: null,
						currency: null,
						regime: null,
						windows: [],
						pools: null,
						payg: null,
					},
					quotaIcon,
					rateLimits: null,
					stale: false,
					error: null,
				} as never,
			],
			["codex:c1", "platon:p1"],
		);
		expect(entries).toHaveLength(2);
		expect(entries[0]).toMatchObject({
			provider: "codex",
			status: "loginRequired",
			hasProblem: true,
		});
		expect(entries[1]).toMatchObject({
			provider: "platon",
			status: "ready",
			hasProblem: true,
		});
	});

	it("includes Meta and OpenRouter favorites consistently with the tray", () => {
		const entries = favoriteSidebarEntries(
			[],
			[],
			["meta:m1", "openrouter:o1"],
			[
				{
					id: "m1",
					name: "Muse",
					status: "ready",
					credentialSource: "oAuth",
					email: "muse@example.com",
					usage: {
						fetchedAt: "2026-12-07T10:00:00Z",
						email: "muse@example.com",
						plan: "Pro",
						subscriptionActive: true,
						billingKind: "subscription",
						fiveHour: {
							usedPercent: 30,
							windowDurationMins: 300,
							resetAt: null,
						},
						weekly: null,
					},
					stale: false,
					error: null,
				} as never,
			],
			[
				{
					id: "o1",
					name: "Router",
					source: "api_key",
					usage: {
						dailyUsd: 1,
						weeklyUsd: 3,
						monthlyUsd: 10,
						limitUsd: 20,
						remainingUsd: 10,
						limitReset: "monthly",
						expiresAt: null,
					},
					lastCheckedAt: null,
					error: "rejected",
				} as never,
			],
		);
		expect(entries.map((entry) => entry.provider)).toEqual([
			"meta",
			"openrouter",
		]);
		expect(entries[0]).toMatchObject({ status: "ready", hasProblem: false });
		expect(entries[1]).toMatchObject({
			status: "unavailable",
			hasProblem: true,
		});
		expect(entries[1]?.windows).toEqual([
			{ label: "Limit (monthly)", value: 50 },
		]);
	});
});

describe("OpenRouter entries", () => {
	it("does not show the OpenRouter key expiry as a quota reset", () => {
		const [entry] = favoriteOpenRouterEntries(
			[
				{
					id: "o1",
					name: "Router",
					source: "api_key",
					lastCheckedAt: null,
					error: null,
					quotaIcon,
					usage: {
						dailyUsd: 1,
						weeklyUsd: 1,
						monthlyUsd: 1,
						limitUsd: 3,
						remainingUsd: 2,
						limitReset: "monthly",
						expiresAt: "2027-06-01T00:00:00Z",
					},
				},
			],
			["openrouter:o1"],
		);
		expect(entry?.windows).toEqual([
			{
				label: "Limit (monthly)",
				used: expect.closeTo(33.33, 1),
				resetAt: null,
			},
		]);
	});
});
