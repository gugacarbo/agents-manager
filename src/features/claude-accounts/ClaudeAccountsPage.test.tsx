import { HotkeysProvider } from "@tanstack/react-hotkeys";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { createMemoryHistory, RouterProvider } from "@tanstack/react-router";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import {
	cleanup,
	fireEvent,
	render,
	screen,
	waitFor,
	within,
} from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { z } from "zod";
import { isTauriRuntime } from "@/lib/ipc/agents";
import type {
	AccountUsage_Serialize,
	SwitcherAccount_Serialize,
	SwitcherError,
	SwitcherStateView_Serialize,
} from "@/lib/ipc/claude-accounts";
import {
	getClaudeSwitcherState,
	switcherErrorMessage,
} from "@/lib/ipc/claude-accounts";
import { appHotkeys } from "@/lib/utils/app-hotkeys";
import { createAppRouter } from "@/router";

vi.mock("@/lib/ipc/agents", async (importOriginal) => {
	const actual = await importOriginal<typeof import("@/lib/ipc/agents")>();
	return {
		...actual,
		isTauriRuntime: vi.fn(() => actual.isTauriRuntime()),
	};
});

function deferred<T>() {
	let resolve!: (value: T) => void;
	let reject!: (reason?: unknown) => void;
	const promise = new Promise<T>((res, rej) => {
		resolve = res;
		reject = rej;
	});
	return { promise, resolve, reject };
}

function makeAccount(
	overrides: Partial<SwitcherAccount_Serialize> = {},
): SwitcherAccount_Serialize {
	return {
		uuid: "acct-personal",
		orgUuid: "org-personal",
		displayName: "Personal",
		email: "personal@example.com",
		plan: "pro",
		active: true,
		usage: {
			session: 42,
			sessionReset: "2026-12-01T18:00:00Z",
			weekly: 15,
			weeklyReset: "2026-12-07T00:00:00Z",
			checkedAt: "2026-12-01T13:00:00Z",
		},
		problem: null,
		quotaIcon: {
			outerPct: 56,
			outerTone: "normal",
			outerTrackTone: "neutral",
			innerPct: 100 / 6,
			innerTone: "normal",
			innerTrackTone: "neutral",
			showExclamation: false,
			offline: false,
		},
		...overrides,
	};
}

function makeState(
	overrides: Partial<SwitcherStateView_Serialize> = {},
): SwitcherStateView_Serialize {
	const accounts = overrides.accounts ?? [makeAccount()];
	return {
		accounts,
		activeAccountId: accounts.find((acct) => acct.active)?.uuid ?? null,
		sshImport: false,
		lastSwitchAt: "2026-12-01T12:00:00Z",
		desktopRunning: true,
		persistFailed: false,
		relaunchFailed: false,
		syncIssues: [],
		...overrides,
	};
}

function renderPage(path = "/accounts/claude") {
	const router = createAppRouter(
		createMemoryHistory({ initialEntries: [path] }),
	);
	const client = new QueryClient({
		defaultOptions: {
			queries: {
				retry: false,
			},
		},
	});
	return render(
		<QueryClientProvider client={client}>
			<HotkeysProvider appHotkeys={appHotkeys}>
				<RouterProvider router={router} />
			</HotkeysProvider>
		</QueryClientProvider>,
	);
}

afterEach(() => {
	cleanup();
	clearMocks();
	delete (window as { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__;
	vi.mocked(isTauriRuntime).mockImplementation(
		() => typeof window !== "undefined" && "__TAURI_INTERNALS__" in window,
	);
});

describe("ClaudeAccountsPage", () => {
	it("navigates via the sidebar link, shows loading state, and renders empty state", async () => {
		const pendingState = deferred<SwitcherStateView_Serialize>();
		mockIPC((command) => {
			switch (command) {
				case "list_agents":
				case "list_ssh_environments":
					return [];
				case "get_claude_switcher_state":
				case "refresh_claude_desktop_quotas":
					return pendingState.promise;
				default:
					throw new Error(`Unexpected IPC: ${command}`);
			}
		});

		renderPage("/");
		fireEvent.click(await screen.findByRole("link", { name: "Coding plans" }));

		expect(
			await screen.findByRole("heading", { name: "Coding plans" }),
		).toBeVisible();
		fireEvent.click(screen.getByRole("button", { name: "Claude" }));
		expect(
			screen.queryByText("Manage your accounts and check usage limits."),
		).not.toBeInTheDocument();
		expect(
			screen.queryByRole("combobox", { name: "Environment" }),
		).not.toBeInTheDocument();

		expect(screen.getByRole("status")).toHaveTextContent(
			/Loading Claude accounts/i,
		);
		expect(screen.getByRole("button", { name: "Add account" })).toBeDisabled();

		pendingState.resolve(
			makeState({
				accounts: [],
				activeAccountId: null,
				lastSwitchAt: null,
				desktopRunning: false,
			}),
		);

		// Hidden provider sections may render the same empty title; assert
		// on the Claude-specific empty description instead.
		expect(
			await screen.findByText(
				"Sign in to Claude Desktop or click Add account to save your first account snapshot.",
			),
		).toBeVisible();
		expect(screen.getByRole("status")).toHaveTextContent("Desktop closed");
		expect(screen.getByText(/Last switch: Never/)).toBeVisible();
		expect(screen.getByRole("button", { name: "Add account" })).toBeEnabled();
		expect(
			screen.getByRole("button", { name: "Refresh quotas" }),
		).toBeEnabled();
		expect(screen.getByRole("button", { name: "Import chats" })).toBeDisabled();
	});

	it("renders active vs inactive cards, fallback email, partial/zero quotas, and problem alerts", async () => {
		const personal = makeAccount({
			uuid: "acct-personal",
			displayName: "Personal",
			email: "personal@example.com",
			plan: "max",
			active: true,
			usage: {
				session: 0,
				sessionReset: null,
				weekly: null,
				weeklyReset: "2026-12-07T00:00:00Z",
				checkedAt: "2026-12-01T13:00:00Z",
			},
			problem: null,
		});
		const work = makeAccount({
			uuid: "acct-work",
			displayName: "",
			email: "work@example.com",
			plan: "",
			active: false,
			usage: null,
			problem: "signedOut",
		});

		mockIPC((command) => {
			if (
				command === "get_claude_switcher_state" ||
				command === "refresh_claude_desktop_quotas"
			) {
				return makeState({
					accounts: [personal, work],
					desktopRunning: true,
					lastSwitchAt: "2026-12-01T12:00:00Z",
				});
			}
			throw new Error(`Unexpected IPC: ${command}`);
		});

		renderPage();

		const personalCard = within(
			await screen.findByRole("article", { name: "Personal" }),
		);
		expect(personalCard.getByLabelText(/, Active$/)).toBeVisible();
		expect(personalCard.getByLabelText("Plan: Max, Active")).toBeVisible();
		expect(personalCard.getByText("personal@example.com")).toBeVisible();
		expect(
			personalCard.getByRole("button", { name: "Switch to Personal" }),
		).toBeDisabled();
		expect(
			personalCard.getByRole("button", { name: "Remove Personal" }),
		).toBeDisabled();
		expect(
			personalCard.getByRole("button", { name: "Refresh quota for Personal" }),
		).toBeEnabled();

		const fiveHour = within(
			personalCard.getByRole("group", { name: "5-hour quota" }),
		);
		expect(fiveHour.getByText("0%")).toBeVisible();
		expect(fiveHour.getByText("—")).toBeVisible();

		const sevenDay = within(
			personalCard.getByRole("group", { name: "7-day quota" }),
		);
		expect(sevenDay.getByText("N/A")).toBeVisible();
		expect(personalCard.getByText(/Last checked:/i)).toBeInTheDocument();

		const workCard = within(
			screen.getByRole("article", { name: "work@example.com" }),
		);
		expect(workCard.queryByLabelText(/, Active$/)).not.toBeInTheDocument();
		expect(workCard.getByRole("alert")).toHaveTextContent(
			"Signed out. Add this account again.",
		);
		expect(workCard.getByText("Quota has not been checked yet.")).toBeVisible();
		expect(
			workCard.getByRole("button", { name: "Switch to work@example.com" }),
		).toBeEnabled();
		expect(
			workCard.getByRole("button", {
				name: "Refresh quota for work@example.com",
			}),
		).toBeEnabled();
		expect(
			workCard.getByRole("button", { name: "Remove work@example.com" }),
		).toBeEnabled();

		expect(screen.getByRole("status")).toHaveTextContent("Desktop running");
		expect(screen.getByText(/Last switch:/i)).not.toHaveTextContent("Never");
	});

	it("performs Add account, Switch, Refresh, Refresh all, Import chats, SSH toggle, and Remove", async () => {
		const personal = makeAccount({
			uuid: "acct-personal",
			displayName: "Personal",
			active: true,
		});
		const work = makeAccount({
			uuid: "acct-work",
			displayName: "Work",
			email: "work@example.com",
			active: false,
			usage: {
				session: 10,
				sessionReset: "2026-12-01T18:00:00Z",
				weekly: 20,
				weeklyReset: "2026-12-07T00:00:00Z",
				checkedAt: "2026-12-01T13:00:00Z",
			},
		});
		const extra = makeAccount({
			uuid: "acct-extra",
			displayName: "Extra",
			email: "extra@example.com",
			active: false,
		});

		const calls: Array<{ command: string; args: unknown }> = [];
		let currentState = makeState({
			accounts: [personal, work],
			sshImport: false,
		});

		mockIPC((command, args) => {
			calls.push({ command, args });
			switch (command) {
				case "get_claude_switcher_state":
					return currentState;
				case "add_claude_desktop_account":
					currentState = makeState({
						...currentState,
						accounts: [
							{ ...personal, active: false },
							work,
							{ ...extra, active: false },
						],
						activeAccountId: null,
					});
					return currentState;
				case "switch_claude_desktop_account": {
					const { accountId } = args as { accountId: string };
					currentState = makeState({
						...currentState,
						accounts: currentState.accounts.map((acct) => ({
							...acct,
							active: acct.uuid === accountId,
						})),
						activeAccountId: accountId,
					});
					return currentState;
				}
				case "refresh_claude_desktop_quotas": {
					const { accountId } = args as { accountId: string | null };
					currentState = makeState({
						...currentState,
						accounts: currentState.accounts.map((acct) =>
							accountId === null || acct.uuid === accountId
								? {
										...acct,
										usage: {
											session: accountId === null ? 88 : 55,
											sessionReset: "2026-12-01T19:00:00Z",
											weekly: 33,
											weeklyReset: "2026-12-07T00:00:00Z",
											checkedAt: "2026-12-01T14:00:00Z",
										},
									}
								: acct,
						),
					});
					return currentState;
				}
				case "import_claude_desktop_chats":
					return currentState;
				case "set_claude_ssh_import": {
					const { enabled } = args as { enabled: boolean };
					currentState = makeState({
						...currentState,
						sshImport: enabled,
					});
					return currentState;
				}
				case "remove_claude_desktop_account": {
					const { accountId } = args as { accountId: string };
					currentState = makeState({
						...currentState,
						accounts: currentState.accounts.filter(
							(acct) => acct.uuid !== accountId,
						),
					});
					return currentState;
				}
				default:
					throw new Error(`Unexpected IPC: ${command}`);
			}
		});

		renderPage();
		await screen.findByRole("article", { name: "Personal" });

		// Toggle SSH import false -> true and true -> false
		const sshSwitch = screen.getByRole("switch", {
			name: "Import SSH chats on switch",
		});
		expect(sshSwitch).not.toBeChecked();
		fireEvent.click(sshSwitch);
		await waitFor(() => expect(sshSwitch).toBeChecked());
		fireEvent.click(sshSwitch);
		await waitFor(() => expect(sshSwitch).not.toBeChecked());
		expect(
			calls
				.filter((call) => call.command === "set_claude_ssh_import")
				.map((call) => call.args),
		).toEqual([{ enabled: true }, { enabled: false }]);

		// Import chats
		fireEvent.click(screen.getByRole("button", { name: "Import chats" }));
		fireEvent.click(
			await screen.findByRole("button", { name: "Close and continue" }),
		);
		await waitFor(() =>
			expect(
				calls.some((call) => call.command === "import_claude_desktop_chats"),
			).toBe(true),
		);

		// Add account clears activeAccountId, disabling Import chats
		fireEvent.click(screen.getByRole("button", { name: "Add account" }));
		fireEvent.click(
			await screen.findByRole("button", { name: "Close and continue" }),
		);
		expect(await screen.findByRole("article", { name: "Extra" })).toBeVisible();
		expect(screen.getByRole("button", { name: "Import chats" })).toBeDisabled();

		// Switch to Work prompts confirmation while Desktop is running
		const workCard = screen.getByRole("article", { name: "Work" });
		fireEvent.click(
			within(workCard).getByRole("button", { name: "Switch to Work" }),
		);
		expect(
			calls.some((call) => call.command === "switch_claude_desktop_account"),
		).toBe(false);
		const workDialog = screen.getByRole("alertdialog");
		fireEvent.click(within(workDialog).getByRole("button", { name: "Cancel" }));
		expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();

		fireEvent.click(
			within(workCard).getByRole("button", { name: "Switch to Work" }),
		);
		fireEvent.click(
			within(screen.getByRole("alertdialog")).getByRole("button", {
				name: "Close & switch",
			}),
		);
		await waitFor(() =>
			expect(
				within(screen.getByRole("article", { name: "Work" })).getByLabelText(
					/, Active$/,
				),
			).toBeVisible(),
		);
		expect(
			within(screen.getByRole("article", { name: "Work" })).getByRole(
				"button",
				{ name: "Remove Work" },
			),
		).toBeDisabled();

		// Refresh single account
		fireEvent.click(
			within(screen.getByRole("article", { name: "Personal" })).getByRole(
				"button",
				{ name: "Refresh quota for Personal" },
			),
		);
		await waitFor(() =>
			expect(
				within(screen.getByRole("article", { name: "Personal" })).getByText(
					"55%",
				),
			).toBeVisible(),
		);

		// Refresh all
		fireEvent.click(screen.getByRole("button", { name: "Refresh quotas" }));
		await waitFor(() =>
			expect(
				within(screen.getByRole("article", { name: "Work" })).getByText("88%"),
			).toBeVisible(),
		);
		expect(
			[...calls]
				.reverse()
				.find((call) => call.command === "refresh_claude_desktop_quotas")?.args,
		).toEqual({ accountId: null, force: true });

		// Remove inactive account
		fireEvent.click(
			within(screen.getByRole("article", { name: "Extra" })).getByRole(
				"button",
				{ name: "Remove Extra" },
			),
		);
		fireEvent.click(screen.getByRole("button", { name: /^Remove$/ }));
		await waitFor(() =>
			expect(
				screen.queryByRole("article", { name: "Extra" }),
			).not.toBeInTheDocument(),
		);
	});

	it("displays mapped SwitcherError alerts and recovers on retry or subsequent actions", async () => {
		let failLoad = true;
		let failSwitch = true;

		mockIPC((command) => {
			if (
				command === "get_claude_switcher_state" ||
				command === "refresh_claude_desktop_quotas"
			) {
				if (failLoad) {
					throw "storageUnavailable";
				}
				return makeState({
					accounts: [
						makeAccount({ uuid: "acct-1", displayName: "One", active: true }),
						makeAccount({ uuid: "acct-2", displayName: "Two", active: false }),
					],
				});
			}
			if (command === "switch_claude_desktop_account") {
				if (failSwitch) {
					throw "desktopQuitFailed";
				}
				return makeState({
					accounts: [
						makeAccount({ uuid: "acct-1", displayName: "One", active: false }),
						makeAccount({ uuid: "acct-2", displayName: "Two", active: true }),
					],
				});
			}
			throw new Error(`Unexpected IPC: ${command}`);
		});

		renderPage();
		const loadAlert = await screen.findByRole("alert");
		expect(loadAlert).toHaveTextContent(
			/Local account storage is unavailable/i,
		);
		expect(screen.getByRole("button", { name: "Add account" })).toBeDisabled();

		failLoad = false;
		fireEvent.click(within(loadAlert).getByRole("button", { name: "Retry" }));
		const twoCard = await screen.findByRole("article", { name: "Two" });
		expect(screen.queryByRole("alert")).not.toBeInTheDocument();

		fireEvent.click(
			within(twoCard).getByRole("button", { name: "Switch to Two" }),
		);
		fireEvent.click(
			within(screen.getByRole("alertdialog")).getByRole("button", {
				name: "Close & switch",
			}),
		);
		expect(await screen.findByRole("alert")).toHaveTextContent(
			/Claude Desktop did not close in time/i,
		);

		failSwitch = false;
		fireEvent.click(
			within(twoCard).getByRole("button", { name: "Switch to Two" }),
		);
		fireEvent.click(
			within(screen.getByRole("alertdialog")).getByRole("button", {
				name: "Close & switch",
			}),
		);
		await waitFor(() =>
			expect(screen.queryByRole("alert")).not.toBeInTheDocument(),
		);
		expect(within(twoCard).getByLabelText(/, Active$/)).toBeVisible();
	});

	it("strips unknown fields via Zod and maps every SwitcherError variant", async () => {
		const usage: AccountUsage_Serialize = {
			session: 12,
			sessionReset: null,
			weekly: 34,
			weeklyReset: null,
			checkedAt: "2026-12-01T13:00:00Z",
		};
		mockIPC((command) => {
			if (command === "get_claude_switcher_state") {
				return {
					...makeState({
						accounts: [
							{
								...makeAccount({ usage }),
								secretToken: "leaked-token",
							} as SwitcherAccount_Serialize,
						],
					}),
					extraField: "should-not-pass",
				};
			}
			throw new Error(`Unexpected IPC: ${command}`);
		});

		const parsed = await getClaudeSwitcherState();
		expect("extraField" in parsed).toBe(false);
		expect(parsed.accounts[0]).toBeDefined();
		expect("secretToken" in (parsed.accounts[0] ?? {})).toBe(false);

		const variants: SwitcherError[] = [
			"storageUnavailable",
			"keyringUnavailable",
			"operationInProgress",
			"accountNotFound",
			"cannotRemoveActiveAccount",
			"profileSnapshotMissing",
			"unauthenticated",
			"rateLimited",
			"apiUnavailable",
			"desktopNotFound",
			"desktopQuitFailed",
			"desktopLaunchFailed",
			"invalidConfig",
			"sshImportFailed",
		];

		for (const variant of variants) {
			const message = switcherErrorMessage(variant, "Fallback");
			expect(message).not.toBe(variant);
			expect(message).not.toBe("Fallback");
			expect(message.length).toBeGreaterThan(10);
		}

		expect(
			switcherErrorMessage({ IoError: { message: "disk full" } }, "Fallback"),
		).toBe("I/O error: disk full");
		expect(switcherErrorMessage({}, "Fallback")).toBe("Fallback");
		expect(
			switcherErrorMessage(
				new z.ZodError([
					{
						code: "custom",
						path: ["accounts"],
						message: "Invalid input",
					},
				]),
				"Fallback",
			),
		).toBe("Fallback");
	});

	it("hides the sidebar link and redirects /accounts/claude in non-Tauri runtime", async () => {
		vi.mocked(isTauriRuntime).mockReturnValue(false);

		renderPage("/accounts/claude");

		expect(
			await screen.findByRole("heading", { name: "Local agents" }),
		).toBeVisible();
		expect(
			screen.queryByRole("link", { name: "Claude accounts" }),
		).not.toBeInTheDocument();
		expect(
			screen.queryByRole("heading", { name: "Claude accounts" }),
		).not.toBeInTheDocument();
	});

	it("disables controls while a mutation or retry refetch is pending", async () => {
		const retryFetch = deferred<SwitcherStateView_Serialize>();
		const pendingSwitch = deferred<SwitcherStateView_Serialize>();
		let initialAttempt = true;

		mockIPC((command) => {
			switch (command) {
				case "get_claude_switcher_state":
				case "refresh_claude_desktop_quotas":
					if (initialAttempt) {
						initialAttempt = false;
						throw "storageUnavailable";
					}
					return retryFetch.promise;
				case "switch_claude_desktop_account":
					return pendingSwitch.promise;
				default:
					throw new Error(`Unexpected IPC: ${command}`);
			}
		});

		renderPage();
		const loadAlert = await screen.findByRole("alert");
		const retryButton = within(loadAlert).getByRole("button", {
			name: "Retry",
		});
		fireEvent.click(retryButton);

		await waitFor(() =>
			expect(
				screen.queryByRole("button", { name: "Retry" }),
			).not.toBeInTheDocument(),
		);
		expect(screen.getByRole("status")).toHaveTextContent(
			/Loading Claude accounts/i,
		);
		expect(screen.getByRole("button", { name: "Add account" })).toBeDisabled();

		const loaded = makeState({
			desktopRunning: false,
			accounts: [
				makeAccount({ uuid: "acct-1", displayName: "One", active: true }),
				makeAccount({ uuid: "acct-2", displayName: "Two", active: false }),
			],
		});
		retryFetch.resolve(loaded);

		const twoCard = await screen.findByRole("article", { name: "Two" });
		fireEvent.click(
			within(twoCard).getByRole("button", { name: "Switch to Two" }),
		);

		await waitFor(() =>
			expect(
				screen.getByRole("button", { name: "Add account" }),
			).toBeDisabled(),
		);
		expect(
			screen.getByRole("button", { name: "Refresh quotas" }),
		).toBeDisabled();
		expect(screen.getByRole("button", { name: "Import chats" })).toBeDisabled();
		expect(
			screen.getByRole("switch", { name: "Import SSH chats on switch" }),
		).toBeDisabled();
		expect(
			within(twoCard).getByRole("button", { name: "Switch to Two" }),
		).toBeDisabled();
		expect(
			within(twoCard).getByRole("button", { name: "Refresh quota for Two" }),
		).toBeDisabled();
		expect(
			within(twoCard).getByRole("button", { name: "Remove Two" }),
		).toBeDisabled();

		pendingSwitch.resolve(
			makeState({
				accounts: [
					makeAccount({ uuid: "acct-1", displayName: "One", active: false }),
					makeAccount({ uuid: "acct-2", displayName: "Two", active: true }),
				],
			}),
		);

		await waitFor(() =>
			expect(screen.getByRole("button", { name: "Add account" })).toBeEnabled(),
		);
	});

	it("keeps account cards visible and omits Retry on loaded-state mutation errors", async () => {
		let loaded = false;
		mockIPC((command) => {
			switch (command) {
				case "get_claude_switcher_state":
					loaded = true;
					return makeState({
						accounts: [
							makeAccount({ uuid: "acct-1", displayName: "One", active: true }),
							makeAccount({
								uuid: "acct-2",
								displayName: "Two",
								active: false,
							}),
						],
					});
				case "remove_claude_desktop_account":
					throw "cannotRemoveActiveAccount";
				case "refresh_claude_desktop_quotas":
					// The canonical query now loads through refresh; only the
					// manual Refresh button should surface the rate-limit error.
					if (!loaded) {
						loaded = true;
						return makeState({
							accounts: [
								makeAccount({
									uuid: "acct-1",
									displayName: "One",
									active: true,
								}),
								makeAccount({
									uuid: "acct-2",
									displayName: "Two",
									active: false,
								}),
							],
						});
					}
					throw "rateLimited";
				case "import_claude_desktop_chats":
					throw "sshImportFailed";
				default:
					throw new Error(`Unexpected IPC: ${command}`);
			}
		});

		renderPage();
		const twoCard = await screen.findByRole("article", { name: "Two" });

		fireEvent.click(
			within(twoCard).getByRole("button", { name: "Remove Two" }),
		);
		fireEvent.click(screen.getByRole("button", { name: /^Remove$/ }));
		const removeAlert = await screen.findByRole("alert");
		expect(removeAlert).toHaveTextContent(
			/Cannot remove the currently active account/i,
		);
		expect(
			within(removeAlert).queryByRole("button", { name: "Retry" }),
		).not.toBeInTheDocument();
		expect(screen.getByRole("article", { name: "One" })).toBeVisible();
		expect(screen.getByRole("article", { name: "Two" })).toBeVisible();

		fireEvent.click(screen.getByRole("button", { name: "Refresh quotas" }));
		await waitFor(() =>
			expect(screen.getByRole("alert")).toHaveTextContent(
				/Anthropic API rate limit reached/i,
			),
		);
		expect(
			within(screen.getByRole("alert")).queryByRole("button", {
				name: "Retry",
			}),
		).not.toBeInTheDocument();
		expect(screen.getByRole("article", { name: "One" })).toBeVisible();

		fireEvent.click(screen.getByRole("button", { name: "Import chats" }));
		fireEvent.click(
			await screen.findByRole("button", { name: "Close and continue" }),
		);
		await waitFor(() =>
			expect(screen.getByRole("alert")).toHaveTextContent(
				/Could not import SSH chats/i,
			),
		);
		expect(
			within(screen.getByRole("alert")).queryByRole("button", {
				name: "Retry",
			}),
		).not.toBeInTheDocument();
		expect(screen.getByRole("article", { name: "Two" })).toBeVisible();
	});

	it("keeps showing what a switch could not finish and reports an incomplete import as an error", async () => {
		const work = makeAccount({
			uuid: "acct-work",
			displayName: "Work",
			email: "work@example.com",
			active: false,
		});
		const state = makeState({
			accounts: [makeAccount(), work],
			desktopRunning: false,
		});
		mockIPC((command) => {
			switch (command) {
				case "list_agents":
				case "list_ssh_environments":
					return [];
				case "get_claude_switcher_state":
				case "refresh_claude_desktop_quotas":
					return state;
				case "switch_claude_desktop_account":
					return {
						...state,
						relaunchFailed: true,
						persistFailed: true,
						syncIssues: [{ code: "projects", path: "/x/spaces.json" }],
					};
				case "import_claude_desktop_chats":
					return {
						...state,
						syncIssues: [{ code: "chats", path: "/x/local_1.json" }],
					};
				default:
					throw new Error(`Unexpected IPC: ${command}`);
			}
		});

		renderPage();
		fireEvent.click(
			await screen.findByRole("button", { name: "Switch to Work" }),
		);

		expect(
			await screen.findByText("Projects not synced: /x/spaces.json"),
		).toBeVisible();
		expect(screen.getByText(/could not be reopened/)).toBeVisible();
		expect(screen.getByText(/could not save its own state/)).toBeVisible();
		expect(screen.getByText("Account switched, with warnings")).toBeVisible();

		const importButton = screen.getByRole("button", { name: "Import chats" });
		await waitFor(() => expect(importButton).toBeEnabled());
		fireEvent.click(importButton);

		expect(
			await screen.findByText("Chat not synced: /x/local_1.json"),
		).toBeVisible();
		expect(screen.getByText("Chat import was incomplete")).toBeVisible();
		expect(
			screen.queryByText("Projects not synced: /x/spaces.json"),
		).not.toBeInTheDocument();
	});

	it("renders uuid fallback, suppresses duplicate email subtitle, and rounds fractional quotas", async () => {
		const uuidOnly = makeAccount({
			uuid: "acct-uuid-only",
			displayName: "",
			email: "",
			plan: "",
			active: true,
			usage: {
				session: 42.36,
				sessionReset: "2026-12-01T18:00:00Z",
				weekly: 15.94,
				weeklyReset: "2026-12-07T00:00:00Z",
				checkedAt: "2026-12-01T13:00:00Z",
			},
		});
		const sameEmail = makeAccount({
			uuid: "acct-same-email",
			displayName: "same@example.com",
			email: "same@example.com",
			plan: "pro",
			active: false,
			usage: null,
		});

		mockIPC((command) => {
			if (
				command === "get_claude_switcher_state" ||
				command === "refresh_claude_desktop_quotas"
			) {
				return makeState({ accounts: [uuidOnly, sameEmail] });
			}
			throw new Error(`Unexpected IPC: ${command}`);
		});

		renderPage();

		const uuidCard = within(
			await screen.findByRole("article", { name: "acct-uuid-only" }),
		);
		expect(uuidCard.getByText("acct-uuid-only")).toBeVisible();
		expect(uuidCard.getByText("42%")).toBeVisible();
		expect(uuidCard.getByText("16%")).toBeVisible();

		const sameEmailCard = within(
			screen.getByRole("article", { name: "same@example.com" }),
		);
		expect(sameEmailCard.getAllByText("same@example.com")).toHaveLength(1);
	});

	it("reloads state on window focus after Add account and displays newly discovered account", async () => {
		const personal = makeAccount({
			uuid: "acct-personal",
			displayName: "Personal",
			active: true,
		});
		const discovered = makeAccount({
			uuid: "acct-discovered",
			displayName: "Discovered",
			email: "discovered@example.com",
			active: true,
		});

		const calls: string[] = [];
		let currentState = makeState({ accounts: [personal] });

		mockIPC((command) => {
			switch (command) {
				case "get_claude_switcher_state":
					calls.push(command);
					return currentState;
				case "refresh_claude_desktop_quotas":
					calls.push("get_claude_switcher_state");
					return currentState;
				case "add_claude_desktop_account":
					calls.push(command);
					currentState = makeState({
						accounts: [{ ...personal, active: false }],
						activeAccountId: null,
					});
					return currentState;
				default:
					throw new Error(`Unexpected IPC: ${command}`);
			}
		});

		renderPage();
		await screen.findByRole("article", { name: "Personal" });

		fireEvent.click(screen.getByRole("button", { name: "Add account" }));
		fireEvent.click(
			await screen.findByRole("button", { name: "Close and continue" }),
		);
		await waitFor(() => expect(calls).toContain("add_claude_desktop_account"));

		currentState = makeState({
			accounts: [{ ...personal, active: false }, discovered],
		});
		window.dispatchEvent(new Event("visibilitychange"));

		expect(
			await screen.findByRole("article", { name: "Discovered" }),
		).toBeVisible();
		expect(calls).toEqual([
			"get_claude_switcher_state",
			"add_claude_desktop_account",
			"get_claude_switcher_state",
		]);
	});
});
