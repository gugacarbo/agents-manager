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
		await screen.findByRole("button", { name: "Personal (Active)" });
		expect(
			screen.queryByRole("button", { name: "Switch to Work" }),
		).not.toBeInTheDocument();
		localStorage.setItem(
			"coding-plans-favorite-accounts",
			JSON.stringify(["claude:acct-work"]),
		);
		fireEvent(window, new Event("storage"));
		await screen.findByRole("button", { name: "Switch to Work" });
		expect(
			screen.queryByRole("button", { name: "Personal (Active)" }),
		).not.toBeInTheDocument();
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

	it("renders progress bars and compact reset times with hover details", async () => {
		vi.spyOn(Date, "now").mockReturnValue(Date.parse("2026-12-01T13:00:00Z"));
		const initialState = makeState([
			makeAccount({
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
			}),
			makeAccount(),
		]);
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

		await waitFor(() => {
			expect(
				screen.getByRole("button", { name: "Personal (Active)" }),
			).toHaveAttribute("aria-disabled", "true");
		});

		// Clicking the active account does not initiate a switch while remaining keyboard-focusable.
		const activeButton = screen.getByRole("button", {
			name: "Personal (Active)",
		});
		expect(activeButton).not.toBeDisabled();
		fireEvent.click(activeButton);
		expect(switchClaudeDesktopAccount).not.toHaveBeenCalled();

		// Header has no plan badge.
		const header = container.querySelector("header");
		expect(header).not.toBeNull();
		if (header) {
			expect(within(header).queryByText(/pro/i)).not.toBeInTheDocument();
		}

		// Account cards show 5h/7d labels, percentages, reset times, emails, and hover reset clock details.
		const list = screen.getByRole("list", { name: "Claude accounts" });
		const [firstProfile] = within(list).getAllByRole("listitem");
		if (!firstProfile) {
			throw new Error("expected at least one profile item");
		}
		expect(firstProfile).toContainElement(activeButton);
		expect(
			within(list).queryByText("Active", { exact: true }),
		).not.toBeInTheDocument();
		expect(
			within(firstProfile).getByText("personal@example.com"),
		).toHaveAttribute("title", "personal@example.com");
		expect(within(list).getAllByText("5h")).toHaveLength(2);
		expect(within(list).getAllByText("7d")).toHaveLength(2);
		expect(within(list).getByText("42%")).toBeInTheDocument();
		expect(within(list).getByText("15%")).toBeInTheDocument();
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
		expect(
			within(firstProfile)
				.getByText("Pro")
				.compareDocumentPosition(activeButton) &
				Node.DOCUMENT_POSITION_FOLLOWING,
		).toBeTruthy();
		expect(within(list).getByText("personal@example.com")).toBeInTheDocument();
		expect(within(list).getByText("work@example.com")).toBeInTheDocument();

		expect(
			within(list).getByText(
				formatHoverQuotaSegment("5h", 42, "2026-12-01T15:15:00Z", false),
			),
		).toBeInTheDocument();
		expect(
			within(list).getByText(
				formatHoverQuotaSegment("week", 15, "2026-12-05T17:00:00Z", true),
			),
		).toBeInTheDocument();

		// Switching prompts confirmation when Desktop is running, cancels on Cancel/Escape, and switches on confirm.
		fireEvent.click(screen.getByRole("button", { name: "Switch to Work" }));
		expect(switchClaudeDesktopAccount).not.toHaveBeenCalled();
		expect(
			screen.getByText("Close Claude Desktop and switch to Work?"),
		).toBeInTheDocument();
		expect(within(list).getByText("Work")).toBeInTheDocument();
		expect(within(list).getByText("work@example.com")).toBeVisible();

		fireEvent.keyDown(window, { key: "Escape" });
		expect(hideTrayMenu).not.toHaveBeenCalled();
		expect(
			screen.queryByRole("button", { name: "Close & switch" }),
		).not.toBeInTheDocument();

		fireEvent.click(screen.getByRole("button", { name: "Switch to Work" }));
		fireEvent.click(screen.getByRole("button", { name: "Close & switch" }));
		await waitFor(() => {
			expect(switchClaudeDesktopAccount).toHaveBeenCalledWith("acct-work");
			const [first] = within(list).getAllByRole("listitem");
			expect(first).toContainElement(
				screen.getByRole("button", { name: "Work (Active)" }),
			);
		});

		fireEvent.click(screen.getByRole("button", { name: "Refresh quotas" }));
		await waitFor(() => {
			expect(refreshClaudeDesktopQuotas).toHaveBeenCalledWith(null, true);
		});

		fireEvent.click(
			screen.getByRole("button", { name: "Open Agents Manager" }),
		);
		expect(openMainWindow).toHaveBeenCalledTimes(1);

		// Quit shows Cancel / Confirm quit instead of exiting immediately.
		fireEvent.click(screen.getByRole("button", { name: "Quit" }));
		expect(quitApp).not.toHaveBeenCalled();
		expect(
			screen.queryByRole("button", { name: "Quit" }),
		).not.toBeInTheDocument();
		expect(screen.getByRole("button", { name: "Cancel" })).toBeInTheDocument();
		expect(
			screen.getByRole("button", { name: "Confirm quit" }),
		).toBeInTheDocument();

		// Cancel restores the Quit button without exiting.
		fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
		expect(quitApp).not.toHaveBeenCalled();
		expect(screen.getByRole("button", { name: "Quit" })).toBeInTheDocument();

		// Confirming actually quits.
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

	it("switches immediately without confirmation when Desktop is closed", async () => {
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
		await waitFor(() => {
			expect(switchClaudeDesktopAccount).toHaveBeenCalledWith("acct-work");
		});
		expect(
			screen.queryByRole("button", { name: "Close & switch" }),
		).not.toBeInTheDocument();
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

	it("clears hovered card and menu pointer state when pointer leaves rapidly", async () => {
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
		await waitFor(() => {
			expect(
				screen.getByRole("button", { name: "Switch to Work" }),
			).toBeInTheDocument();
		});

		const trayRoot = container.querySelector<HTMLElement>(".group\\/tray");
		const personalCard = container.querySelector<HTMLElement>(
			'[data-account-id="acct-personal"]',
		);
		const workCard = container.querySelector<HTMLElement>(
			'[data-account-id="acct-work"]',
		);
		expect(trayRoot).not.toBeNull();
		expect(personalCard).not.toBeNull();
		expect(workCard).not.toBeNull();
		if (!trayRoot || !personalCard || !workCard) return;

		fireEvent.mouseMove(workCard);
		expect(trayRoot).toHaveAttribute("data-pointer-inside", "true");
		expect(workCard).toHaveAttribute("data-hovered", "true");
		expect(personalCard).not.toHaveAttribute("data-hovered");

		// Moving directly to the header clears item hover without leaving the menu.
		fireEvent.mouseMove(
			screen.getByRole("button", { name: "Open Agents Manager" }),
		);
		expect(trayRoot).toHaveAttribute("data-pointer-inside", "true");
		expect(workCard).not.toHaveAttribute("data-hovered");

		// Leaving the document clears both card and menu pointer-inside flags.
		fireEvent.mouseMove(personalCard);
		expect(personalCard).toHaveAttribute("data-hovered", "true");
		fireEvent.mouseLeave(document.documentElement);
		expect(trayRoot).not.toHaveAttribute("data-pointer-inside");
		expect(personalCard).not.toHaveAttribute("data-hovered");

		// Native GTK pointer-leave notification clears hover even without DOM leave events.
		fireEvent.mouseMove(workCard);
		expect(workCard).toHaveAttribute("data-hovered", "true");
		act(() => {
			triggerNativeLeave?.();
		});
		expect(trayRoot).not.toHaveAttribute("data-pointer-inside");
		expect(workCard).not.toHaveAttribute("data-hovered");
	});

	it("pins an account to the primary tray icon and toggles extra tray icons", async () => {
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

	it("shows enabled system monitor sensors in the tray menu", async () => {
		const iconState = {
			primaryAccountKey: null,
			effectivePrimaryAccountKey: "claude:acct-personal",
			extrasExpanded: false,
			canExpandExtras: true,
			monitorIconsExpanded: true,
			canExpandMonitorIcons: true,
		};
		vi.mocked(getTrayIconState).mockResolvedValue(iconState);
		renderTrayMenu();

		expect(
			await screen.findByRole("region", {
				name: "Enabled system monitor sensors",
			}),
		).toBeVisible();
		expect(screen.getByRole("img", { name: /CPU: —/ })).toBeVisible();
		expect(
			screen.getByRole("button", { name: "Hide system monitor sensors" }),
		).toBeVisible();
		vi.mocked(getTrayIconState).mockResolvedValue({
			...iconState,
			monitorIconsExpanded: false,
		});
	});
});
