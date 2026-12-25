import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { TooltipProvider } from "@/components/ui/tooltip";
import type { SwitcherAccount_Serialize } from "@/lib/ipc/claude-accounts";
import { TrayClaudeAccounts } from "./TrayClaudeAccounts";

const account = {
	uuid: "a1",
	orgUuid: "o1",
	displayName: "Personal",
	email: "p@example.com",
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
} as unknown as SwitcherAccount_Serialize;

afterEach(() => {
	cleanup();
	localStorage.clear();
	vi.clearAllMocks();
});

describe("TrayClaudeAccounts", () => {
	it("renders readable window labels, last update time, and no switch action", () => {
		render(
			<TooltipProvider>
				<TrayClaudeAccounts
					accounts={[
						account,
						{
							...account,
							uuid: "a2",
							displayName: "Work",
							email: "w@example.com",
							active: false,
						},
					]}
					nowMs={Date.parse("2026-12-01T13:00:00Z")}
					isBusy={false}
					onSelectPrimaryAccount={() => {}}
				/>
			</TooltipProvider>,
		);

		expect(screen.getByRole("heading", { name: "Claude" })).toBeVisible();
		expect(screen.getByText(/^Updated /)).toBeInTheDocument();
		expect(screen.getAllByText("5h session")).toHaveLength(2);
		expect(screen.getAllByText("7d week")).toHaveLength(2);
		expect(screen.getAllByText("42%")).toHaveLength(2);
		expect(
			screen.queryByRole("button", { name: "Switch to Work" }),
		).not.toBeInTheDocument();
		expect(
			screen.getByRole("button", { name: "Pin Work in tray icon" }),
		).toBeVisible();
	});

	it("shows the specific problem cause instead of a generic warning", () => {
		render(
			<TooltipProvider>
				<TrayClaudeAccounts
					accounts={[
						{
							...account,
							problem: "quotaTokenExpired",
							usage: null,
						},
					]}
					nowMs={Date.parse("2026-12-01T13:00:00Z")}
					isBusy={false}
				/>
			</TooltipProvider>,
		);

		expect(screen.getByText(/The saved token expired/)).toBeInTheDocument();
		expect(screen.queryByText("Attention")).not.toBeInTheDocument();
	});
});
