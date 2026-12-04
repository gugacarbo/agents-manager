import { HotkeysProvider } from "@tanstack/react-hotkeys";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { createMemoryHistory, RouterProvider } from "@tanstack/react-router";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { cleanup, render, screen, within } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import { appHotkeys } from "@/lib/app-hotkeys";
import type { SwitcherStateView_Serialize } from "@/lib/claude-accounts";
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
	delete (window as { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__;
});

describe("ClaudeSidebarAccounts", () => {
	it("renders accounts with circular quota-usage rings in the bottom of the sidebar", async () => {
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
				},
			],
			activeAccountId: "acct-personal",
			sshImport: false,
			lastSwitchAt: null,
			desktopRunning: true,
		};

		mockIPC((command) => {
			if (command === "get_claude_switcher_state") return state;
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
		expect(
			within(personalLink).getByRole("img", { name: "5h 42% used" }),
		).toBeInTheDocument();
		expect(
			within(personalLink).getByRole("img", { name: "7d 15% used" }),
		).toBeInTheDocument();
		const personalNested = within(personalLink).getByRole("img", {
			name: "5h 42% used, 7d 15% used",
		});
		const personalCircles = personalNested.querySelectorAll("circle");
		expect(personalCircles).toHaveLength(4);
		expect(Number(personalCircles[0].getAttribute("r"))).toBeGreaterThan(
			Number(personalCircles[2].getAttribute("r")),
		);

		const workLink = within(sidebarLimits).getByRole("link", {
			name: "Work: 5h 90% used, 7d Unavailable",
		});
		const highUsageRing = within(workLink).getByRole("img", {
			name: "5h 90% used",
		});
		expect(
			highUsageRing.querySelector("circle.stroke-destructive"),
		).not.toBeNull();
		expect(
			within(workLink).getByRole("img", { name: "7d unavailable" }),
		).toBeInTheDocument();
		const workNested = within(workLink).getByRole("img", {
			name: "5h 90% used, 7d unavailable",
		});
		expect(
			workNested.querySelector("circle.stroke-destructive"),
		).not.toBeNull();
	});

	it("stays hidden outside desktop runtime or when no accounts are saved", async () => {
		renderAppAt("/");
		expect(
			screen.queryByRole("region", { name: "Claude account limits" }),
		).not.toBeInTheDocument();
	});
});
