import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import {
	cleanup,
	render,
	screen,
	waitFor,
	within,
} from "@testing-library/react";
import type { ReactNode } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import * as codexApi from "@/lib/ipc/codex-accounts";
import * as platonApi from "@/lib/ipc/platon-accounts";
import { FavoriteTrayAccounts } from "./FavoriteTrayAccounts";

vi.mock("@/lib/ipc/codex-accounts", () => ({
	getCodexAccounts: vi.fn(),
	refreshCodexAccountQuotas: vi.fn(),
}));

vi.mock("@/lib/ipc/platon-accounts", () => ({
	getPlatonAccounts: vi.fn(),
	refreshPlatonAccount: vi.fn(),
}));

function renderWidget(refreshKey = 0) {
	const queryClient = new QueryClient({
		defaultOptions: { queries: { retry: false } },
	});
	return {
		queryClient,
		...render(
			<QueryClientProvider client={queryClient}>
				<FavoriteTrayAccounts refreshKey={refreshKey} />
			</QueryClientProvider>,
		),
	};
}

function wrapper(children: ReactNode, client: QueryClient) {
	return <QueryClientProvider client={client}>{children}</QueryClientProvider>;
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
		vi.mocked(codexApi.getCodexAccounts).mockResolvedValue([
			codexFavorite,
			codexOther,
		]);
		vi.mocked(codexApi.refreshCodexAccountQuotas).mockResolvedValue(
			codexFavorite,
		);
		vi.mocked(platonApi.getPlatonAccounts).mockResolvedValue([
			platonFavorite,
			platonOther,
		]);
		vi.mocked(platonApi.refreshPlatonAccount).mockResolvedValue(platonFavorite);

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
		expect(screen.getAllByRole("progressbar")).toHaveLength(3);
		expect(codexApi.refreshCodexAccountQuotas).toHaveBeenCalledWith(
			"codex-favorite",
		);
		expect(platonApi.refreshPlatonAccount).toHaveBeenCalledWith(
			"platon-favorite",
		);
	});

	it("refreshes both providers when refreshKey changes", async () => {
		localStorage.setItem(
			"coding-plans-favorite-accounts",
			JSON.stringify(["codex:codex-favorite", "platon:platon-favorite"]),
		);
		vi.mocked(codexApi.getCodexAccounts).mockResolvedValue([codexFavorite]);
		vi.mocked(codexApi.refreshCodexAccountQuotas).mockResolvedValue(
			codexFavorite,
		);
		vi.mocked(platonApi.getPlatonAccounts).mockResolvedValue([platonFavorite]);
		vi.mocked(platonApi.refreshPlatonAccount).mockResolvedValue(platonFavorite);

		const queryClient = new QueryClient({
			defaultOptions: { queries: { retry: false } },
		});
		const rendered = render(
			wrapper(<FavoriteTrayAccounts refreshKey={0} />, queryClient),
		);
		await waitFor(() => {
			expect(codexApi.refreshCodexAccountQuotas).toHaveBeenCalledTimes(1);
			expect(platonApi.refreshPlatonAccount).toHaveBeenCalledTimes(1);
		});

		rendered.rerender(
			wrapper(<FavoriteTrayAccounts refreshKey={1} />, queryClient),
		);
		await waitFor(() => {
			expect(codexApi.refreshCodexAccountQuotas).toHaveBeenCalledTimes(2);
			expect(platonApi.refreshPlatonAccount).toHaveBeenCalledTimes(2);
		});
	});
});
