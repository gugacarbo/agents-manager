import { HotkeysProvider } from "@tanstack/react-hotkeys";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { createMemoryHistory, RouterProvider } from "@tanstack/react-router";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { cleanup, render, screen, within } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import { i18n } from "@/lib/i18n";
import type { SwitcherStateView_Serialize } from "@/lib/ipc/claude-accounts";
import { appHotkeys } from "@/lib/utils/app-hotkeys";
import { createAppRouter } from "@/router";

function renderAppAt(path = "/") {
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
	localStorage.removeItem("coding-plans-favorite-accounts");
	delete (window as { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__;
});

describe("ClaudeSidebarAccounts", () => {
	it("renders each account with a combined tray-style usage indicator", async () => {
		localStorage.setItem(
			"coding-plans-favorite-accounts",
			JSON.stringify(["claude:acct-personal"]),
		);
		const state: SwitcherStateView_Serialize = {
			accounts: [
				{
					uuid: "acct-personal",
					orgUuid: "org-1",
					displayName: "Personal",
					email: "personal@example.com",
					plan: "Max",
					active: true,
					usage: {
						session: 42,
						sessionReset: "2026-12-02T20:00:00Z",
						weekly: 15,
						weeklyReset: "2026-12-07T00:00:00Z",
						checkedAt: "2026-12-02T15:00:00Z",
					},
					problem: null,
					quotaIcon: {
						outerPct: 42,
						outerTone: "normal",
						outerTrackTone: "neutral",
						innerPct: 100 / 6,
						innerTone: "normal",
						innerTrackTone: "neutral",
						showExclamation: false,
						offline: false,
					},
				},
				{
					uuid: "acct-work",
					orgUuid: "org-2",
					displayName: "Work",
					email: "work@example.com",
					plan: "Pro",
					active: false,
					usage: {
						session: 90,
						sessionReset: "2026-12-02T20:00:00Z",
						weekly: null,
						weeklyReset: null,
						checkedAt: "2026-12-02T15:00:00Z",
					},
					problem: null,
					quotaIcon: {
						outerPct: 40,
						outerTone: "critical",
						outerTrackTone: "critical",
						innerPct: 0,
						innerTone: "normal",
						innerTrackTone: "neutral",
						showExclamation: false,
						offline: false,
					},
				},
			],
			activeAccountId: "acct-personal",
			sshImport: false,
			lastSwitchAt: null,
			desktopRunning: true,
			persistFailed: false,
			relaunchFailed: false,
			syncIssues: [],
		};

		mockIPC((command) => {
			if (
				command === "get_claude_switcher_state" ||
				command === "refresh_claude_desktop_quotas"
			)
				return state;
			if (command === "list_agents" || command === "list_ssh_environments") {
				return [];
			}
			return [];
		});

		renderAppAt("/");

		const sidebarLimits = await screen.findByRole("region", {
			name: "Claude account limits",
		});
		const personalLink = within(sidebarLimits).getByRole("link", {
			name: "Personal: 5h 42% used, 7d 15% used",
		});
		const personalNested = within(personalLink).getByRole("img", {
			name: "5h 42% used, 7d 15% used",
		});
		expect(within(personalLink).getAllByRole("img")).toHaveLength(1);
		expect(within(personalLink).getByText("42%")).toBeInTheDocument();
		expect(within(personalLink).getByText("15%")).toBeInTheDocument();
		expect(
			Number(
				personalNested
					.querySelector('[data-quota="5h"]')
					?.getAttribute("stroke-dasharray")
					?.split(" ")[0],
			),
		).toBeCloseTo(42);
		expect(
			Number(
				personalNested
					.querySelector('[data-quota="7d"]')
					?.getAttribute("height"),
			),
		).toBeCloseTo(62 / 6);

		expect(
			within(sidebarLimits).queryByRole("link", { name: /Work/ }),
		).not.toBeInTheDocument();
	});

	it("shows the remaining suffix in pt-BR when remaining quota is preferred", async () => {
		localStorage.setItem("agents-manager-quota-display", "remaining");
		await i18n.changeLanguage("pt-BR");
		try {
			const state: SwitcherStateView_Serialize = {
				accounts: [
					{
						uuid: "acct-personal",
						orgUuid: "org-1",
						displayName: "Personal",
						email: "personal@example.com",
						plan: "Max",
						active: true,
						usage: {
							session: 42,
							sessionReset: "2026-12-02T20:00:00Z",
							weekly: 15,
							weeklyReset: "2026-12-07T00:00:00Z",
							checkedAt: "2026-12-02T15:00:00Z",
						},
						problem: null,
						quotaIcon: {
							outerPct: 42,
							outerTone: "normal",
							outerTrackTone: "neutral",
							innerPct: 100 / 6,
							innerTone: "normal",
							innerTrackTone: "neutral",
							showExclamation: false,
							offline: false,
						},
					},
				],
				activeAccountId: "acct-personal",
				sshImport: false,
				lastSwitchAt: null,
				desktopRunning: true,
				persistFailed: false,
				relaunchFailed: false,
				syncIssues: [],
			};
			localStorage.setItem(
				"coding-plans-favorite-accounts",
				JSON.stringify(["claude:acct-personal"]),
			);
			mockIPC((command) => {
				if (
					command === "get_claude_switcher_state" ||
					command === "refresh_claude_desktop_quotas"
				)
					return state;
				return [];
			});

			renderAppAt("/");

			await screen.findByRole("link", { name: /Personal/ });
			const expectedDetail = i18n.t("codingPlans.providerremaining", {
				provider: "Claude",
			});
			expect(
				screen.getByText(expectedDetail, { exact: false }),
			).toBeInTheDocument();
		} finally {
			localStorage.removeItem("agents-manager-quota-display");
			await i18n.changeLanguage("en");
		}
	});

	it("stays hidden outside desktop runtime or when no accounts are saved", async () => {
		renderAppAt("/");
		expect(
			screen.queryByRole("region", { name: "Claude account limits" }),
		).not.toBeInTheDocument();
	});
});
