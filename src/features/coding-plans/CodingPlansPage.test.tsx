import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { CodingPlansPage } from "./CodingPlansPage";

const actions = vi.hoisted(() => ({
	addClaude: vi.fn(),
	addCodex: vi.fn(),
	refreshClaude: vi.fn(),
	refreshCodex: vi.fn(),
	addPlaton: vi.fn(),
	refreshPlaton: vi.fn(),
	addMeta: vi.fn(),
	refreshMeta: vi.fn(),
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

afterEach(cleanup);

describe("CodingPlansPage", () => {
	beforeEach(() => {
		vi.clearAllMocks();
		localStorage.removeItem("coding-plans-favorites");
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

	it("starts Meta registration directly when its filter is selected", () => {
		render(<CodingPlansPage initialProvider="meta" />);
		fireEvent.click(screen.getByRole("button", { name: "Add account" }));
		expect(
			screen.getByRole("dialog", { name: "Add Meta account" }),
		).toBeVisible();
	});
});
