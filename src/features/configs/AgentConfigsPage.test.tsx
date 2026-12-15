import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import {
	cleanup,
	fireEvent,
	render,
	screen,
	waitFor,
} from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { AgentConfigsPage } from "./AgentConfigsPage";

const { projectMocks } = vi.hoisted(() => ({
	projectMocks: {
		list: vi.fn(),
		remove: vi.fn(),
	},
}));

vi.mock("@/lib/ipc/projects", async (original) => ({
	...(await original<typeof import("@/lib/ipc/projects")>()),
	projects: {
		list: projectMocks.list,
		remove: projectMocks.remove,
		message: (error: unknown) =>
			error instanceof Error ? error.message : String(error),
	},
}));

vi.mock("@/lib/ipc/configs", async (original) => ({
	...(await original<typeof import("@/lib/ipc/configs")>()),
	configs: {
		listForScope: async () => [
			{
				agent: "codex",
				category: "settings",
				label: "Config",
				path: "/config.toml",
				format: "toml",
				exists: true,
			},
			{
				agent: "codex",
				category: "rules",
				label: "Rules",
				path: "/AGENTS.md",
				format: "markdown",
				exists: false,
			},
		],
		read: async () => ({
			entry: {
				agent: "codex",
				category: "settings",
				label: "Config",
				path: "/config.toml",
				format: "toml",
				exists: true,
			},
			content: 'a = "ok"',
			sha256: "old",
			secretSpans: [],
		}),
		watch: async () => () => {},
		save: vi.fn(),
		message: () => "Error",
	},
}));

afterEach(() => {
	cleanup();
	vi.clearAllMocks();
});

function renderPage(ui: React.ReactElement) {
	const queryClient = new QueryClient({
		defaultOptions: {
			queries: { retry: false },
			mutations: { retry: false },
		},
	});
	return render(
		<QueryClientProvider client={queryClient}>{ui}</QueryClientProvider>,
	);
}

describe("global configuration", () => {
	it("lists discovered and missing files and opens a detected file", async () => {
		renderPage(<AgentConfigsPage agentKind="codex" />);
		expect(await screen.findByText(/Not found/)).toBeInTheDocument();
		fireEvent.click(
			screen.getByRole("button", { name: /Config.*\/config.toml/ }),
		);
		expect(
			await screen.findByRole("textbox", { name: "Configuration editor" }),
		).toBeInTheDocument();
		expect(screen.getByRole("button", { name: "Save" })).toBeDisabled();
	});

	it("optimistically removes an unavailable project and rolls back on failure", async () => {
		const unavailableProject = {
			id: "proj-1",
			name: "Missing Repo",
			rootPath: "/missing/repo",
			addedAt: "2026-01-01T00:00:00Z",
			available: false,
		};
		projectMocks.list.mockResolvedValue([unavailableProject]);
		let rejectRemove: (reason?: unknown) => void = () => {};
		projectMocks.remove.mockReturnValueOnce(
			new Promise((_, reject) => {
				rejectRemove = reject;
			}),
		);

		renderPage(<AgentConfigsPage agentKind="codex" projectId="proj-1" />);
		const removeBtn = await screen.findByRole("button", {
			name: "Remove from list",
		});
		fireEvent.click(removeBtn);

		await waitFor(() => {
			expect(
				screen.queryByRole("button", { name: "Remove from list" }),
			).not.toBeInTheDocument();
		});

		rejectRemove(new Error("Removal failed"));
		expect(
			await screen.findByRole("button", { name: "Remove from list" }),
		).toBeInTheDocument();
		expect(screen.getByText("Removal failed")).toBeInTheDocument();
	});
});
