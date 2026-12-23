import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import {
	cleanup,
	fireEvent,
	render as renderWithTestingLibrary,
	screen,
	waitFor,
	within,
} from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { CodingPlansPage } from "./CodingPlansPage";

const actions = vi.hoisted(() => ({
	addClaude: vi.fn(),
	addCodex: vi.fn(),
	refreshClaude: vi.fn(),
	refreshCodex: vi.fn(),
	retryClaude: vi.fn(),
	retryCodex: vi.fn(),
	addPlaton: vi.fn(),
	refreshPlaton: vi.fn(),
	addMeta: vi.fn(),
	refreshMeta: vi.fn(),
}));

const claudeState = vi.hoisted(() => ({
	loaded: true,
	desktopRunning: false,
}));

const codexState = vi.hoisted(() => ({
	accounts: [] as unknown[],
}));

vi.mock("@/features/claude-accounts", () => ({
	useClaudeAccounts: () => ({
		state: claudeState.loaded
			? { accounts: [], desktopRunning: claudeState.desktopRunning }
			: null,
		isLoading: false,
		isError: false,
		isBusy: false,
		addAccount: actions.addClaude,
		refreshQuotas: actions.refreshClaude,
		retry: actions.retryClaude,
	}),
	ClaudeAccountsSection: () => <div>Claude group</div>,
}));
vi.mock("@/features/codex-accounts", () => ({
	useCodexAccounts: () => ({
		accounts: codexState.accounts,
		isLoading: false,
		isError: false,
		isBusy: false,
		beginLogin: actions.addCodex,
		refreshAll: actions.refreshCodex,
		retry: actions.retryCodex,
	}),
	CodexAccountsSection: () => <div>Codex group</div>,
}));
vi.mock("@/features/meta-accounts", () => ({
	useMetaAccounts: () => ({
		accounts: [],
		isLoading: false,
		isBusy: false,
		addAccount: actions.addMeta,
		refreshAll: actions.refreshMeta,
	}),
	MetaAccountsSection: ({ addDialogOpen }: { addDialogOpen: boolean }) => (
		<div>
			Meta group
			{addDialogOpen && <div role="dialog" aria-label="Add Meta account" />}
		</div>
	),
}));
vi.mock("@/features/platon-accounts", () => ({
	usePlatonAccounts: () => ({
		accounts: [],
		isLoading: false,
		isBusy: false,
		addAccount: actions.addPlaton,
		refreshAll: actions.refreshPlaton,
	}),
	PlatonAccountsSection: ({ addDialogOpen }: { addDialogOpen: boolean }) => (
		<div>
			Platon group
			{addDialogOpen && <div role="dialog" aria-label="Add Platon account" />}
		</div>
	),
}));

const openRouter = vi.hoisted(() => ({
	openRouterAccountsQueryKey: ["openrouter-accounts"] as const,
	openRouterRefreshError: (
		account: { error: string | null },
		error: unknown,
	) => ({
		...account,
		error:
			error instanceof Error && error.message
				? error.message
				: "Could not refresh usage.",
	}),
	getOpenRouterAccounts: vi.fn(async () => [] as unknown[]),
	addOpenRouterAccount: vi.fn(),
	connectOpenRouterAccount: vi.fn(),
	cancelOpenRouterConnection: vi.fn(),
	refreshOpenRouterAccount: vi.fn(),
	refreshAllOpenRouterAccounts: vi.fn(async () => [] as unknown[]),
	removeOpenRouterAccount: vi.fn(),
}));
vi.mock("@/lib/ipc/openrouter-accounts-api", () => openRouter);

const openRouterFixture = {
	id: "openrouter-fixture",
	name: "Agent key",
	source: "api_key",
	usage: {
		dailyUsd: 0.25,
		weeklyUsd: 1,
		monthlyUsd: 2,
		limitUsd: null,
		remainingUsd: null,
		limitReset: null,
		expiresAt: null,
	},
	lastCheckedAt: null,
	error: null,
};

function render(page: React.ReactElement, client = new QueryClient()) {
	return renderWithTestingLibrary(
		<QueryClientProvider client={client}>{page}</QueryClientProvider>,
	);
}

afterEach(cleanup);

describe("CodingPlansPage", () => {
	beforeEach(() => {
		vi.clearAllMocks();
		codexState.accounts = [];
		claudeState.loaded = true;
		claudeState.desktopRunning = false;
		localStorage.removeItem("coding-plans-favorite-accounts");
	});

	it("opens Favorites by default", () => {
		render(<CodingPlansPage />);
		expect(screen.getByRole("button", { name: "Favorites" })).toHaveAttribute(
			"aria-pressed",
			"true",
		);
	});

	it("shows both providers and filters their groups", () => {
		render(<CodingPlansPage initialProvider="all" />);
		expect(screen.getByText("Claude group")).toBeVisible();
		expect(screen.getByText("Codex group")).toBeVisible();
		fireEvent.click(screen.getByRole("button", { name: "Codex" }));
		expect(screen.queryByText("Claude group")).not.toBeVisible();
		expect(screen.getByText("Codex group")).toBeVisible();
		fireEvent.click(screen.getByRole("button", { name: "Platon" }));
		expect(screen.queryByText("Claude group")).not.toBeVisible();
		expect(screen.queryByText("Codex group")).not.toBeVisible();
		expect(screen.getByText("Platon group")).toBeVisible();
	});

	it("refreshes the visible providers", () => {
		render(<CodingPlansPage initialProvider="all" />);
		fireEvent.click(screen.getByRole("button", { name: "Refresh quotas" }));
		expect(actions.refreshClaude).toHaveBeenCalledWith(null);
		expect(actions.refreshCodex).toHaveBeenCalledOnce();
		expect(actions.refreshPlaton).toHaveBeenCalledOnce();
		fireEvent.click(screen.getByRole("button", { name: "Claude" }));
		fireEvent.click(screen.getByRole("button", { name: "Refresh quotas" }));
		expect(actions.refreshClaude).toHaveBeenCalledTimes(2);
		expect(actions.refreshCodex).toHaveBeenCalledOnce();
		expect(actions.refreshPlaton).toHaveBeenCalledOnce();
		fireEvent.click(screen.getByRole("button", { name: "Platon" }));
		fireEvent.click(screen.getByRole("button", { name: "Refresh quotas" }));
		expect(actions.refreshClaude).toHaveBeenCalledTimes(2);
		expect(actions.refreshCodex).toHaveBeenCalledOnce();
		expect(actions.refreshPlaton).toHaveBeenCalledTimes(2);
	});
	it("starts the selected provider login", () => {
		render(<CodingPlansPage initialProvider="codex" />);
		fireEvent.click(screen.getByRole("button", { name: "Add account" }));
		expect(actions.addCodex).toHaveBeenCalledOnce();
	});

	it("offers Platon from the overview add-account selector", () => {
		render(<CodingPlansPage initialProvider="all" />);
		fireEvent.click(screen.getByRole("button", { name: "Add account" }));
		fireEvent.click(screen.getByRole("button", { name: "Platon" }));
		expect(
			screen.getByRole("dialog", { name: "Add Platon account" }),
		).toBeVisible();
	});

	it("starts Platon registration directly when its filter is selected", () => {
		render(<CodingPlansPage initialProvider="platon" />);
		fireEvent.click(screen.getByRole("button", { name: "Add account" }));
		expect(
			screen.getByRole("dialog", { name: "Add Platon account" }),
		).toBeVisible();
	});

	it("offers Meta from the overview add-account selector and refreshes it", () => {
		render(<CodingPlansPage initialProvider="all" />);
		fireEvent.click(screen.getByRole("button", { name: "Refresh quotas" }));
		expect(actions.refreshMeta).toHaveBeenCalledOnce();
		fireEvent.click(screen.getByRole("button", { name: "Add account" }));
		fireEvent.click(screen.getByRole("button", { name: "Meta" }));
		expect(
			screen.getByRole("dialog", { name: "Add Meta account" }),
		).toBeVisible();
	});

	it("offers OpenRouter from the overview account selector", () => {
		render(<CodingPlansPage initialProvider="all" />);
		fireEvent.click(screen.getByRole("button", { name: "Add account" }));
		const chooser = screen.getByRole("dialog", { name: "Choose provider" });
		fireEvent.click(
			within(chooser).getByRole("button", { name: "OpenRouter" }),
		);
		expect(
			screen.getByRole("dialog", { name: "Add OpenRouter account" }),
		).toBeVisible();
	});

	it("adds an existing key and displays spending without a configured limit", async () => {
		openRouter.addOpenRouterAccount.mockResolvedValueOnce(openRouterFixture);
		openRouter.refreshAllOpenRouterAccounts
			.mockResolvedValueOnce([])
			.mockResolvedValueOnce([openRouterFixture]);
		render(<CodingPlansPage initialProvider="openrouter" />);
		await screen.findByText("No OpenRouter connections yet");
		fireEvent.click(screen.getByRole("button", { name: "Add account" }));
		fireEvent.click(screen.getByRole("button", { name: "Add API key" }));
		fireEvent.change(screen.getByLabelText("API key"), {
			target: { value: "test-only-placeholder" },
		});
		fireEvent.click(screen.getByRole("button", { name: "Add API key" }));
		expect(await screen.findByText("Agent key")).toBeVisible();
		expect(screen.getByText("No limit set")).toBeVisible();
		expect(screen.getByText(/0[.,]25/)).toBeVisible();
	});

	it("preserves cached usage after a failed refresh and confirms disconnect", async () => {
		openRouter.refreshAllOpenRouterAccounts.mockResolvedValueOnce([
			openRouterFixture,
		]);
		openRouter.refreshOpenRouterAccount.mockRejectedValueOnce(
			new Error("Network unavailable"),
		);
		openRouter.removeOpenRouterAccount.mockResolvedValueOnce(undefined);
		render(<CodingPlansPage initialProvider="openrouter" />);
		fireEvent.click(
			await screen.findByRole("button", { name: "Refresh Agent key" }),
		);
		expect(await screen.findByText("Network unavailable")).toBeVisible();
		expect(screen.getByText("No limit set")).toBeVisible();
		fireEvent.click(
			screen.getByRole("button", { name: "Disconnect Agent key" }),
		);
		const confirmation = screen.getByRole("alertdialog");
		expect(within(confirmation).getByText(/does not revoke/)).toBeVisible();
		expect(screen.getByText("Agent key")).toBeInTheDocument();
		fireEvent.click(
			within(confirmation).getByRole("button", { name: "Disconnect" }),
		);
		expect(
			await screen.findByText("No OpenRouter connections yet"),
		).toBeVisible();
	});

	it("restores the account and its favorite when removal fails", async () => {
		localStorage.setItem(
			"coding-plans-favorite-accounts",
			JSON.stringify(["openrouter:openrouter-fixture"]),
		);
		// The first read, and the one that follows the failed removal.
		openRouter.refreshAllOpenRouterAccounts
			.mockResolvedValueOnce([openRouterFixture])
			.mockResolvedValueOnce([openRouterFixture]);
		let rejectRemove: (reason: Error) => void = () => {};
		openRouter.removeOpenRouterAccount.mockReturnValueOnce(
			new Promise<never>((_resolve, reject) => {
				rejectRemove = reject;
			}),
		);
		render(<CodingPlansPage initialProvider="openrouter" />);
		fireEvent.click(
			await screen.findByRole("button", { name: "Disconnect Agent key" }),
		);
		fireEvent.click(
			within(screen.getByRole("alertdialog")).getByRole("button", {
				name: "Disconnect",
			}),
		);
		await screen.findByText("No OpenRouter connections yet");

		rejectRemove(new Error("Delete failed"));

		expect(await screen.findByText("Agent key")).toBeVisible();
		expect(localStorage.getItem("coding-plans-favorite-accounts")).toBe(
			'["openrouter:openrouter-fixture"]',
		);
	});

	it("can cancel browser authorization without adding an account", async () => {
		let rejectAttempt: (reason: Error) => void = () => {};
		const attempt = new Promise<never>((_resolve, reject) => {
			rejectAttempt = reject;
		});
		openRouter.connectOpenRouterAccount.mockReturnValueOnce(attempt);
		openRouter.cancelOpenRouterConnection.mockImplementationOnce(async () => {
			rejectAttempt(new Error("Authorization canceled."));
		});
		render(<CodingPlansPage initialProvider="openrouter" />);
		await screen.findByText("No OpenRouter connections yet");
		fireEvent.click(screen.getByRole("button", { name: "Add account" }));
		fireEvent.click(
			screen.getByRole("button", { name: "Connect with OpenRouter" }),
		);
		expect(
			screen.getByText("Finish authorization in your browser."),
		).toBeVisible();
		fireEvent.click(
			screen.getByRole("button", { name: "Cancel authorization" }),
		);
		expect(await screen.findByText("Authorization canceled.")).toBeVisible();
		expect(
			screen.getByRole("button", { name: "Connect with OpenRouter" }),
		).toBeEnabled();
	});

	it("refreshes quotas from the Favorites view", () => {
		localStorage.setItem(
			"coding-plans-favorite-accounts",
			JSON.stringify(["codex:codex-1"]),
		);
		codexState.accounts = [{ id: "codex-1" }];
		render(<CodingPlansPage />);
		fireEvent.click(screen.getByRole("button", { name: "Refresh quotas" }));
		expect(actions.refreshCodex).toHaveBeenCalledOnce();
	});

	it("prunes favorites whose account no longer exists", async () => {
		localStorage.setItem(
			"coding-plans-favorite-accounts",
			JSON.stringify(["codex:ghost"]),
		);
		render(<CodingPlansPage initialProvider="all" />);
		await waitFor(() => {
			expect(localStorage.getItem("coding-plans-favorite-accounts")).toBe("[]");
		});
	});

	it("keeps a favorite while its account removal is unconfirmed", async () => {
		localStorage.setItem(
			"coding-plans-favorite-accounts",
			JSON.stringify(["meta:m1"]),
		);
		const client = new QueryClient();
		void client
			.getMutationCache()
			.build(client, {
				mutationKey: ["remove-account", "meta"],
				mutationFn: () => new Promise<void>(() => {}),
			})
			.execute(undefined);
		render(<CodingPlansPage initialProvider="all" />, client);
		expect(localStorage.getItem("coding-plans-favorite-accounts")).toBe(
			'["meta:m1"]',
		);
	});

	it("confirms before adding an account closes Claude Desktop", () => {
		claudeState.desktopRunning = true;
		render(<CodingPlansPage initialProvider="claude" />);
		fireEvent.click(screen.getByRole("button", { name: "Add account" }));
		expect(actions.addClaude).not.toHaveBeenCalled();
		fireEvent.click(screen.getByRole("button", { name: "Close and continue" }));
		expect(actions.addClaude).toHaveBeenCalledOnce();
	});

	it("confirms before an overview add of Claude runs while its state has not loaded", () => {
		claudeState.loaded = false;
		render(<CodingPlansPage initialProvider="all" />);
		fireEvent.click(screen.getByRole("button", { name: "Add account" }));
		fireEvent.click(
			within(screen.getByRole("dialog")).getByRole("button", {
				name: "Claude",
			}),
		);
		expect(actions.addClaude).not.toHaveBeenCalled();
		fireEvent.click(screen.getByRole("button", { name: "Close and continue" }));
		expect(actions.addClaude).toHaveBeenCalledOnce();
	});

	it("starts Meta registration directly when its filter is selected", () => {
		render(<CodingPlansPage initialProvider="meta" />);
		fireEvent.click(screen.getByRole("button", { name: "Add account" }));
		expect(
			screen.getByRole("dialog", { name: "Add Meta account" }),
		).toBeVisible();
	});
});
