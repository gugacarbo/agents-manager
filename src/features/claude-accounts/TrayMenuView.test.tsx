import {
	focusManager,
	QueryClient,
	QueryClientProvider,
} from "@tanstack/react-query";
import {
	act,
	cleanup,
	fireEvent,
	render,
	screen,
	waitFor,
	within,
} from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { registerFocusRefetch } from "@/lib/hooks/account-sync";
import type {
	SwitcherAccount_Serialize,
	SwitcherStateView_Serialize,
} from "@/lib/ipc/claude-accounts";
import {
	refreshAllClaudeSwitcherQuotas,
	refreshClaudeDesktopQuotas,
	switchClaudeDesktopAccount,
} from "@/lib/ipc/claude-accounts";
import { getSystemMetrics } from "@/lib/ipc/system-monitor";
import {
	getTrayIconState,
	hideTrayMenu,
	listenTrayIconState,
	listenTrayPointerLeave,
	openMainWindow,
	quitApp,
	resizeTrayMenu,
	setPrimaryTrayAccount,
	syncTrayFavorites,
	toggleExtraTrayIcons,
} from "@/lib/ipc/tray";
import { formatHoverQuotaSegment } from "@/lib/utils/quota-reset";
import { TrayMenuView } from "./TrayMenuView";

vi.mock("@/lib/ipc/claude-accounts", async (importOriginal) => {
	const actual =
		await importOriginal<typeof import("@/lib/ipc/claude-accounts")>();
	return {
		...actual,
		refreshAllClaudeSwitcherQuotas: vi.fn(),
		refreshClaudeDesktopQuotas: vi.fn(),
		switchClaudeDesktopAccount: vi.fn(),
	};
});

vi.mock("@/lib/ipc/tray", () => ({
	trayIconStateQueryKey: ["tray-icon-state"] as const,
	openMainWindow: vi.fn(async () => {}),
	hideTrayMenu: vi.fn(async () => {}),
	resizeTrayMenu: vi.fn(async () => {}),
	quitApp: vi.fn(async () => {}),
	listenTrayPointerLeave: vi.fn(async () => () => {}),
	listenTrayIconState: vi.fn(async () => () => {}),
	getTrayIconState: vi.fn(async () => ({
		primaryAccountKey: null,
		effectivePrimaryAccountKey: "claude:acct-personal",
		extrasExpanded: false,
		canExpandExtras: true,
		monitorIconsExpanded: false,
		canExpandMonitorIcons: true,
	})),
	setPrimaryTrayAccount: vi.fn(async (accountKey: string | null) => ({
		primaryAccountKey: accountKey,
		effectivePrimaryAccountKey: accountKey ?? "claude:acct-personal",
		extrasExpanded: false,
		canExpandExtras: true,
		monitorIconsExpanded: false,
		canExpandMonitorIcons: true,
	})),
	syncTrayFavorites: vi.fn(async () => ({
		primaryAccountKey: null,
		effectivePrimaryAccountKey: "claude:acct-personal",
		extrasExpanded: false,
		canExpandExtras: true,
		monitorIconsExpanded: false,
		canExpandMonitorIcons: true,
	})),
	syncTrayMonitorMetrics: vi.fn(async () => ({
		primaryAccountKey: null,
		effectivePrimaryAccountKey: "claude:acct-personal",
		extrasExpanded: false,
		canExpandExtras: true,
		monitorIconsExpanded: false,
		canExpandMonitorIcons: true,
	})),
	toggleExtraTrayIcons: vi.fn(async () => ({
		primaryAccountKey: null,
		effectivePrimaryAccountKey: "claude:acct-personal",
		extrasExpanded: true,
		canExpandExtras: true,
		monitorIconsExpanded: false,
		canExpandMonitorIcons: true,
	})),
	toggleMonitorTrayIcons: vi.fn(async () => ({
		primaryAccountKey: null,
		effectivePrimaryAccountKey: "claude:acct-personal",
		extrasExpanded: false,
		canExpandExtras: true,
		monitorIconsExpanded: true,
		canExpandMonitorIcons: true,
	})),
}));

vi.mock("@/lib/ipc/system-monitor", () => ({
	getSystemMetrics: vi.fn(async () => ({})),
	listenSystemMonitorEnabledChanged: vi.fn(async () => () => {}),
}));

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
			sessionReset: "2026-12-01T15:15:00Z",
			weekly: 15,
			weeklyReset: "2026-12-05T17:00:00Z",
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
	accounts: SwitcherAccount_Serialize[],
	activeAccountId: string | null = accounts.find((a) => a.active)?.uuid ?? null,
): SwitcherStateView_Serialize {
	return {
		accounts,
		activeAccountId,
		sshImport: false,
		lastSwitchAt: null,
		desktopRunning: true,
		persistFailed: false,
		relaunchFailed: false,
		syncIssues: [],
	};
}

function renderTrayMenu() {
	const queryClient = new QueryClient({
		defaultOptions: {
			queries: { retry: false },
		},
	});
	return render(
		<QueryClientProvider client={queryClient}>
			<TrayMenuView />
		</QueryClientProvider>,
	);
}

describe("TrayMenuView", () => {
	beforeEach(() => {
		localStorage.setItem(
			"coding-plans-favorite-accounts",
			JSON.stringify(["claude:acct-personal", "claude:acct-work"]),
		);
	});
	afterEach(() => {
		cleanup();
		vi.restoreAllMocks();
		vi.clearAllMocks();
	});

	it("shows only favorite Claude accounts and updates when favorites change", async () => {
		localStorage.setItem(
			"coding-plans-favorite-accounts",
			JSON.stringify(["claude:acct-personal"]),
		);
		vi.mocked(refreshAllClaudeSwitcherQuotas).mockResolvedValue(
			makeState([
				makeAccount(),
				makeAccount({ uuid: "acct-work", displayName: "Work", active: false }),
			]),
		);
		renderTrayMenu();
		expect(await screen.findByText("Personal")).toBeInTheDocument();
		expect(screen.getByText("Active")).toBeInTheDocument();
		expect(
			screen.queryByRole("button", { name: "Switch to Work" }),
		).not.toBeInTheDocument();
		localStorage.setItem(
			"coding-plans-favorite-accounts",
			JSON.stringify(["claude:acct-work"]),
		);
		fireEvent(window, new Event("storage"));
		await screen.findByRole("button", { name: "Switch to Work" });
		expect(screen.queryByText("Personal")).not.toBeInTheDocument();
	});

	it("shows current quotas when the tray is opened again", async () => {
		registerFocusRefetch();
		const openedAt = Date.parse("2026-12-01T13:00:00Z");
		const clock = vi.spyOn(Date, "now").mockReturnValue(openedAt);
		vi.mocked(refreshAllClaudeSwitcherQuotas).mockResolvedValue(
			makeState([makeAccount()]),
		);
		renderTrayMenu();
		expect(await screen.findByText("42%")).toBeInTheDocument();

		const later = makeAccount();
		if (later.usage) later.usage.session = 77;
		vi.mocked(refreshAllClaudeSwitcherQuotas).mockResolvedValue(
			makeState([later]),
		);
		clock.mockReturnValue(openedAt + 10 * 60_000);
		// The hidden tray window is only focused again, never remounted.
		act(() => {
			window.dispatchEvent(new Event("blur"));
			focusManager.setFocused(undefined);
			window.dispatchEvent(new Event("focus"));
		});

		expect(await screen.findByText("77%")).toBeInTheDocument();
	});

	it("renders the full tray workflow: quotas, confirm, switch notice, refresh, app, and quit", async () => {
		vi.spyOn(Date, "now").mockReturnValue(Date.parse("2026-12-01T13:00:00Z"));
		const initialState = makeState([makeWorkAccount(), makeAccount()]);
		const switchedState = makeState(
			initialState.accounts.map((a) => ({
				...a,
				active: a.uuid === "acct-work",
			})),
			"acct-work",
		);

		vi.mocked(refreshAllClaudeSwitcherQuotas).mockResolvedValue(initialState);
		vi.mocked(switchClaudeDesktopAccount).mockResolvedValue(switchedState);
		vi.mocked(refreshClaudeDesktopQuotas).mockResolvedValue(initialState);

		const { container } = renderTrayMenu();

		await screen.findByText("42%");
		const list = screen.getByRole("list", { name: "Claude accounts" });
		// Active account is a labeled card, not a clickable button.
		expect(
			screen.queryByRole("button", { name: "Personal (Active)" }),
		).not.toBeInTheDocument();
		expect(screen.getAllByText("Active", { exact: true })).toHaveLength(1);
		expect(screen.getAllByText("Showing quota used")).toHaveLength(1);

		// Header has no plan badge.
		const header = container.querySelector("header");
		expect(header).not.toBeNull();
		if (header) {
			expect(within(header).queryByText(/pro/i)).not.toBeInTheDocument();
		}

		const [firstProfile] = within(list).getAllByRole("listitem");
		if (!firstProfile) throw new Error("expected at least one profile item");
		expect(firstProfile).toContainElement(
			within(firstProfile).getByText("Active"),
		);
		expect(
			within(firstProfile).getByText("personal@example.com"),
		).toHaveAttribute("title", "personal@example.com");
		expect(within(list).getAllByText("5h session")).toHaveLength(2);
		expect(within(list).getAllByText("7d week")).toHaveLength(2);
		expect(within(list).getAllByText("42%")).toHaveLength(1);
		expect(within(list).getAllByText("15%")).toHaveLength(1);
		expect(within(firstProfile).getByText("2h 15min")).toBeVisible();
		expect(
			within(firstProfile).getByText(
				new Intl.DateTimeFormat("en", {
					day: "2-digit",
					month: "2-digit",
				}).format(new Date("2026-12-05T17:00:00Z")),
			),
		).toBeVisible();
		expect(within(list).getByText("30min")).toBeVisible();
		expect(within(list).queryByText(/\bused\b/i)).not.toBeInTheDocument();
		expect(within(firstProfile).getByText("Pro")).toBeInTheDocument();
		expect(within(list).getByText("personal@example.com")).toBeInTheDocument();
		expect(within(list).getByText("work@example.com")).toBeInTheDocument();
		expect(screen.getByText(/^Updated /)).toBeVisible();

		const sessionRow = within(firstProfile)
			.getByText("5h session")
			.closest("button");
		expect(sessionRow).not.toBeNull();
		if (sessionRow) fireEvent.focus(sessionRow);
		expect(
			await screen.findByText(
				formatHoverQuotaSegment(
					"5h session",
					42,
					"2026-12-01T15:15:00Z",
					false,
				),
			),
		).toBeInTheDocument();
		const weekRow = within(firstProfile).getByText("7d week").closest("button");
		expect(weekRow).not.toBeNull();
		if (weekRow) fireEvent.focus(weekRow);
		expect(
			await screen.findByText(
				formatHoverQuotaSegment("7d week", 15, "2026-12-05T17:00:00Z", true),
			),
		).toBeInTheDocument();

		// Switching prompts a full explanation when Desktop is running; Escape cancels first.
		fireEvent.click(screen.getByRole("button", { name: "Switch to Work" }));
		expect(switchClaudeDesktopAccount).not.toHaveBeenCalled();
		expect(
			screen.getByText(
				"Close Claude Desktop and switch to Work? Claude Desktop reopens with that account.",
			),
		).toBeInTheDocument();
		expect(
			screen.getByRole("button", { name: "Close & switch" }),
		).toBeInTheDocument();
		fireEvent.keyDown(window, { key: "Escape" });
		expect(hideTrayMenu).not.toHaveBeenCalled();
		expect(
			screen.queryByRole("button", { name: "Close & switch" }),
		).not.toBeInTheDocument();

		fireEvent.click(screen.getByRole("button", { name: "Switch to Work" }));
		fireEvent.click(screen.getByRole("button", { name: "Close & switch" }));
		await waitFor(() => {
			expect(switchClaudeDesktopAccount).toHaveBeenCalledWith("acct-work");
		});
		expect(await screen.findByText("Switched to Work.")).toBeVisible();
		expect(
			screen.getByRole("button", { name: "Switch to Personal" }),
		).toBeVisible();

		// Switch back asks for confirmation again instead of silently changing accounts.
		fireEvent.click(screen.getByRole("button", { name: "Switch back" }));
		expect(
			screen.getByText(
				"Close Claude Desktop and switch to Personal? Claude Desktop reopens with that account.",
			),
		).toBeInTheDocument();
		fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
		expect(
			screen.queryByText("Close Claude Desktop and switch to Personal?", {
				exact: false,
			}),
		).not.toBeInTheDocument();

		fireEvent.click(screen.getByRole("button", { name: "Refresh quotas" }));
		await waitFor(() => {
			expect(refreshClaudeDesktopQuotas).toHaveBeenCalledWith(null, true);
		});

		fireEvent.click(
			screen.getByRole("button", { name: "Open Agents Manager" }),
		);
		expect(openMainWindow).toHaveBeenCalledTimes(1);

		// Quit explains its consequence and waits for confirmation.
		fireEvent.click(screen.getByRole("button", { name: "Quit" }));
		expect(quitApp).not.toHaveBeenCalled();
		expect(
			screen.getByText(
				"Closes Agents Manager. Claude Desktop and running agents stay open.",
			),
		).toBeInTheDocument();
		expect(
			screen.queryByRole("button", { name: "Quit" }),
		).not.toBeInTheDocument();
		expect(screen.getByRole("button", { name: "Cancel" })).toBeInTheDocument();
		expect(
			screen.getByRole("button", { name: "Confirm quit" }),
		).toBeInTheDocument();

		fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
		expect(quitApp).not.toHaveBeenCalled();
		expect(screen.getByRole("button", { name: "Quit" })).toBeInTheDocument();

		fireEvent.click(screen.getByRole("button", { name: "Quit" }));
		fireEvent.click(screen.getByRole("button", { name: "Confirm quit" }));
		expect(quitApp).toHaveBeenCalledTimes(1);

		// Escape cancels quit confirmation first, then hides the menu.
		fireEvent.keyDown(window, { key: "Escape" });
		expect(hideTrayMenu).not.toHaveBeenCalled();
		expect(screen.getByRole("button", { name: "Quit" })).toBeInTheDocument();

		fireEvent.keyDown(window, { key: "Escape" });
		expect(hideTrayMenu).toHaveBeenCalledTimes(1);
	});

	it("always confirms before switching, even when Desktop is closed", async () => {
		const closedState = makeState(
			[
				makeAccount({ active: true }),
				makeAccount({
					uuid: "acct-work",
					orgUuid: "org-work",
					displayName: "Work",
					email: "work@example.com",
					active: false,
				}),
			],
			"acct-personal",
		);
		closedState.desktopRunning = false;
		vi.mocked(refreshAllClaudeSwitcherQuotas).mockResolvedValue(closedState);
		vi.mocked(switchClaudeDesktopAccount).mockResolvedValue(closedState);

		renderTrayMenu();
		await waitFor(() => {
			expect(
				screen.getByRole("button", { name: "Switch to Work" }),
			).toBeEnabled();
		});

		fireEvent.click(screen.getByRole("button", { name: "Switch to Work" }));
		expect(switchClaudeDesktopAccount).not.toHaveBeenCalled();
		expect(
			screen.getByText(
				"Switch to Work? Claude Desktop is closed; the next launch uses that account.",
			),
		).toBeInTheDocument();
		expect(
			screen.queryByRole("button", { name: "Close & switch" }),
		).not.toBeInTheDocument();

		fireEvent.click(screen.getByRole("button", { name: "Switch" }));
		await waitFor(() => {
			expect(switchClaudeDesktopAccount).toHaveBeenCalledWith("acct-work");
		});
	});

	it("resizes the tray window to content height capped at 400px", async () => {
		vi.mocked(refreshAllClaudeSwitcherQuotas).mockResolvedValue(
			makeState([makeAccount()]),
		);
		const offsetSpy = vi
			.spyOn(HTMLElement.prototype, "offsetHeight", "get")
			.mockReturnValue(285);

		try {
			renderTrayMenu();
			await waitFor(() => {
				expect(resizeTrayMenu).toHaveBeenCalledWith(285);
			});
		} finally {
			offsetSpy.mockRestore();
		}
	});

	it("clears open confirmations on native pointer leave without pointer hover state", async () => {
		let triggerNativeLeave: (() => void) | null = null;
		vi.mocked(listenTrayPointerLeave).mockImplementation(async (onLeave) => {
			triggerNativeLeave = onLeave;
			return () => {};
		});
		vi.mocked(refreshAllClaudeSwitcherQuotas).mockResolvedValue(
			makeState([
				makeAccount(),
				makeAccount({
					uuid: "acct-work",
					orgUuid: "org-work",
					displayName: "Work",
					email: "work@example.com",
					active: false,
				}),
			]),
		);

		const { container } = renderTrayMenu();
		await screen.findByRole("button", { name: "Switch to Work" });
		expect(container.querySelector("[data-pointer-inside]")).toBeNull();
		expect(container.querySelector("[data-hovered]")).toBeNull();

		fireEvent.click(screen.getByRole("button", { name: "Switch to Work" }));
		expect(
			screen.getByRole("button", { name: "Close & switch" }),
		).toBeInTheDocument();

		act(() => {
			triggerNativeLeave?.();
		});
		expect(
			screen.queryByRole("button", { name: "Close & switch" }),
		).not.toBeInTheDocument();
		expect(hideTrayMenu).not.toHaveBeenCalled();
	});

	it("pins an account to the primary tray icon and toggles labeled header controls", async () => {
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
		});
		vi.mocked(refreshAllClaudeSwitcherQuotas).mockResolvedValue(
			makeState([personal, work], "acct-personal"),
		);

		renderTrayMenu();

		await screen.findByText("Work");
		expect(getTrayIconState).toHaveBeenCalled();
		expect(listenTrayIconState).toHaveBeenCalled();
		expect(syncTrayFavorites).toHaveBeenCalledWith([
			"claude:acct-personal",
			"claude:acct-work",
		]);
		const monitorToggle = screen.getByRole("button", {
			name: "Show enabled system monitor sensors",
		});
		expect(monitorToggle).toHaveTextContent("Monitor");
		const extrasToggle = screen.getByRole("button", {
			name: "Show extra tray icons",
		});
		expect(extrasToggle).toHaveTextContent("Extras");

		fireEvent.click(
			screen.getByRole("button", { name: "Show Work in tray icon" }),
		);
		await waitFor(() => {
			expect(setPrimaryTrayAccount).toHaveBeenCalledWith("claude:acct-work");
		});
		expect(switchClaudeDesktopAccount).not.toHaveBeenCalled();

		const extrasBtn = await screen.findByRole("button", {
			name: "Show extra tray icons",
		});
		fireEvent.click(extrasBtn);
		await waitFor(() => {
			expect(toggleExtraTrayIcons).toHaveBeenCalledTimes(1);
		});
	});

	it("shows enabled system monitor sensors after accounts and reports failures with retry", async () => {
		const iconState = {
			primaryAccountKey: null,
			effectivePrimaryAccountKey: "claude:acct-personal",
			extrasExpanded: false,
			canExpandExtras: true,
			monitorIconsExpanded: true,
			canExpandMonitorIcons: true,
		};
		vi.mocked(getTrayIconState).mockResolvedValue(iconState);
		vi.mocked(refreshAllClaudeSwitcherQuotas).mockResolvedValue(
			makeState([makeAccount()]),
		);
		vi.mocked(getSystemMetrics).mockRejectedValueOnce(new Error("boom"));
		renderTrayMenu();

		const region = await screen.findByRole("region", {
			name: "Enabled system monitor sensors",
		});
		const list = await screen.findByRole("list", { name: "Claude accounts" });
		expect(
			list.compareDocumentPosition(region) & Node.DOCUMENT_POSITION_FOLLOWING,
		).toBeTruthy();
		expect(
			screen.getByRole("button", { name: "Hide system monitor sensors" }),
		).toBeVisible();
		expect(await screen.findByText("Telemetry unavailable")).toBeVisible();
		fireEvent.click(screen.getByRole("button", { name: "Retry" }));
		await waitFor(() => {
			expect(getSystemMetrics).toHaveBeenCalledTimes(2);
		});
		expect(await screen.findByRole("button", { name: /CPU: —/ })).toBeVisible();
	});

	it("offers an open-app call to action when there are no favorites", async () => {
		localStorage.removeItem("coding-plans-favorite-accounts");
		vi.mocked(refreshAllClaudeSwitcherQuotas).mockResolvedValue(
			makeState([makeAccount()]),
		);
		renderTrayMenu();

		expect(
			await screen.findByText("No favorite accounts yet."),
		).toBeInTheDocument();
		expect(
			screen.getByText(
				"Use the star on an account to add it to favorites. They appear here and in the tray.",
			),
		).toBeInTheDocument();
		fireEvent.click(
			screen.getByRole("button", {
				name: "Pick favorites in Agents Manager",
			}),
		);
		expect(openMainWindow).toHaveBeenCalledTimes(1);
	});
});

function makeWorkAccount(): SwitcherAccount_Serialize {
	return makeAccount({
		uuid: "acct-work",
		orgUuid: "org-work",
		displayName: "Work",
		email: "work@example.com",
		plan: "max",
		active: false,
		usage: {
			session: 10,
			sessionReset: "2026-12-01T13:30:00Z",
			weekly: 25,
			weeklyReset: null,
			checkedAt: "2026-12-01T13:00:00Z",
		},
	});
}
