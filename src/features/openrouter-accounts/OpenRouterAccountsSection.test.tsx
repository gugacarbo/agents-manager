import {
	cleanup,
	fireEvent,
	render,
	screen,
	within,
} from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { OpenRouterAccount } from "@/lib/ipc/openrouter-accounts-api";
import { OpenRouterAccountsSection } from "./OpenRouterAccountsSection";
import type { useOpenRouterAccounts } from "./use-openrouter-accounts";

type SectionState = ReturnType<typeof useOpenRouterAccounts>;

const oauthAccount: OpenRouterAccount = {
	id: "or-oauth",
	name: "Work OpenRouter",
	source: "oauth",
	usage: {
		dailyUsd: 1.25,
		weeklyUsd: 2.5,
		monthlyUsd: 3.75,
		limitUsd: 10,
		remainingUsd: 6.25,
		limitReset: "2026-12-16",
		expiresAt: "2027-01-15T00:00:00.000Z",
	},
	lastCheckedAt: "2026-12-15T12:00:00.000Z",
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

const apiKeyAccount: OpenRouterAccount = {
	id: "or-key",
	name: "Personal key",
	source: "api_key",
	usage: null,
	lastCheckedAt: null,
	error: "Usage endpoint returned 401.",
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

function makeState(
	overrides: {
		accounts?: OpenRouterAccount[];
		busy?: boolean;
		isLoading?: boolean;
		isError?: boolean;
	} = {},
) {
	const refresh = vi.fn().mockResolvedValue(undefined);
	const disconnect = vi.fn().mockResolvedValue(undefined);
	const refetch = vi.fn().mockResolvedValue(undefined);
	const state = {
		accounts: overrides.accounts ?? [],
		busy: overrides.busy ?? false,
		refresh,
		disconnect,
		save: vi.fn(),
		query: {
			isLoading: overrides.isLoading ?? false,
			isError: overrides.isError ?? false,
			refetch,
			data: overrides.accounts ?? [],
		},
	} as unknown as SectionState;
	return { state, refresh, disconnect, refetch };
}

beforeEach(() => {
	localStorage.clear();
});

afterEach(() => {
	cleanup();
	localStorage.clear();
});

describe("OpenRouterAccountsSection", () => {
	it("shows the loading state while the query is pending", () => {
		const { state } = makeState({ isLoading: true });
		render(<OpenRouterAccountsSection state={state} overview={false} />);
		expect(screen.getByText("Loading OpenRouter accounts…")).toBeVisible();
		expect(
			screen.queryByRole("region", { name: "OpenRouter accounts" }),
		).not.toBeInTheDocument();
	});

	it("shows the error state and retries on demand", () => {
		const { state, refetch } = makeState({ isError: true });
		render(<OpenRouterAccountsSection state={state} overview={false} />);
		expect(
			screen.getByText("Could not load OpenRouter accounts."),
		).toBeVisible();
		expect(
			screen.queryByText("No OpenRouter connections yet"),
		).not.toBeInTheDocument();
		fireEvent.click(screen.getByRole("button", { name: "Retry" }));
		expect(refetch).toHaveBeenCalledTimes(1);
	});

	it("shows the empty state when there are no accounts", () => {
		const { state } = makeState();
		render(<OpenRouterAccountsSection state={state} overview={false} />);
		const region = screen.getByRole("region", {
			name: "OpenRouter accounts",
		});
		expect(within(region).getByText("OpenRouter")).toBeVisible();
		expect(screen.getByText("No OpenRouter connections yet")).toBeVisible();
	});

	it("renders populated accounts with usage, plan badges, and errors", () => {
		const { state } = makeState({
			accounts: [oauthAccount, apiKeyAccount],
		});
		render(<OpenRouterAccountsSection state={state} overview={false} />);

		const oauthCard = screen.getByRole("article", {
			name: "Work OpenRouter",
		});
		const oauth = within(oauthCard);
		expect(oauth.getByText("OAuth")).toBeVisible();
		expect(oauth.getByText("Today")).toBeVisible();
		expect(oauth.getByText("$1.25")).toBeVisible();
		expect(oauth.getByText("This week")).toBeVisible();
		expect(oauth.getByText("$2.50")).toBeVisible();
		expect(oauth.getByText("This month")).toBeVisible();
		expect(oauth.getByText("$3.75")).toBeVisible();
		expect(oauth.getByText("Limit")).toBeVisible();
		expect(oauth.getByText("$10.00")).toBeVisible();
		expect(oauth.getByText("Remaining")).toBeVisible();
		expect(oauth.getByText("$6.25")).toBeVisible();
		expect(oauth.getByText("Limit reset")).toBeVisible();
		expect(oauth.getByText("2026-12-16")).toBeVisible();
		expect(oauth.getByText("Expires")).toBeVisible();

		const keyCard = screen.getByRole("article", { name: "Personal key" });
		const key = within(keyCard);
		expect(key.getByText("API key")).toBeVisible();
		expect(key.getByText("Usage not available.")).toBeVisible();
		expect(key.getByText("Usage endpoint returned 401.")).toBeVisible();
	});

	it("refreshes an account and confirms disconnect before removing it", () => {
		const { state, refresh, disconnect } = makeState({
			accounts: [oauthAccount],
		});
		render(<OpenRouterAccountsSection state={state} overview={false} />);

		fireEvent.click(
			screen.getByRole("button", { name: "Refresh Work OpenRouter" }),
		);
		expect(refresh).toHaveBeenCalledWith(["or-oauth"]);

		fireEvent.click(
			screen.getByRole("button", {
				name: "Disconnect Work OpenRouter",
			}),
		);
		const dialog = screen.getByRole("alertdialog");
		expect(
			within(dialog).getByText("Disconnect OpenRouter account?"),
		).toBeVisible();
		expect(disconnect).not.toHaveBeenCalled();
		fireEvent.click(within(dialog).getByRole("button", { name: "Disconnect" }));
		expect(disconnect).toHaveBeenCalledWith("or-oauth");
	});

	it("disables account actions while busy", () => {
		const { state } = makeState({ accounts: [oauthAccount], busy: true });
		render(<OpenRouterAccountsSection state={state} overview={false} />);
		expect(
			screen.getByRole("button", { name: "Refresh Work OpenRouter" }),
		).toBeDisabled();
		expect(
			screen.getByRole("button", {
				name: "Disconnect Work OpenRouter",
			}),
		).toBeDisabled();
	});

	it("filters to favorite accounts only when favoritesOnly is set", () => {
		localStorage.setItem(
			"coding-plans-favorite-accounts",
			JSON.stringify(["openrouter:or-key"]),
		);
		const { state } = makeState({
			accounts: [oauthAccount, apiKeyAccount],
		});
		render(
			<OpenRouterAccountsSection
				state={state}
				overview={false}
				favoritesOnly
			/>,
		);
		expect(screen.getByRole("article", { name: "Personal key" })).toBeVisible();
		expect(
			screen.queryByRole("article", { name: "Work OpenRouter" }),
		).not.toBeInTheDocument();
	});
});
