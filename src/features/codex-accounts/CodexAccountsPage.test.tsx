import { HotkeysProvider } from "@tanstack/react-hotkeys";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { createMemoryHistory, RouterProvider } from "@tanstack/react-router";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import {
	cleanup,
	fireEvent,
	render,
	screen,
	within,
} from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { isTauriRuntime } from "@/lib/ipc/agents";
import {
	cancelCodexLogin,
	completeCodexLogin,
	getCodexAccounts,
	refreshAllCodexAccountQuotas,
	refreshCodexAccountQuotas,
	removeCodexAccount,
	startCodexLogin,
} from "@/lib/ipc/codex-accounts";
import { appHotkeys } from "@/lib/utils/app-hotkeys";
import { createAppRouter } from "@/router";

const codexApi = vi.hoisted(() => ({
	codexAccountsQueryKey: ["codex-accounts"] as const,
	getCodexAccounts: vi.fn(),
	startCodexLogin: vi.fn(),
	completeCodexLogin: vi.fn(),
	cancelCodexLogin: vi.fn(),
	refreshCodexAccountQuotas: vi.fn(),
	refreshAllCodexAccountQuotas: vi.fn(),
	removeCodexAccount: vi.fn(),
}));

vi.mock("@/lib/ipc/codex-accounts", () => codexApi);

vi.mock("@/lib/ipc/agents", async (importOriginal) => {
	const actual = await importOriginal<typeof import("@/lib/ipc/agents")>();
	return {
		...actual,
		isTauriRuntime: vi.fn(() => actual.isTauriRuntime()),
	};
});

function renderRouter(path = "/") {
	const router = createAppRouter(
		createMemoryHistory({ initialEntries: [path] }),
	);
	const client = new QueryClient({
		defaultOptions: { queries: { retry: false } },
	});
	const view = render(
		<QueryClientProvider client={client}>
			<HotkeysProvider appHotkeys={appHotkeys}>
				<RouterProvider router={router} />
			</HotkeysProvider>
		</QueryClientProvider>,
	);
	return { ...view, router };
}

function accountView(overrides: Record<string, unknown> = {}) {
	return {
		id: "account-personal",
		email: "personal@example.com",
		plan: "Plus",
		status: "ready",
		quota: {
			fetchedAt: "2026-12-03T14:00:00Z",
			groups: [
				{
					id: "codex",
					name: "Codex",
					primary: {
						usedPercent: 43,
						windowDurationMins: 300,
						resetsAt: 1796324400,
					},
					secondary: {
						usedPercent: 21,
						windowDurationMins: 10080,
						resetsAt: 1796911200,
					},
				},
			],
		},
		stale: false,
		error: null,
		...overrides,
	};
}

function setupDesktopMocks() {
	mockIPC((command) => {
		if (command === "get_app_preferences") return {};
		if (command === "list_agents" || command === "list_ssh_environments")
			return [];
		throw new Error(`Unexpected IPC: ${command}`);
	});
	(window as { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__ = {};
	vi.mocked(isTauriRuntime).mockReturnValue(true);
}

afterEach(() => {
	cleanup();
	clearMocks();
	delete (window as { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__;
	vi.mocked(isTauriRuntime).mockImplementation(
		() => typeof window !== "undefined" && "__TAURI_INTERNALS__" in window,
	);
});

describe("CodexAccountsPage", () => {
	it("opens from desktop navigation and shows the Codex accounts page", async () => {
		setupDesktopMocks();
		vi.mocked(getCodexAccounts).mockResolvedValue([]);
		vi.mocked(refreshAllCodexAccountQuotas).mockResolvedValue([]);

		renderRouter();
		fireEvent.click(await screen.findByRole("link", { name: "Coding plans" }));

		expect(
			await screen.findByRole("heading", { name: "Coding plans" }),
		).toBeVisible();
		fireEvent.click(screen.getByRole("button", { name: "Codex" }));
		// Other (hidden) provider sections render the same empty title, so
		// assert on the Codex-specific empty description instead.
		expect(
			await screen.findByText(
				"Add a ChatGPT account to track its Codex usage.",
			),
		).toBeVisible();
	});

	it("shows optional quota windows and preserves stale readings", async () => {
		setupDesktopMocks();
		const view = accountView({ stale: true });
		vi.mocked(getCodexAccounts).mockResolvedValue([view] as never);
		vi.mocked(refreshAllCodexAccountQuotas).mockResolvedValue([view] as never);

		renderRouter("/accounts/codex");

		const card = await screen.findByRole("article", {
			name: "personal@example.com",
		});
		expect(within(card).getByLabelText("Plan: Plus, Ready")).toBeVisible();
		expect(within(card).queryByText("Ready")).not.toBeInTheDocument();
		expect(card).toHaveTextContent("57%");
		expect(card).toHaveTextContent("79%");
		expect(card).toHaveTextContent("remaining");
		expect(card).toHaveTextContent("Out of date");
		expect(card).toHaveTextContent("5h");
		expect(card).toHaveTextContent("7d");
		expect(within(card).getByText(/^\d{2}:\d{2}$/)).toBeVisible();
		expect(within(card).getByText(/^\d{2}\/\d{2} \d{2}:\d{2}$/)).toBeVisible();
	});

	it("reports an unavailable account in its plan badge", async () => {
		setupDesktopMocks();
		const view = accountView({ status: "loginRequired", plan: null });
		vi.mocked(getCodexAccounts).mockResolvedValue([view] as never);
		vi.mocked(refreshAllCodexAccountQuotas).mockResolvedValue([view] as never);
		renderRouter("/accounts/codex");
		const card = await screen.findByRole("article", {
			name: "personal@example.com",
		});
		const badge = within(card).getByRole("img", {
			name: "Plan: Account, Login required",
		});
		expect(badge.firstElementChild).toHaveClass("bg-destructive");
	});

	it("does not draw a zero bar for a quota window the service omitted", async () => {
		setupDesktopMocks();
		const base = accountView();
		const view = accountView({
			quota: {
				...base.quota,
				groups: [{ ...base.quota.groups[0], secondary: null }],
			},
		});
		vi.mocked(getCodexAccounts).mockResolvedValue([view] as never);
		vi.mocked(refreshAllCodexAccountQuotas).mockResolvedValue([view] as never);

		renderRouter("/accounts/codex");
		const primary = await screen.findByRole("group", { name: "Primary quota" });
		expect(primary.querySelector('[data-slot="progress"]')).not.toBeNull();
		expect(
			screen.queryByRole("group", { name: "Secondary quota" }),
		).not.toBeInTheDocument();
	});

	it("runs one guarded background roster refresh and invalidates on completion", async () => {
		setupDesktopMocks();
		const view = accountView();
		let resolveRefresh: ((value: never) => void) | undefined;
		vi.mocked(getCodexAccounts).mockResolvedValue([view] as never);
		vi.mocked(refreshAllCodexAccountQuotas).mockImplementation(() => {
			// First call is the guarded background refresh (held pending);
			// later calls (e.g. the tray observer's refetch after
			// invalidation) resolve immediately.
			if (!resolveRefresh) {
				return new Promise<never>((resolve) => {
					resolveRefresh = resolve;
				});
			}
			return Promise.resolve([view]) as never;
		});

		renderRouter("/accounts/codex");
		await screen.findByRole("article", {
			name: "personal@example.com",
		});
		await vi.waitFor(() =>
			expect(vi.mocked(refreshAllCodexAccountQuotas)).toHaveBeenCalledTimes(1),
		);

		// While the background refresh is in flight, the persisted roster is
		// already on screen and no second refresh has been spawned.
		expect(vi.mocked(refreshAllCodexAccountQuotas)).toHaveBeenCalledTimes(1);

		// Completion invalidates the query instead of writing the roster via
		// setQueryData, and the invalidation refetch does not loop into new
		// background refreshes: counts settle after at most one refetch.
		resolveRefresh?.([view] as never);
		await vi.waitFor(() =>
			expect(
				vi.mocked(getCodexAccounts).mock.calls.length +
					vi.mocked(refreshAllCodexAccountQuotas).mock.calls.length,
			).toBeGreaterThan(2),
		);
		await new Promise((resolve) => setTimeout(resolve, 300));
		expect(
			vi.mocked(refreshAllCodexAccountQuotas).mock.calls.length,
		).toBeLessThanOrEqual(2);
		expect(vi.mocked(getCodexAccounts).mock.calls.length).toBeLessThanOrEqual(
			2,
		);
	});

	it("shares one background roster refresh across a remount while it is in flight", async () => {
		setupDesktopMocks();
		const view = accountView();
		let resolveRefresh: ((value: never) => void) | undefined;
		vi.mocked(getCodexAccounts).mockResolvedValue([view] as never);
		vi.mocked(refreshAllCodexAccountQuotas).mockImplementation(
			() =>
				new Promise<never>((resolve) => {
					resolveRefresh = resolve;
				}),
		);

		const first = renderRouter("/accounts/codex");
		await screen.findByRole("article", {
			name: "personal@example.com",
		});
		await vi.waitFor(() =>
			expect(vi.mocked(refreshAllCodexAccountQuotas)).toHaveBeenCalledTimes(1),
		);

		first.unmount();
		renderRouter("/accounts/codex");
		await screen.findByRole("article", {
			name: "personal@example.com",
		});

		// The remounted page reuses the in-flight module promise: still one IPC.
		expect(vi.mocked(refreshAllCodexAccountQuotas)).toHaveBeenCalledTimes(1);
		resolveRefresh?.([] as never);
	});

	it("refreshes one account without replacing the rest of the list", async () => {
		setupDesktopMocks();
		const saved = accountView();
		const refreshed = accountView({
			quota: {
				...saved.quota,
				groups: [
					{
						...saved.quota.groups[0],
						primary: { ...saved.quota.groups[0]?.primary, usedPercent: 44 },
					},
				],
			},
		});
		vi.mocked(getCodexAccounts).mockResolvedValue([saved] as never);
		vi.mocked(refreshAllCodexAccountQuotas).mockResolvedValue([saved] as never);
		vi.mocked(refreshCodexAccountQuotas).mockResolvedValue(refreshed as never);

		renderRouter("/accounts/codex");
		const card = await screen.findByRole("article", {
			name: "personal@example.com",
		});
		const refresh = within(card).getByRole("button", {
			name: "Refresh quota for personal@example.com",
		});
		await vi.waitFor(() => expect(refresh).toBeEnabled());
		fireEvent.click(refresh);

		expect(await within(card).findByText("56%")).toBeVisible();
		expect(vi.mocked(refreshCodexAccountQuotas).mock.calls[0]).toEqual([
			"account-personal",
			true,
		]);
	});

	it("starts login and polls until the new account is available", async () => {
		setupDesktopMocks();
		vi.mocked(getCodexAccounts).mockResolvedValue([]);
		vi.mocked(refreshAllCodexAccountQuotas).mockResolvedValue([]);
		vi.mocked(startCodexLogin).mockResolvedValue({
			attemptId: "attempt-1",
			authUrl: "https://auth.openai.com/sign-in",
		} as never);
		vi.mocked(completeCodexLogin)
			.mockResolvedValueOnce({ status: "pending" } as never)
			.mockResolvedValueOnce({
				status: "completed",
				account: accountView(),
			} as never);

		renderRouter("/accounts/codex");
		const addButton = await screen.findByRole("button", {
			name: "Add account",
		});
		await vi.waitFor(() => expect(addButton).toBeEnabled());
		fireEvent.click(addButton);

		expect(
			await screen.findByText("Finish signing in in your browser"),
		).toBeVisible();
		expect(
			await screen.findByRole(
				"article",
				{ name: "personal@example.com" },
				{ timeout: 4000 },
			),
		).toBeVisible();
		expect(startCodexLogin).toHaveBeenCalledWith(null);
		expect(completeCodexLogin).toHaveBeenCalledWith("attempt-1", false);
	});

	it("cleans up a temporary login profile when polling fails", async () => {
		setupDesktopMocks();
		vi.mocked(getCodexAccounts).mockResolvedValue([]);
		vi.mocked(refreshAllCodexAccountQuotas).mockResolvedValue([]);
		vi.mocked(startCodexLogin).mockResolvedValue({
			attemptId: "attempt-failed",
			authUrl: "https://auth.openai.com/sign-in",
		} as never);
		vi.mocked(completeCodexLogin).mockRejectedValue(
			new Error("Protocol unavailable."),
		);

		renderRouter("/accounts/codex");
		const addButton = await screen.findByRole("button", {
			name: "Add account",
		});
		await vi.waitFor(() => expect(addButton).toBeEnabled());
		fireEvent.click(addButton);

		expect(
			await screen.findByText("Protocol unavailable.", {}, { timeout: 4000 }),
		).toBeVisible();
		expect(vi.mocked(cancelCodexLogin).mock.calls[0]?.[0]).toBe(
			"attempt-failed",
		);
	});

	it("cancels an active login attempt when the page unmounts", async () => {
		setupDesktopMocks();
		vi.mocked(getCodexAccounts).mockResolvedValue([]);
		vi.mocked(refreshAllCodexAccountQuotas).mockResolvedValue([]);
		vi.mocked(startCodexLogin).mockResolvedValue({
			attemptId: "attempt-unmount",
			authUrl: "https://auth.openai.com/sign-in",
		} as never);

		const view = renderRouter("/accounts/codex");
		const addButton = await screen.findByRole("button", {
			name: "Add account",
		});
		await vi.waitFor(() => expect(addButton).toBeEnabled());
		fireEvent.click(addButton);
		expect(
			await screen.findByText("Finish signing in in your browser"),
		).toBeVisible();

		view.unmount();
		await vi.waitFor(() =>
			expect(vi.mocked(cancelCodexLogin).mock.calls[0]?.[0]).toBe(
				"attempt-unmount",
			),
		);
	});

	it("asks before replacing a session when reconnection identity is uncertain", async () => {
		setupDesktopMocks();
		const saved = accountView({ status: "loginRequired" });
		vi.mocked(getCodexAccounts).mockResolvedValue([saved] as never);
		vi.mocked(refreshAllCodexAccountQuotas).mockResolvedValue([saved] as never);
		vi.mocked(startCodexLogin).mockResolvedValue({
			attemptId: "reconnect-1",
			authUrl: "https://auth.openai.com/sign-in",
		} as never);
		vi.mocked(completeCodexLogin)
			.mockResolvedValueOnce({
				status: "confirmationRequired",
				candidate: {
					email: "personal@example.com",
					plan: "Plus",
					workspaceId: null,
				},
			} as never)
			.mockResolvedValueOnce({
				status: "completed",
				account: accountView(),
			} as never);

		renderRouter("/accounts/codex");
		const reconnect = await screen.findByRole("button", {
			name: "Reconnect personal@example.com",
		});
		await vi.waitFor(() => expect(reconnect).toBeEnabled());
		fireEvent.click(reconnect);

		expect(
			await screen.findByText(
				/Codex could not confirm this account automatically/,
				{},
				{ timeout: 4000 },
			),
		).toBeVisible();
		fireEvent.click(screen.getByRole("button", { name: "Replace session" }));
		expect(
			await screen.findByRole(
				"article",
				{ name: "personal@example.com" },
				{ timeout: 4000 },
			),
		).toBeVisible();
		expect(completeCodexLogin).toHaveBeenCalledWith("reconnect-1", true);
	});

	it("removes an account and its favorite only after the removal succeeds", async () => {
		setupDesktopMocks();
		localStorage.setItem(
			"coding-plans-favorite-accounts",
			JSON.stringify(["codex:account-personal"]),
		);
		// A favorite is also drawn as a gauge in the sidebar.
		const view = accountView({
			quotaIcon: {
				outerPct: null,
				outerTone: "offline",
				outerTrackTone: "offline",
				innerPct: null,
				innerTone: "offline",
				innerTrackTone: "offline",
				showExclamation: false,
				offline: true,
			},
		});
		vi.mocked(getCodexAccounts).mockResolvedValue([view] as never);
		vi.mocked(refreshAllCodexAccountQuotas).mockResolvedValue([view] as never);
		vi.mocked(removeCodexAccount)
			.mockRejectedValueOnce(new Error("Finish the sign-in first."))
			.mockResolvedValueOnce(undefined);

		renderRouter("/accounts/codex");
		const remove = async () => {
			const button = await screen.findByRole("button", {
				name: "Remove personal@example.com",
			});
			await vi.waitFor(() => expect(button).toBeEnabled());
			fireEvent.click(button);
			fireEvent.click(
				within(await screen.findByRole("alertdialog")).getByRole("button", {
					name: "Remove account",
				}),
			);
		};

		await remove();
		expect(await screen.findByText("Finish the sign-in first.")).toBeVisible();
		expect(localStorage.getItem("coding-plans-favorite-accounts")).toContain(
			"codex:account-personal",
		);

		vi.mocked(getCodexAccounts).mockResolvedValue([]);
		await remove();
		await vi.waitFor(() =>
			expect(
				screen.queryByRole("article", { name: "personal@example.com" }),
			).not.toBeInTheDocument(),
		);
		expect(
			localStorage.getItem("coding-plans-favorite-accounts"),
		).not.toContain("codex:account-personal");
		expect(removeCodexAccount).toHaveBeenCalledWith("account-personal");
	});
});
