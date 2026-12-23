import { EditorView } from "@codemirror/view";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import {
	createMemoryHistory,
	createRootRoute,
	createRouter,
	RouterProvider,
} from "@tanstack/react-router";
import {
	act,
	cleanup,
	fireEvent,
	render,
	screen,
	waitFor,
} from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { AgentConfigsPage } from "./AgentConfigsPage";

const { projectMocks, configMocks, layout } = vi.hoisted(() => ({
	layout: { wide: false },
	projectMocks: {
		list: vi.fn(),
		remove: vi.fn(),
	},
	configMocks: { listForScope: vi.fn(), read: vi.fn(), save: vi.fn() },
}));

const discoveredEntries = [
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
];

vi.mock("@/hooks/use-wide-layout", () => ({
	useIsWideLayout: () => layout.wide,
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
		listForScope: configMocks.listForScope,
		read: configMocks.read,
		watch: async () => () => {},
		save: configMocks.save,
		message: (error: unknown) =>
			error instanceof Error ? error.message : String(error),
	},
}));

beforeEach(() => {
	configMocks.listForScope.mockResolvedValue(discoveredEntries);
	configMocks.read.mockImplementation(async (path: string) => ({
		entry: discoveredEntries.find((entry) => entry.path === path),
		content: "",
		sha256: "sha",
		secretSpans: [],
	}));
});

afterEach(() => {
	cleanup();
	vi.clearAllMocks();
	layout.wide = false;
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

	it("keeps the saved content when the layout changes after a save", async () => {
		let disk = { content: "a = 1", sha256: "sha1" };
		configMocks.read.mockImplementation(async () => ({
			entry: discoveredEntries[0],
			...disk,
			secretSpans: [],
		}));
		configMocks.save.mockImplementation(async (_path, content: string) => {
			disk = { content, sha256: "sha2" };
			return { sha256: "sha2" };
		});
		const queryClient = new QueryClient();
		const page = () => (
			<QueryClientProvider client={queryClient}>
				<AgentConfigsPage agentKind="codex" />
			</QueryClientProvider>
		);
		const view = () =>
			EditorView.findFromDOM(
				screen.getByRole("textbox", { name: "Configuration editor" }),
			) as EditorView;
		const { rerender } = render(page());
		fireEvent.click(
			await screen.findByRole("button", { name: /Config.*\/config.toml/ }),
		);
		await screen.findByRole("textbox", { name: "Configuration editor" });
		act(() => view().dispatch({ changes: { from: 4, to: 5, insert: "2" } }));
		fireEvent.click(screen.getByRole("button", { name: "Save" }));
		await waitFor(() =>
			expect(screen.getByRole("button", { name: "Save" })).toBeDisabled(),
		);
		await waitFor(() => expect(configMocks.read).toHaveBeenCalledTimes(2));

		layout.wide = true;
		rerender(page());

		await waitFor(() => expect(view().state.doc.toString()).toBe("a = 2"));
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

	it("keeps the latest opened file when an earlier read resolves last", async () => {
		let resolveFirst: (value: unknown) => void = () => {};
		configMocks.read.mockImplementationOnce(
			() =>
				new Promise((resolve) => {
					resolveFirst = resolve;
				}),
		);
		renderPage(<AgentConfigsPage agentKind="codex" />);
		fireEvent.click(
			await screen.findByRole("button", { name: /Config.*\/config.toml/ }),
		);
		fireEvent.click(screen.getByRole("button", { name: /Rules.*AGENTS/ }));
		await waitFor(() => {
			expect(
				screen.getByRole("button", { name: /Rules.*AGENTS/ }),
			).toHaveAttribute("aria-current", "true");
		});

		resolveFirst({
			entry: discoveredEntries[0],
			content: "",
			sha256: "sha",
			secretSpans: [],
		});
		await new Promise((resolve) => setTimeout(resolve, 0));
		expect(
			screen.getByRole("button", { name: /Rules.*AGENTS/ }),
		).toHaveAttribute("aria-current", "true");
		expect(
			screen.getByRole("button", { name: /Config.*\/config.toml/ }),
		).not.toHaveAttribute("aria-current");
	});

	it("shows the read error with a retry instead of empty categories", async () => {
		configMocks.listForScope.mockRejectedValueOnce(new Error("Read failed"));
		renderPage(<AgentConfigsPage agentKind="codex" />);

		expect(await screen.findByText("Read failed")).toBeInTheDocument();
		expect(screen.queryByText("No files found.")).not.toBeInTheDocument();

		fireEvent.click(screen.getByRole("button", { name: "Try again" }));
		expect(
			await screen.findByRole("button", { name: /Config.*\/config.toml/ }),
		).toBeInTheDocument();
	});
});

describe("unknown project", () => {
	it("reports the missing project instead of empty categories", async () => {
		projectMocks.list.mockResolvedValue([]);
		const root = createRootRoute({
			component: () => <AgentConfigsPage agentKind="codex" projectId="ghost" />,
		});
		const router = createRouter({
			routeTree: root,
			history: createMemoryHistory({ initialEntries: ["/"] }),
		});
		renderPage(<RouterProvider router={router} />);

		expect(await screen.findByText("Project not found")).toBeInTheDocument();
		expect(screen.queryByText("No files found.")).not.toBeInTheDocument();
		expect(
			screen.getByRole("link", { name: "Back to projects" }),
		).toHaveAttribute("href", "/projects");
	});
});
