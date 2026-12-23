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
import { LibraryPage } from "./LibraryPage";

function renderWithQuery(ui: ReactNode) {
	const queryClient = new QueryClient({
		defaultOptions: { queries: { retry: false } },
	});
	return render(
		<QueryClientProvider client={queryClient}>{ui}</QueryClientProvider>,
	);
}

const { listMock, getSourceMock, listEnvsMock } = vi.hoisted(() => ({
	listMock: vi.fn(),
	getSourceMock: vi.fn(),
	listEnvsMock: vi.fn(),
}));

vi.mock("@/lib/ipc/library", () => ({
	libraryItemsQueryKey: ["library-items"] as const,
	librarySourceQueryKey: ["library-source"] as const,
	libraryItemContentQueryKey: (id: string) => ["library-item", id] as const,
	libraryImportCandidatesQueryKey: ["library-import-candidates"] as const,
	library: {
		list: listMock,
		getSource: getSourceMock,
		setSource: vi.fn(),
		message: (err: unknown) =>
			err instanceof Error ? err.message : String(err),
	},
}));

vi.mock("@/lib/ipc/environments", () => ({
	environmentsQueryKey: ["ssh-environments"] as const,
	environments: {
		list: listEnvsMock,
	},
}));

vi.mock("@/lib/ipc/projects", () => ({
	projectsQueryKey: ["projects"] as const,
	projects: {
		list: async () => [],
	},
}));

afterEach(cleanup);

describe("LibraryPage", () => {
	beforeEach(() => {
		listMock.mockReset().mockResolvedValue([]);
		getSourceMock.mockReset().mockResolvedValue({
			kind: "local",
			localPath: "/home/user/shared-library",
			sshEnvId: null,
			remotePath: null,
		});
		listEnvsMock.mockReset().mockResolvedValue([]);
	});

	it("invites optional creation with New item and displays active local source badge when empty", async () => {
		renderWithQuery(<LibraryPage />);
		expect(await screen.findByText(/no library items/i)).toBeInTheDocument();
		expect(
			screen.getByRole("button", { name: "New item" }),
		).toBeInTheDocument();
		expect(
			screen.getByRole("button", { name: "Import from agents" }),
		).toBeInTheDocument();
		expect(screen.getByRole("button", { name: "Source" })).toBeInTheDocument();
		expect(
			screen.getByText("Local: /home/user/shared-library"),
		).toBeInTheDocument();
	});

	it("displays SSH source badge with resolved environment name and filters by category and search", async () => {
		getSourceMock.mockResolvedValue({
			kind: "ssh",
			localPath: null,
			sshEnvId: "env-1",
			remotePath: "~/agent-configs",
		});
		listEnvsMock.mockResolvedValue([
			{
				id: "env-1",
				name: "prod-box",
				connection: { mode: "alias", alias: "prod" },
			},
		]);
		listMock.mockResolvedValue([
			{
				id: "mcps--github",
				category: "mcps",
				agent: null,
				name: "github",
				sourcePath: "~/agent-configs/mcps/github.json",
				hasLiteralSecrets: false,
				targets: [],
			},
			{
				id: "rules--style",
				category: "rules",
				agent: null,
				name: "coding-style",
				sourcePath: "~/agent-configs/rules/coding-style.md",
				hasLiteralSecrets: false,
				targets: [],
			},
			{
				id: "settings--claude-code--defaults",
				category: "settings",
				agent: "claude-code",
				name: "defaults",
				sourcePath: "~/agent-configs/settings/claude-code/defaults.json",
				hasLiteralSecrets: false,
				targets: [],
			},
		]);

		renderWithQuery(<LibraryPage />);

		expect(await screen.findByText("github")).toBeInTheDocument();
		expect(
			screen.getByText("SSH: prod-box:~/agent-configs"),
		).toBeInTheDocument();
		expect(screen.getByText("coding-style")).toBeInTheDocument();
		expect(screen.getByText("defaults")).toBeInTheDocument();

		fireEvent.click(screen.getByRole("button", { name: "Rules" }));
		await waitFor(() => {
			expect(screen.getByText("coding-style")).toBeInTheDocument();
			expect(screen.queryByText("github")).not.toBeInTheDocument();
			expect(screen.queryByText("defaults")).not.toBeInTheDocument();
		});

		fireEvent.click(screen.getByRole("button", { name: "All" }));
		fireEvent.change(screen.getByLabelText("Search library"), {
			target: { value: "claude" },
		});
		expect(screen.getByText("defaults")).toBeInTheDocument();
		expect(screen.queryByText("github")).not.toBeInTheDocument();
		expect(screen.queryByText("coding-style")).not.toBeInTheDocument();
	});

	it("shows an error state when reading the library source fails and retries on Try again", async () => {
		getSourceMock.mockRejectedValueOnce(new Error("source config corrupted"));
		renderWithQuery(<LibraryPage />);
		expect(
			await screen.findByText(/could not load library/i),
		).toBeInTheDocument();
		expect(screen.getByText(/source config corrupted/i)).toBeInTheDocument();

		getSourceMock.mockResolvedValue({
			kind: "local",
			localPath: "/home/user/recovered",
			sshEnvId: null,
			remotePath: null,
		});
		fireEvent.click(screen.getByRole("button", { name: "Try again" }));
		expect(
			await screen.findByText("Local: /home/user/recovered"),
		).toBeInTheDocument();
	});
});
