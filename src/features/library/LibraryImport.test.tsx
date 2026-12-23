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
import type {
	LibraryImportCandidate,
	LibraryImportResult,
} from "@/lib/ipc/library";
import { LibraryImportPanel } from "./LibraryImportPanel";
import { LibraryPage } from "./LibraryPage";

function renderWithQuery(ui: ReactNode) {
	const queryClient = new QueryClient({
		defaultOptions: { queries: { retry: false } },
	});
	return render(
		<QueryClientProvider client={queryClient}>{ui}</QueryClientProvider>,
	);
}

async function chooseSelectOption(trigger: HTMLElement, optionName: string) {
	fireEvent.keyDown(trigger, { key: "Enter" });
	fireEvent.click(await screen.findByRole("option", { name: optionName }));
}

const { listMock, getSourceMock, discoverMock, importMock } = vi.hoisted(
	() => ({
		listMock: vi.fn(),
		getSourceMock: vi.fn(),
		discoverMock: vi.fn(),
		importMock: vi.fn(),
	}),
);

vi.mock("@/lib/ipc/library", () => ({
	libraryItemsQueryKey: ["library-items"] as const,
	librarySourceQueryKey: ["library-source"] as const,
	libraryItemContentQueryKey: (id: string) => ["library-item", id] as const,
	libraryImportCandidatesQueryKey: ["library-import-candidates"] as const,
	library: {
		list: listMock,
		getSource: getSourceMock,
		discoverImportCandidates: discoverMock,
		importItems: importMock,
		message: (err: unknown) =>
			err instanceof Error ? err.message : String(err),
	},
}));

const sampleCandidates: LibraryImportCandidate[] = [
	{
		candidateId: "global:claude-code:mcps:github",
		category: "mcps",
		name: "github",
		slug: "github",
		targetItemId: "mcps--github",
		agent: "claude-code",
		sourceKind: "global",
		sourceLabel: "Global",
		sourcePath: "/home/user/.claude.json",
		mcpServerName: "github",
		conflictStatus: "new",
		hasLiteralSecrets: false,
		previewContent: '{"mcpServers":{"github":{"command":"npx"}}}',
	},
	{
		candidateId: "project:codex:mcps:github",
		category: "mcps",
		name: "github",
		slug: "github",
		targetItemId: "mcps--github",
		agent: "codex",
		sourceKind: "project",
		sourceLabel: "my-app",
		projectId: "proj-1",
		sourcePath: "/work/my-app/.codex/config.toml",
		mcpServerName: "github",
		conflictStatus: "new",
		hasLiteralSecrets: false,
		previewContent: '{"mcpServers":{"github":{"command":"uvx"}}}',
	},
	{
		candidateId: "ssh:antigravity:skills:deploy",
		category: "skills",
		name: "deploy",
		slug: "deploy",
		targetItemId: "skills--deploy",
		agent: "antigravity",
		sourceKind: "ssh",
		sourceLabel: "prod-box",
		sshEnvId: "ssh-1",
		sourcePath: "/remote/.gemini/skills/deploy/SKILL.md",
		conflictStatus: "existing",
		hasLiteralSecrets: false,
		previewContent: "# Deploy skill",
	},
	{
		candidateId: "global:claude-code:settings:claude-settings",
		category: "settings",
		name: "claude-settings",
		slug: "claude-settings",
		targetItemId: "settings--claude-settings",
		agent: "claude-code",
		sourceKind: "global",
		sourceLabel: "Global",
		sourcePath: "/home/user/.claude/settings.json",
		conflictStatus: "new",
		hasLiteralSecrets: true,
		previewContent: '{"apiKey":"sk-secret-value-123456"}',
	},
];

describe("LibraryImportPanel", () => {
	afterEach(() => {
		cleanup();
	});

	beforeEach(() => {
		listMock.mockReset().mockResolvedValue([]);
		getSourceMock.mockReset().mockResolvedValue({
			kind: "local",
			localPath: null,
			sshEnvId: null,
			remotePath: null,
		});
		discoverMock
			.mockReset()
			.mockResolvedValue({ candidates: sampleCandidates, warnings: [] });
		importMock.mockReset();
	});

	it("shows discovery warnings as non-blocking notices", async () => {
		discoverMock.mockResolvedValue({
			candidates: sampleCandidates,
			warnings: [
				{
					sourceLabel: "prod-box",
					sourcePath: "",
					message: "SSH host skipped; discovery failed: timeout",
				},
				{
					sourceLabel: "Global",
					sourcePath: "/home/user/.claude.json",
					message: "Invalid configuration; source skipped: boom",
				},
			],
		});
		renderWithQuery(
			<LibraryImportPanel onClose={vi.fn()} onImported={async () => {}} />,
		);
		expect(await screen.findByText("deploy")).toBeInTheDocument();
		expect(
			screen.getByText(/Some sources were skipped during discovery/),
		).toBeInTheDocument();
		expect(screen.getByText(/SSH host skipped.*timeout/)).toBeInTheDocument();
		expect(
			screen.getByText(/Invalid configuration; source skipped: boom/),
		).toBeInTheDocument();
	});

	it("discovers and renders candidates across categories, agents, and sources", async () => {
		renderWithQuery(
			<LibraryImportPanel onClose={vi.fn()} onImported={async () => {}} />,
		);
		expect(await screen.findByText("deploy")).toBeInTheDocument();
		expect(screen.getAllByText("github")).toHaveLength(2);
		expect(screen.getByText(/Project: my-app/)).toBeInTheDocument();
		expect(screen.getByText(/SSH: prod-box/)).toBeInTheDocument();
		expect(screen.getByText("Exists in library")).toBeInTheDocument();
		expect(screen.getByText("Contains secrets")).toBeInTheDocument();
		expect(
			screen.getByRole("button", { name: /import selected/i }),
		).toBeDisabled();
	});

	it("filters by category, agent, source and renders empty state when none match", async () => {
		renderWithQuery(
			<LibraryImportPanel onClose={vi.fn()} onImported={async () => {}} />,
		);
		await screen.findByText("deploy");

		await chooseSelectOption(screen.getByLabelText(/^category$/i), "Skills");
		expect(screen.getByText("deploy")).toBeInTheDocument();
		expect(screen.queryByText("claude-settings")).not.toBeInTheDocument();

		await chooseSelectOption(screen.getByLabelText(/^source$/i), "Project");
		expect(screen.getByText(/no matching configurations/i)).toBeInTheDocument();
		expect(
			screen.getByRole("button", { name: /import selected/i }),
		).toBeDisabled();
	});

	it("renders empty state when no candidates are discovered at all", async () => {
		discoverMock.mockResolvedValueOnce({ candidates: [], warnings: [] });
		renderWithQuery(
			<LibraryImportPanel onClose={vi.fn()} onImported={async () => {}} />,
		);
		expect(
			await screen.findByText(/no configurations discovered/i),
		).toBeInTheDocument();
		expect(
			screen.getByRole("button", { name: /import selected/i }),
		).toBeDisabled();
	});

	it("defaults existing items to skip and supports overwrite and rename", async () => {
		const summary: LibraryImportResult = {
			results: [
				{
					candidateId: "ssh:antigravity:skills:deploy",
					name: "deploy-prod",
					status: "imported",
				},
			],
			importedCount: 1,
			overwrittenCount: 0,
			skippedCount: 0,
			failedCount: 0,
		};
		importMock.mockResolvedValueOnce(summary);
		const onImported = vi.fn().mockResolvedValue(undefined);

		renderWithQuery(
			<LibraryImportPanel onClose={vi.fn()} onImported={onImported} />,
		);
		await screen.findByText("deploy");

		const actionSelect = screen.getByLabelText("Conflict action for deploy");
		expect(actionSelect).toHaveTextContent("Skip");

		fireEvent.click(screen.getByLabelText("Select deploy"));
		await chooseSelectOption(actionSelect, "Rename");

		const renameInput = screen.getByLabelText("New name for deploy");
		fireEvent.change(renameInput, { target: { value: "deploy-prod" } });

		fireEvent.click(screen.getByRole("button", { name: /import selected/i }));

		await waitFor(() => expect(importMock).toHaveBeenCalledTimes(1));
		expect(importMock).toHaveBeenCalledWith([
			expect.objectContaining({
				candidateId: "ssh:antigravity:skills:deploy",
				name: "deploy-prod",
				conflictAction: "rename",
				sourceKind: "ssh",
				sshEnvId: "ssh-1",
			}),
		]);
		expect(onImported).toHaveBeenCalledTimes(1);
		expect(await screen.findByText(/Imported: 1/)).toBeInTheDocument();
	});

	it("blocks submit on duplicate target in selection until renamed or deselected", async () => {
		renderWithQuery(
			<LibraryImportPanel onClose={vi.fn()} onImported={async () => {}} />,
		);
		await screen.findByText("deploy");

		const githubCheckboxes = screen.getAllByLabelText("Select github");
		fireEvent.click(githubCheckboxes[0] as HTMLElement);
		fireEvent.click(githubCheckboxes[1] as HTMLElement);

		expect(screen.getAllByText("Duplicate in selection")).toHaveLength(2);
		expect(
			screen.getByText(/duplicate targets in selection/i),
		).toBeInTheDocument();
		expect(
			screen.getByRole("button", { name: /import selected/i }),
		).toBeDisabled();

		const actionSelects = screen.getAllByLabelText(
			"Conflict action for github",
		);
		await chooseSelectOption(actionSelects[1] as HTMLElement, "Rename");
		const renameInput = screen.getByLabelText("New name for github");
		fireEvent.change(renameInput, { target: { value: "github-codex" } });

		expect(
			screen.queryByText("Duplicate in selection"),
		).not.toBeInTheDocument();
		expect(
			screen.getByRole("button", { name: /import selected/i }),
		).toBeEnabled();
	});

	it("requires explicit confirmation when selected items contain literal secrets", async () => {
		importMock.mockResolvedValueOnce({
			results: [
				{
					candidateId: "global:claude-code:settings:claude-settings",
					name: "claude-settings",
					status: "imported",
				},
			],
			importedCount: 1,
			overwrittenCount: 0,
			skippedCount: 0,
			failedCount: 0,
		});

		renderWithQuery(
			<LibraryImportPanel onClose={vi.fn()} onImported={async () => {}} />,
		);
		await screen.findByText("claude-settings");

		fireEvent.click(screen.getByLabelText("Select claude-settings"));
		expect(screen.getByText(/literal secrets detected/i)).toBeInTheDocument();
		expect(
			screen.getByRole("button", { name: /import selected/i }),
		).toBeDisabled();

		fireEvent.click(screen.getByLabelText(/confirm storing literal secrets/i));
		const importButton = screen.getByRole("button", {
			name: /import selected/i,
		});
		expect(importButton).toBeEnabled();

		fireEvent.click(importButton);
		await waitFor(() => expect(importMock).toHaveBeenCalledTimes(1));
		expect(importMock).toHaveBeenCalledWith([
			expect.objectContaining({
				candidateId: "global:claude-code:settings:claude-settings",
				agent: "claude-code",
				confirmLiteralSecrets: true,
			}),
		]);
	});

	it("opens from LibraryPage and refreshes library list after import", async () => {
		importMock.mockResolvedValueOnce({
			results: [
				{
					candidateId: "global:claude-code:mcps:github",
					name: "github",
					status: "imported",
				},
			],
			importedCount: 1,
			overwrittenCount: 0,
			skippedCount: 0,
			failedCount: 0,
		});

		renderWithQuery(<LibraryPage />);
		const openButton = await screen.findByRole("button", {
			name: /import from agents/i,
		});
		fireEvent.click(openButton);

		await screen.findByText("deploy");
		const githubCheckboxes = screen.getAllByLabelText("Select github");
		fireEvent.click(githubCheckboxes[0] as HTMLElement);
		fireEvent.click(screen.getByRole("button", { name: /import selected/i }));

		await waitFor(() => expect(listMock).toHaveBeenCalledTimes(2));
	});
});
