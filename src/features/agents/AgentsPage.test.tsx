import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import {
	cleanup,
	fireEvent,
	render,
	screen,
	waitFor,
} from "@testing-library/react";
import type { ReactNode } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AgentSummary } from "@/lib/ipc/schemas";
import { AgentsPage } from "./AgentsPage";

const listAgentsMock = vi.fn<() => Promise<AgentSummary[]>>();
const isTauriRuntimeMock = vi.fn<() => boolean>();

vi.mock("@/lib/ipc/agents", () => ({
	listAgents: () => listAgentsMock(),
	isTauriRuntime: () => isTauriRuntimeMock(),
}));

vi.mock("@tanstack/react-router", () => ({
	Link: ({
		children,
		className,
	}: {
		children: ReactNode;
		className?: string;
	}) => (
		<a href="#agent" className={className}>
			{children}
		</a>
	),
}));

function renderAgentsPage() {
	const queryClient = new QueryClient({
		defaultOptions: { queries: { retry: false } },
	});
	return render(
		<QueryClientProvider client={queryClient}>
			<AgentsPage />
		</QueryClientProvider>,
	);
}

describe("AgentsPage", () => {
	beforeEach(() => {
		listAgentsMock.mockReset();
		isTauriRuntimeMock.mockReset();
		isTauriRuntimeMock.mockReturnValue(true);
	});

	afterEach(() => {
		cleanup();
	});

	it("renders detected and missing agents and filters by query and status", async () => {
		listAgentsMock.mockResolvedValue([
			{
				kind: "claude-code",
				name: "Claude Code",
				detection: { status: "detected", path: "/home/user/.claude" },
			},
			{
				kind: "codex",
				name: "Codex",
				detection: { status: "missing" },
			},
			{
				kind: "antigravity",
				name: "Antigravity",
				detection: {
					status: "unavailable",
					reason: "/home/user/.gemini/config/config.json is not a file",
				},
			},
		]);

		renderAgentsPage();

		expect(
			await screen.findByText("1 of 3 configurations detected"),
		).toBeVisible();
		expect(screen.getByText("Claude Code")).toBeVisible();
		expect(screen.getByText("Codex")).toBeVisible();
		expect(screen.getByText("Antigravity")).toBeVisible();
		expect(screen.getByText("Unavailable")).toBeVisible();
		expect(
			screen.getByText("/home/user/.gemini/config/config.json is not a file"),
		).toBeVisible();
		// Only the detected agent is a link; missing/unavailable are not.
		expect(screen.getAllByRole("link")).toHaveLength(1);

		const searchInput = screen.getByRole("searchbox");
		fireEvent.change(searchInput, { target: { value: "codex" } });

		await waitFor(() => {
			expect(screen.queryByText("Claude Code")).not.toBeInTheDocument();
		});
		expect(screen.getByText("Codex")).toBeVisible();

		fireEvent.change(searchInput, { target: { value: "nonexistent" } });
		expect(
			await screen.findByText("No agents match your filters."),
		).toBeVisible();

		fireEvent.click(screen.getByRole("button", { name: "Clear filters" }));
		expect(await screen.findByText("Claude Code")).toBeVisible();
		expect(screen.getByText("Codex")).toBeVisible();
	});

	it("shows error state and retries when loading fails", async () => {
		listAgentsMock.mockRejectedValueOnce(new Error("Permission denied"));
		listAgentsMock.mockResolvedValueOnce([]);

		renderAgentsPage();

		expect(
			await screen.findByText("Could not check local configuration folders."),
		).toBeVisible();
		expect(screen.getByText("Permission denied")).toBeVisible();

		fireEvent.click(screen.getByRole("button", { name: "Try again" }));

		expect(
			await screen.findByText("No supported agents were returned."),
		).toBeVisible();
		expect(listAgentsMock).toHaveBeenCalledTimes(2);
	});

	it("shows unknown empty state without inventory when running outside Tauri runtime", async () => {
		isTauriRuntimeMock.mockReturnValue(false);
		listAgentsMock.mockResolvedValue([]);

		renderAgentsPage();

		expect(
			await screen.findByText("Detection unavailable outside the desktop app"),
		).toBeVisible();
		expect(screen.getByText("Unknown")).toBeVisible();
		expect(screen.queryByText(/of \d+ configurations detected/)).toBeNull();
		expect(screen.queryByRole("table")).toBeNull();
	});
});
