import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import {
	cleanup,
	fireEvent,
	render,
	screen,
	waitFor,
	within,
} from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { ProjectMcps } from "./ProjectMcps";

const mocks = vi.hoisted(() => ({
	remove: vi.fn(),
	save: vi.fn(),
	library: vi.fn(),
}));
const server = {
	name: "docs",
	transport: "stdio",
	command: "node",
	args: [],
	env: [],
	enabled: true,
};
const destination = {
	id: "codex:project:p1",
	projectId: "p1",
	projectName: "One",
	scope: "project",
	agent: "codex",
	agentName: "Codex",
	path: "/one/.codex/config.toml",
	format: "toml",
	content: "",
	sha256: "abc",
	servers: [server],
	unsupported: [],
	error: "",
};

vi.mock("./use-mcps", () => ({
	useMcps: () => ({
		snapshot: {
			destinations: [
				destination,
				{
					...destination,
					id: "other",
					projectId: "p2",
					servers: [{ ...server, name: "other-server" }],
				},
			],
		},
		loading: false,
		error: "",
		actionError: "",
		pending: false,
		removeFromDestination: mocks.remove,
		saveDestination: mocks.save,
		removeGlobal: mocks.remove,
		saveGlobal: mocks.save,
		library: [],
	}),
}));
vi.mock("./mcp-library", () => ({
	loadMcpLibrary: async () => [],
	rawServer: () => ({ extra: "preserved" }),
	saveToLibrary: mocks.library,
	mcpLibraryQueryKey: ["mcps", "library"],
}));

function renderProject() {
	return render(
		<QueryClientProvider client={new QueryClient()}>
			<ProjectMcps projectId="p1" />
		</QueryClientProvider>,
	);
}

beforeEach(() => {
	vi.clearAllMocks();
	mocks.remove.mockResolvedValue(true);
	mocks.library.mockResolvedValue(undefined);
	mocks.save.mockResolvedValue(true);
});
afterEach(cleanup);

describe("project MCPs", () => {
	it("shows only the selected project's servers and opens the add editor", () => {
		renderProject();
		expect(screen.getByText("docs")).toBeInTheDocument();
		expect(screen.queryByText("other-server")).toBeNull();
		fireEvent.click(screen.getByRole("button", { name: "Add server" }));
		expect(screen.getByRole("dialog")).toBeInTheDocument();
	});

	it("explains the switch destination on focus", () => {
		renderProject();
		const toggle = screen.getByRole("switch", { name: "Enable docs in Codex" });
		fireEvent.focus(toggle);
		expect(toggle).toHaveAccessibleDescription(
			/Turning off disables docs in \/one\/.codex\/config.toml/,
		);
		expect(
			screen.getByText(/Turning off disables docs/, { selector: "p" }),
		).toBeVisible();
		fireEvent.blur(toggle);
		expect(
			screen.queryByText(/Turning off disables docs/, { selector: "p" }),
		).toBeNull();
	});

	it("removes only after reviewing the affected file", async () => {
		renderProject();
		const user = userEvent.setup();
		await user.click(screen.getByRole("button", { name: "Actions for docs" }));
		await user.click(screen.getByRole("menuitem", { name: "Remove docs" }));
		expect(mocks.remove).not.toHaveBeenCalled();
		expect(screen.getByText("/one/.codex/config.toml")).toBeInTheDocument();
		fireEvent.click(
			within(screen.getByRole("dialog")).getByRole("button", {
				name: "Remove",
			}),
		);
		await waitFor(() =>
			expect(mocks.remove).toHaveBeenCalledWith("docs", "p1"),
		);
	});

	it("turns off a shared MCP for only the selected project agent", async () => {
		renderProject();
		fireEvent.click(
			screen.getByRole("switch", { name: "Enable docs in Codex" }),
		);
		await waitFor(() =>
			expect(mocks.save).toHaveBeenCalledWith({
				destinationId: "codex:project:p1",
				label: "Codex",
				server: { ...server, enabled: false },
				originalName: "docs",
			}),
		);
	});

	it("offers a choice when native disabling is unavailable", async () => {
		const agent = destination.agent;
		destination.agent = "claude-code";
		try {
			renderProject();
			fireEvent.click(
				screen.getByRole("switch", { name: "Enable docs in Codex" }),
			);
			expect(mocks.remove).not.toHaveBeenCalled();
			fireEvent.click(
				within(screen.getByRole("dialog")).getByRole("button", {
					name: "Remove and save to library",
				}),
			);
			await waitFor(() =>
				expect(mocks.remove).toHaveBeenCalledWith(
					"codex:project:p1",
					"docs",
					false,
					true,
				),
			);
		} finally {
			destination.agent = agent;
		}
	});

	it("copies the selected definition to the library after confirmation", async () => {
		renderProject();
		const user = userEvent.setup();
		await user.click(screen.getByRole("button", { name: "Actions for docs" }));
		await user.click(
			screen.getByRole("menuitem", { name: "Save docs to library" }),
		);
		expect(mocks.library).not.toHaveBeenCalled();
		fireEvent.click(
			within(screen.getByRole("alertdialog")).getByRole("button", {
				name: "Promote to library",
			}),
		);
		await waitFor(() =>
			expect(mocks.library).toHaveBeenCalledWith(
				server,
				{ extra: "preserved" },
				undefined,
			),
		);
	});
});
