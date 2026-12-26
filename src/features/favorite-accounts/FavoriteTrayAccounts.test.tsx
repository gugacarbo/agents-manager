import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import {
	cleanup,
	fireEvent,
	render,
	screen,
	waitFor,
	within,
} from "@testing-library/react";
import type { ReactNode } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { TooltipProvider } from "@/components/ui/tooltip";
import * as codexApi from "@/lib/ipc/codex-accounts";
import * as metaApi from "@/lib/ipc/meta-accounts";
import * as openRouterApi from "@/lib/ipc/openrouter-accounts-api";
import * as platonApi from "@/lib/ipc/platon-accounts";
import { FavoriteTrayAccounts } from "./FavoriteTrayAccounts";

vi.mock("@/lib/ipc/codex-accounts", () => ({
	codexAccountsQueryKey: ["codex-accounts"] as const,
	refreshAllCodexAccountQuotas: vi.fn(),
}));

vi.mock("@/lib/ipc/platon-accounts", () => ({
	platonAccountsQueryKey: ["platon-accounts"] as const,
	refreshAllPlatonAccounts: vi.fn(),
}));

vi.mock("@/lib/ipc/meta-accounts", () => ({
	metaAccountsQueryKey: ["meta-accounts"] as const,
	refreshAllMetaAccounts: vi.fn(),
}));

vi.mock("@/lib/ipc/openrouter-accounts-api", () => ({
	openRouterAccountsQueryKey: ["openrouter-accounts"] as const,
	refreshAllOpenRouterAccounts: vi.fn(),
}));

function renderWidget(refreshKey = 0) {
	const queryClient = new QueryClient({
		defaultOptions: { queries: { retry: false } },
	});
	return {
		queryClient,
		...render(
			<QueryClientProvider client={queryClient}>
				<TooltipProvider>
					<FavoriteTrayAccounts refreshKey={refreshKey} />
				</TooltipProvider>
			</QueryClientProvider>,
		),
	};
}

function wrapper(children: ReactNode, client: QueryClient) {
	return (
		<QueryClientProvider client={client}>
			<TooltipProvider>{children}</TooltipProvider>
		</QueryClientProvider>
	);
}

const codexFavorite: codexApi.CodexAccountView = {
	id: "codex-favorite",
	email: "favorite@example.com",
	plan: "Plus",
	status: "ready",
	quota: {
		fetchedAt: "2026-12-07T10:00:00Z",
		groups: [
			{
				id: "codex",
				name: null,
				primary: { usedPercent: 25, windowDurationMins: 300, resetsAt: null },
				secondary: {
					usedPercent: 60,
					windowDurationMins: 10080,
					resetsAt: null,
				},
			},
		],
	},
	quotaIcon: {
		outerPct: 25,
		outerTone: "normal",
		outerTrackTone: "neutral",
		innerPct: 66.66666666666667,
		innerTone: "normal",
		innerTrackTone: "neutral",
		showExclamation: false,
		offline: false,
	},
	stale: false,
	error: null,
};

const codexOther = {
	...codexFavorite,
	id: "codex-other",
	email: "other@example.com",
};

const platonFavorite: platonApi.PlatonAccount = {
	id: "platon-favorite",
	name: "Platon favorite",
	keyAlias: "favorite-key",
	credentialSource: "environment",
	status: "ready",
	usage: {
		fetchedAt: "2026-12-07T10:00:00Z",
		keyAlias: "favorite-key",
		blocked: false,
		totalSpend: 0,
		creditsPerUsd: 100,
		currency: "USD",
		regime: "plans",
		windows: [
			{ duration: "7d", maxBudget: 100, spent: 40, pct: 40, resetAt: null },
		],
		pools: null,
		payg: null,
	},
	quotaIcon: {
		outerPct: 40,
		outerTone: "normal",
		outerTrackTone: "neutral",
		innerPct: 0,
		innerTone: "normal",
		innerTrackTone: "neutral",
		showExclamation: false,
		offline: false,
	},
	rateLimits: null,
	stale: false,
	error: null,
};

const platonOther = { ...platonFavorite, id: "platon-other", name: "Other" };

afterEach(() => {
	cleanup();
	vi.clearAllMocks();
	localStorage.removeItem("coding-plans-favorite-accounts");
});

describe("FavoriteTrayAccounts", () => {
	it("renders favorite Codex and Platon accounts with quota bars", async () => {
		localStorage.setItem(
			"coding-plans-favorite-accounts",
			JSON.stringify(["codex:codex-favorite", "platon:platon-favorite"]),
		);
		vi.mocked(codexApi.refreshAllCodexAccountQuotas).mockResolvedValue([
			codexFavorite,
			codexOther,
		]);
		vi.mocked(platonApi.refreshAllPlatonAccounts).mockResolvedValue([
			platonFavorite,
			platonOther,
		]);

		renderWidget();

		const codex = await screen.findByRole("region", {
			name: "Favorite Codex accounts",
		});
		const platon = screen.getByRole("region", {
			name: "Favorite Platon accounts",
		});
		expect(
			await within(codex).findByText("favorite@example.com"),
		).toBeVisible();
		expect(
			within(codex).queryByText("other@example.com"),
		).not.toBeInTheDocument();
		expect(await within(platon).findByText("favorite-key")).toBeVisible();
		expect(within(platon).queryByText("Other")).not.toBeInTheDocument();
		// Same card as Claude: percent only in the compact view, no "used"/"remaining" suffix.
		expect(screen.queryByText(/% (used|remaining)/)).not.toBeInTheDocument();
		// Bars are decorative: the percent text carries the value accessibly.
		expect(screen.queryAllByRole("progressbar")).toHaveLength(0);
		expect(codexApi.refreshAllCodexAccountQuotas).toHaveBeenCalledTimes(1);
		expect(platonApi.refreshAllPlatonAccounts).toHaveBeenCalledTimes(1);
	});

	it("refreshes both providers when refreshKey changes", async () => {
		localStorage.setItem(
			"coding-plans-favorite-accounts",
			JSON.stringify(["codex:codex-favorite", "platon:platon-favorite"]),
		);
		vi.mocked(codexApi.refreshAllCodexAccountQuotas).mockResolvedValue([
			codexFavorite,
		]);
		vi.mocked(platonApi.refreshAllPlatonAccounts).mockResolvedValue([
			platonFavorite,
		]);

		const queryClient = new QueryClient({
			defaultOptions: { queries: { retry: false } },
		});
		const rendered = render(
			wrapper(<FavoriteTrayAccounts refreshKey={0} />, queryClient),
		);
		await waitFor(() => {
			expect(codexApi.refreshAllCodexAccountQuotas).toHaveBeenCalledTimes(1);
			expect(platonApi.refreshAllPlatonAccounts).toHaveBeenCalledTimes(1);
		});

		rendered.rerender(
			wrapper(<FavoriteTrayAccounts refreshKey={1} />, queryClient),
		);
		await waitFor(() => {
			expect(codexApi.refreshAllCodexAccountQuotas).toHaveBeenCalledTimes(2);
			expect(platonApi.refreshAllPlatonAccounts).toHaveBeenCalledTimes(2);
		});
	});

	it("shows an unavailable message when a favorite query fails", async () => {
		localStorage.setItem(
			"coding-plans-favorite-accounts",
			JSON.stringify(["codex:codex-favorite"]),
		);
		vi.mocked(codexApi.refreshAllCodexAccountQuotas).mockRejectedValue(
			new Error("boom"),
		);

		renderWidget();

		const codex = await screen.findByRole("region", {
			name: "Favorite Codex accounts",
		});
		expect(await within(codex).findByText("Quota unavailable")).toBeVisible();
	});

	it("renders favorite Meta and OpenRouter accounts and allows pinning to the tray icon", async () => {
		const onSelectPrimaryAccount = vi.fn();
		localStorage.setItem(
			"coding-plans-favorite-accounts",
			JSON.stringify(["meta:meta-1", "openrouter:or-1"]),
		);
		const metaAccount: metaApi.MetaAccount = {
			id: "meta-1",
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
				weekly: {
					usedPercent: 55,
					windowDurationMins: 10080,
					resetAt: null,
				},
			},
			stale: false,
			error: null,
			quotaIcon: {
				outerPct: 0,
				outerTone: "offline",
				outerTrackTone: "offline",
				innerPct: null,
				innerTone: "offline",
				innerTrackTone: "offline",
				showExclamation: false,
				offline: true,
			},
		};
		const openRouterAccount: openRouterApi.OpenRouterAccount = {
			id: "or-1",
			name: "Work Router",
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
			lastCheckedAt: "2026-12-07T10:00:00Z",
			error: null,
			quotaIcon: {
				outerPct: 0,
				outerTone: "offline",
				outerTrackTone: "offline",
				innerPct: null,
				innerTone: "offline",
				innerTrackTone: "offline",
				showExclamation: false,
				offline: true,
			},
		};
		vi.mocked(metaApi.refreshAllMetaAccounts).mockResolvedValue([metaAccount]);
		vi.mocked(openRouterApi.refreshAllOpenRouterAccounts).mockResolvedValue([
			openRouterAccount,
		]);

		const queryClient = new QueryClient({
			defaultOptions: { queries: { retry: false } },
		});
		render(
			wrapper(
				<FavoriteTrayAccounts
					primaryAccountKey={null}
					effectivePrimaryAccountKey="meta:meta-1"
					onSelectPrimaryAccount={onSelectPrimaryAccount}
				/>,
				queryClient,
			),
		);

		const metaRegion = await screen.findByRole("region", {
			name: "Favorite Meta accounts",
		});
		const orRegion = await screen.findByRole("region", {
			name: "Favorite OpenRouter accounts",
		});
		expect(await within(metaRegion).findByText("Muse")).toBeVisible();
		expect(await within(orRegion).findByText("Work Router")).toBeVisible();
		expect(within(orRegion).getByText("50%")).toBeVisible();

		fireEvent.click(
			within(orRegion).getByRole("button", {
				name: "Pin Work Router in tray icon",
			}),
		);
		expect(onSelectPrimaryAccount).toHaveBeenCalledWith("openrouter:or-1");
	});
});
