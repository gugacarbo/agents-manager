import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import {
	cleanup,
	fireEvent,
	render,
	screen,
	waitFor,
} from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { formatCoreError } from "@/lib/ipc/ipc-errors";
import { library } from "@/lib/ipc/library";
import { PromoteButton } from "./PromoteButton";

vi.mock("@/lib/ipc/library", () => ({
	libraryItemsQueryKey: ["library-items"] as const,
	library: { promote: vi.fn(), message: () => "Error" },
}));

function renderWithQueryClient(ui: React.ReactElement) {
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

describe("promotion", () => {
	afterEach(() => {
		cleanup();
	});

	beforeEach(() => {
		vi.clearAllMocks();
	});

	it("requires confirmation before promoting literal secrets", () => {
		renderWithQueryClient(
			<PromoteButton
				document={{
					entry: {
						agent: "codex",
						category: "mcps",
						label: "Config",
						path: "/config",
						format: "toml",
						exists: true,
					},
					content: "token",
					sha256: "hash",
					secretSpans: [{ startByte: 0, endByte: 5, kind: "token" }],
				}}
			/>,
		);
		fireEvent.click(screen.getByRole("button", { name: "Promote to library" }));
		expect(
			screen.getByRole("button", { name: "Confirm promotion" }),
		).toBeDisabled();
		fireEvent.click(screen.getByRole("checkbox"));
		expect(
			screen.getByRole("button", { name: "Confirm promotion" }),
		).toBeEnabled();
	});

	it("promotes an individual MCP server from a multi-server MCP JSON file", async () => {
		vi.mocked(library.promote).mockResolvedValueOnce({
			id: "mcps/github",
			category: "mcps",
			name: "github",
			sourcePath: "/library/mcps/github.json",
			hasLiteralSecrets: false,
			targets: [],
		});
		renderWithQueryClient(
			<PromoteButton
				document={{
					entry: {
						agent: "claude-code",
						category: "mcps",
						label: "Claude MCPs",
						path: "/home/user/.claude.json",
						format: "json",
						exists: true,
					},
					content: JSON.stringify({
						mcpServers: {
							github: { command: "npx", args: ["-y", "mcp-github"] },
							filesystem: { command: "npx", args: ["-y", "mcp-fs"] },
						},
					}),
					sha256: "hash",
					secretSpans: [],
				}}
			/>,
		);

		fireEvent.click(screen.getByRole("button", { name: "Promote to library" }));
		const selector = screen.getByLabelText("MCP server to promote");
		fireEvent.keyDown(selector, { key: "Enter" });
		fireEvent.click(await screen.findByRole("option", { name: "github" }));

		expect(screen.getByLabelText("Library item name")).toHaveValue("github");

		fireEvent.click(screen.getByRole("button", { name: "Confirm promotion" }));
		await waitFor(() => {
			expect(library.promote).toHaveBeenCalledWith({
				path: "/home/user/.claude.json",
				category: "mcps",
				name: "github",
				confirmLiteralSecrets: false,
				mcpServerName: "github",
			});
		});
		expect(screen.getByRole("status")).toHaveTextContent("Added to library.");
	});

	it("promotes all MCP servers when All servers is selected", async () => {
		vi.mocked(library.promote).mockResolvedValueOnce({
			id: "mcps/codex-mcps",
			category: "mcps",
			name: "Codex MCPs",
			sourcePath: "/library/mcps/codex-mcps.json",
			hasLiteralSecrets: false,
			targets: [],
		});
		renderWithQueryClient(
			<PromoteButton
				document={{
					entry: {
						agent: "codex",
						category: "mcps",
						label: "Codex MCPs",
						path: "/home/user/.codex/config.toml",
						format: "toml",
						exists: true,
					},
					content:
						'[mcp_servers.alpha]\ncommand = "npx"\n[mcp_servers.beta]\nurl = "https://example.com/mcp"\n',
					sha256: "hash",
					secretSpans: [],
				}}
			/>,
		);

		fireEvent.click(screen.getByRole("button", { name: "Promote to library" }));
		const selector = screen.getByLabelText("MCP server to promote");
		expect(selector).toHaveTextContent("All servers");
		fireEvent.keyDown(selector, { key: "Enter" });
		expect(
			await screen.findByRole("option", { name: "alpha" }),
		).toBeInTheDocument();
		expect(screen.getByRole("option", { name: "beta" })).toBeInTheDocument();
		fireEvent.keyDown(screen.getByRole("listbox"), { key: "Escape" });

		fireEvent.click(screen.getByRole("button", { name: "Confirm promotion" }));
		await waitFor(() => {
			expect(library.promote).toHaveBeenCalledWith({
				path: "/home/user/.codex/config.toml",
				category: "mcps",
				name: "Codex MCPs",
				confirmLiteralSecrets: false,
			});
		});
	});

	it("does not render MCP server selector for non-MCP configs", async () => {
		vi.mocked(library.promote).mockResolvedValueOnce({
			id: "rules/claude-md",
			category: "rules",
			name: "CLAUDE.md",
			sourcePath: "/library/rules/claude-md.md",
			hasLiteralSecrets: false,
			targets: [],
		});
		renderWithQueryClient(
			<PromoteButton
				document={{
					entry: {
						agent: "claude-code",
						category: "rules",
						label: "CLAUDE.md",
						path: "/home/user/.claude/CLAUDE.md",
						format: "markdown",
						exists: true,
					},
					content: "# Rules\n",
					sha256: "hash",
					secretSpans: [],
				}}
			/>,
		);

		fireEvent.click(screen.getByRole("button", { name: "Promote to library" }));
		expect(
			screen.queryByLabelText("MCP server to promote"),
		).not.toBeInTheDocument();

		fireEvent.click(screen.getByRole("button", { name: "Confirm promotion" }));
		await waitFor(() => {
			expect(library.promote).toHaveBeenCalledWith({
				path: "/home/user/.claude/CLAUDE.md",
				category: "rules",
				name: "CLAUDE.md",
				confirmLiteralSecrets: false,
			});
		});
	});

	it("raw SecretConfirmationRequired normalized by formatCoreError reveals confirmation", async () => {
		// Former integration test (mocked bindings) moved here: the wrapper
		// `@/lib/ipc/library` is mocked, but the rejection is the error
		// `formatCoreError` produces from the raw backend string, so the
		// normalization (`.code === "SecretConfirmationRequired"`) is still
		// traversed on its way to the confirmation checkbox.
		vi.mocked(library.promote).mockRejectedValueOnce(
			formatCoreError("SecretConfirmationRequired"),
		);
		renderWithQueryClient(
			<PromoteButton
				document={{
					entry: {
						agent: "codex",
						category: "mcps",
						label: "Config",
						path: "/config",
						format: "toml",
						exists: true,
					},
					content: "token",
					sha256: "hash",
					secretSpans: [],
				}}
			/>,
		);
		fireEvent.click(screen.getByRole("button", { name: "Promote to library" }));
		expect(screen.queryByRole("checkbox")).not.toBeInTheDocument();
		fireEvent.click(screen.getByRole("button", { name: "Confirm promotion" }));
		const checkbox = await screen.findByRole("checkbox");
		expect(checkbox).not.toBeChecked();
		expect(
			screen.getByRole("button", { name: "Confirm promotion" }),
		).toBeDisabled();
		fireEvent.click(checkbox);
		expect(
			screen.getByRole("button", { name: "Confirm promotion" }),
		).toBeEnabled();
	});

	it("shows secret confirmation when promote rejects with Error+code (not a raw string)", async () => {
		vi.mocked(library.promote).mockRejectedValueOnce(
			Object.assign(new Error("Literal secret confirmation required."), {
				code: "SecretConfirmationRequired",
			}),
		);
		renderWithQueryClient(
			<PromoteButton
				document={{
					entry: {
						agent: "codex",
						category: "mcps",
						label: "Config",
						path: "/config",
						format: "toml",
						exists: true,
					},
					content: "token",
					sha256: "hash",
					secretSpans: [],
				}}
			/>,
		);
		fireEvent.click(screen.getByRole("button", { name: "Promote to library" }));
		expect(screen.queryByRole("checkbox")).not.toBeInTheDocument();
		fireEvent.click(screen.getByRole("button", { name: "Confirm promotion" }));
		const checkbox = await screen.findByRole("checkbox");
		expect(checkbox).not.toBeChecked();
		expect(
			screen.getByRole("button", { name: "Confirm promotion" }),
		).toBeDisabled();
	});
});
