import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { CodingPlansPage } from "./CodingPlansPage";

const actions = vi.hoisted(() => ({
	addClaude: vi.fn(),
	addCodex: vi.fn(),
	refreshClaude: vi.fn(),
	refreshCodex: vi.fn(),
}));

vi.mock("@/features/claude-accounts", () => ({
	useClaudeAccounts: () => ({
		state: { accounts: [] },
		isLoading: false,
		isBusy: false,
		addAccount: actions.addClaude,
		refreshQuotas: actions.refreshClaude,
	}),
	ClaudeAccountsSection: () => <div>Claude group</div>,
}));
vi.mock("@/features/codex-accounts", () => ({
	useCodexAccounts: () => ({
		accounts: [],
		isLoading: false,
		isBusy: false,
		beginLogin: actions.addCodex,
		refreshAll: actions.refreshCodex,
	}),
	CodexAccountsSection: () => <div>Codex group</div>,
}));

afterEach(cleanup);

describe("CodingPlansPage", () => {
	beforeEach(() => vi.clearAllMocks());
	it("shows both providers and filters their groups", () => {
		render(<CodingPlansPage />);
		expect(screen.getByText("Claude group")).toBeVisible();
		expect(screen.getByText("Codex group")).toBeVisible();
		fireEvent.click(screen.getByRole("button", { name: "Codex" }));
		expect(screen.queryByText("Claude group")).not.toBeVisible();
		expect(screen.getByText("Codex group")).toBeVisible();
	});

	it("refreshes the visible providers", () => {
		render(<CodingPlansPage />);
		fireEvent.click(screen.getByRole("button", { name: "Refresh quotas" }));
		expect(actions.refreshClaude).toHaveBeenCalledWith(null);
		expect(actions.refreshCodex).toHaveBeenCalledOnce();
		fireEvent.click(screen.getByRole("button", { name: "Claude" }));
		fireEvent.click(screen.getByRole("button", { name: "Refresh quotas" }));
		expect(actions.refreshClaude).toHaveBeenCalledTimes(2);
		expect(actions.refreshCodex).toHaveBeenCalledOnce();
	});
	it("starts the selected provider login", () => {
		render(<CodingPlansPage initialProvider="codex" />);
		fireEvent.click(screen.getByRole("button", { name: "Add account" }));
		expect(actions.addCodex).toHaveBeenCalledOnce();
	});
});
