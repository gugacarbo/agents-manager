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
import { LibrarySync } from "./LibrarySync";
import { matchPreviewToSelections } from "./use-library-sync";

function createTestQueryClient() {
	return new QueryClient({
		defaultOptions: { queries: { retry: false } },
	});
}

function renderWithQuery(ui: ReactNode, queryClient = createTestQueryClient()) {
	return render(
		<QueryClientProvider client={queryClient}>{ui}</QueryClientProvider>,
	);
}

const { state } = vi.hoisted(() => ({
	state: {
		preview: vi.fn(),
		apply: vi.fn(),
		deleteItem: vi.fn(),
		unlink: vi.fn(),
		listProjects: vi.fn(),
		listEnvs: vi.fn(),
	},
}));

vi.mock("@/lib/ipc/library", () => ({
	libraryItemsQueryKey: ["library-items"] as const,
	libraryItemContentQueryKey: (id: string) => ["library-item", id] as const,
	libraryImportCandidatesQueryKey: ["library-import-candidates"] as const,
	library: {
		preview: state.preview,
		apply: state.apply,
		delete: state.deleteItem,
		unlink: state.unlink,
		message: String,
	},
}));
vi.mock("@/lib/ipc/projects", () => ({
	projectsQueryKey: ["projects"] as const,
	projects: { list: state.listProjects },
}));
vi.mock("@/lib/ipc/environments", () => ({
	environmentsQueryKey: ["ssh-environments"] as const,
	environments: { list: state.listEnvs },
}));
vi.mock("@/components/widgets/CodeEditor", () => ({
	DiffViewer: ({
		original,
		modified,
	}: {
		original: string;
		modified: string;
	}) => (
		<div>
			{original} → {modified}
		</div>
	),
}));

afterEach(cleanup);

beforeEach(() => {
	state.unlink.mockReset().mockResolvedValue(undefined);
	state.preview.mockReset();
	state.deleteItem.mockReset().mockResolvedValue(undefined);
	state.apply
		.mockReset()
		.mockResolvedValue([
			{ targetPath: "/config", applied: true, strategyUsed: "merge" },
		]);
	state.listProjects.mockReset().mockResolvedValue([]);
	state.listEnvs.mockReset().mockResolvedValue([]);
});

describe("sync review", () => {
	it("shows drift, requires preview, and disables apply when nothing changes", async () => {
		state.preview.mockResolvedValue([
			{
				targetPath: "/config",
				agent: "codex",
				scope: "global",
				sshEnvId: null,
				strategy: "merge",
				currentContent: "same",
				proposedContent: "same",
				currentSecretSpans: [],
				proposedSecretSpans: [],
				expectedSha256: "hash",
				changed: false,
				warnings: [],
			},
		]);
		renderWithQuery(
			<LibrarySync
				item={{
					id: "1",
					name: "Example",
					category: "mcps",
					sourcePath: "/library",
					hasLiteralSecrets: false,
					targets: [
						{
							agent: "codex",
							scope: "global",
							path: "/config",
							status: "drifted",
						},
					],
				}}
				onEdit={() => {}}
				onRefresh={async () => {}}
				onClose={() => {}}
			/>,
		);
		expect(screen.getByText(/Drifted/)).toBeInTheDocument();
		expect(
			screen.queryByRole("button", { name: "Apply sync" }),
		).not.toBeInTheDocument();
		fireEvent.click(screen.getByRole("checkbox", { name: /Codex · Global/ }));
		fireEvent.click(screen.getByRole("button", { name: "Preview sync" }));
		expect(
			await screen.findByRole("button", { name: "Apply sync" }),
		).toBeDisabled();
	});

	it("blocks apply when the preview warns the target exists under symlink", async () => {
		state.preview.mockResolvedValue([
			{
				targetPath: "/config",
				agent: "codex",
				scope: "global",
				sshEnvId: null,
				strategy: "symlink",
				currentContent: "old",
				proposedContent: "new",
				currentSecretSpans: [],
				proposedSecretSpans: [],
				expectedSha256: "hash",
				changed: true,
				warnings: ["Target exists; choose copy explicitly to replace it"],
			},
		]);
		renderWithQuery(
			<LibrarySync
				item={{
					id: "1",
					name: "Example",
					category: "rules",
					sourcePath: "/library",
					hasLiteralSecrets: false,
					targets: [
						{
							agent: "codex",
							scope: "global",
							path: "/config",
							status: "drifted",
						},
					],
				}}
				onEdit={() => {}}
				onRefresh={async () => {}}
				onClose={() => {}}
			/>,
		);
		fireEvent.click(screen.getByRole("checkbox", { name: /Codex · Global/ }));
		fireEvent.click(screen.getByRole("button", { name: "Preview sync" }));
		// Changed, but the blocking warning keeps Apply disabled (no automatic
		// copy fallback): the user must explicitly choose copy and re-preview.
		expect(
			await screen.findByRole("button", { name: "Apply sync" }),
		).toBeDisabled();
	});

	it("defaults rules to copy without symlink opt-in and renders grouped SSH destinations", async () => {
		state.listEnvs.mockResolvedValue([
			{
				id: "ssh-1",
				name: "prod",
				connection: { mode: "alias", alias: "prod" },
			},
		]);
		state.preview.mockResolvedValue([
			{
				targetPath: "/remote/.codex/AGENTS.md",
				agent: "codex",
				scope: "global",
				sshEnvId: "ssh-1",
				strategy: "copy",
				currentContent: null,
				proposedContent: "text",
				currentSecretSpans: [],
				proposedSecretSpans: [],
				expectedSha256: null,
				changed: true,
				warnings: [],
			},
		]);
		renderWithQuery(
			<LibrarySync
				item={{
					id: "rule",
					name: "Rule",
					category: "rules",
					sourcePath: "/lib",
					hasLiteralSecrets: false,
					targets: [],
				}}
				onEdit={() => {}}
				onRefresh={async () => {}}
				onClose={() => {}}
			/>,
		);

		expect(await screen.findByText("SSH Environments")).toBeInTheDocument();
		expect(screen.getByText("Local Global")).toBeInTheDocument();
		const sshDest = screen.getByRole("checkbox", {
			name: "Codex · SSH: prod",
		});
		fireEvent.click(sshDest);
		expect(
			screen.queryByRole("checkbox", { name: /Use symlink/i }),
		).not.toBeInTheDocument();

		fireEvent.click(screen.getByRole("button", { name: "Preview sync" }));
		await waitFor(() =>
			expect(state.preview).toHaveBeenCalledWith("rule", [
				expect.objectContaining({
					agent: "codex",
					scope: "global",
					sshEnvId: "ssh-1",
				}),
			]),
		);
	});

	it("defaults local skills to copy and sends copy: false only when Use symlink is checked", async () => {
		state.listEnvs.mockResolvedValue([
			{
				id: "ssh-1",
				name: "prod",
				connection: { mode: "alias", alias: "prod" },
			},
		]);
		state.preview.mockResolvedValue([
			{
				targetPath: "/home/user/.codex/skills/deploy/SKILL.md",
				agent: "codex",
				scope: "global",
				sshEnvId: null,
				strategy: "symlink",
				currentContent: null,
				proposedContent: "# Skill",
				currentSecretSpans: [],
				proposedSecretSpans: [],
				expectedSha256: null,
				changed: true,
				warnings: [],
			},
		]);
		renderWithQuery(
			<LibrarySync
				item={{
					id: "skills--deploy",
					name: "deploy",
					category: "skills",
					sourcePath: "/lib/skills/deploy/SKILL.md",
					hasLiteralSecrets: false,
					targets: [],
				}}
				onEdit={() => {}}
				onRefresh={async () => {}}
				onClose={() => {}}
			/>,
		);

		await screen.findByText("SSH Environments");
		fireEvent.click(screen.getByRole("checkbox", { name: "Codex · Global" }));
		fireEvent.click(
			screen.getByRole("checkbox", { name: "Codex · SSH: prod" }),
		);

		expect(
			screen.getByRole("checkbox", {
				name: /Use symlink for Codex · Global \(local only\)/,
			}),
		).toBeInTheDocument();
		expect(
			screen.queryByRole("checkbox", {
				name: /Use symlink for Codex · SSH: prod/,
			}),
		).not.toBeInTheDocument();

		fireEvent.click(
			screen.getByRole("checkbox", {
				name: /Use symlink for Codex · Global \(local only\)/,
			}),
		);
		fireEvent.click(screen.getByRole("button", { name: "Preview sync" }));
		await waitFor(() =>
			expect(state.preview).toHaveBeenCalledWith("skills--deploy", [
				expect.objectContaining({ agent: "codex", copy: false }),
				expect.objectContaining({ agent: "codex", sshEnvId: "ssh-1" }),
			]),
		);
	});

	it("filters destinations to matching agent for per-agent settings items", async () => {
		renderWithQuery(
			<LibrarySync
				item={{
					id: "settings--claude-code--defaults",
					name: "defaults",
					category: "settings",
					agent: "claude-code",
					sourcePath: "/lib/settings/claude-code/defaults.json",
					hasLiteralSecrets: false,
					targets: [],
				}}
				onEdit={() => {}}
				onRefresh={async () => {}}
				onClose={() => {}}
			/>,
		);

		expect(
			await screen.findByRole("checkbox", { name: "Claude Code · Global" }),
		).toBeInTheDocument();
		expect(
			screen.queryByRole("checkbox", { name: "Codex · Global" }),
		).not.toBeInTheDocument();
		expect(
			screen.queryByRole("checkbox", { name: "Antigravity · Global" }),
		).not.toBeInTheDocument();
	});

	it("offers no project destination for Antigravity settings", async () => {
		state.listProjects.mockResolvedValue([
			{ id: "proj-a", name: "App", rootPath: "/work/app", available: true },
		]);
		const item = {
			id: "settings--antigravity--defaults",
			name: "defaults",
			category: "settings" as const,
			agent: "antigravity" as const,
			sourcePath: "/lib/settings/antigravity/defaults.json",
			hasLiteralSecrets: false,
			targets: [],
		};
		const props = {
			onEdit: () => {},
			onRefresh: async () => {},
			onClose: () => {},
		};
		renderWithQuery(<LibrarySync item={item} {...props} />);
		expect(
			await screen.findByRole("checkbox", { name: "Antigravity · Global" }),
		).toBeInTheDocument();
		await waitFor(() => expect(state.listProjects).toHaveBeenCalled());
		cleanup();

		renderWithQuery(
			<LibrarySync
				item={{ ...item, agent: undefined, category: "mcps" }}
				{...props}
			/>,
		);
		expect(
			await screen.findByRole("checkbox", { name: "Antigravity · App" }),
		).toBeInTheDocument();
		cleanup();

		renderWithQuery(
			<LibrarySync item={{ ...item, agent: undefined }} {...props} />,
		);
		expect(
			await screen.findByRole("checkbox", { name: "Codex · App" }),
		).toBeInTheDocument();
		expect(
			screen.queryByRole("checkbox", { name: "Antigravity · App" }),
		).not.toBeInTheDocument();
	});

	it("applies sync using the selected targets and preview hashes", async () => {
		state.preview.mockResolvedValue([
			{
				targetPath: "/config",
				agent: "codex",
				scope: "global",
				sshEnvId: null,
				strategy: "merge",
				currentContent: "old",
				proposedContent: "new",
				currentSecretSpans: [],
				proposedSecretSpans: [],
				expectedSha256: "hash-1",
				changed: true,
				warnings: [],
			},
		]);
		renderWithQuery(
			<LibrarySync
				item={{
					id: "mcps--demo",
					name: "demo",
					category: "mcps",
					sourcePath: "/lib/mcps/demo.json",
					hasLiteralSecrets: false,
					targets: [],
				}}
				onEdit={() => {}}
				onRefresh={async () => {}}
				onClose={() => {}}
			/>,
		);
		fireEvent.click(screen.getByRole("checkbox", { name: /Codex · Global/ }));
		fireEvent.click(screen.getByRole("button", { name: "Preview sync" }));
		const applyButton = await screen.findByRole("button", {
			name: "Apply sync",
		});
		expect(applyButton).toBeEnabled();
		fireEvent.click(applyButton);
		await waitFor(() =>
			expect(state.apply).toHaveBeenCalledWith("mcps--demo", [
				{
					selection: expect.objectContaining({
						agent: "codex",
						scope: "global",
					}),
					expectedSha256: "hash-1",
				},
			]),
		);
		expect(await screen.findByText(/Applied \(merge\)/)).toBeInTheDocument();
	});

	it("shows a ghost item as missing-source, omits sync/preview, and deletes it", async () => {
		const onClose = vi.fn();
		renderWithQuery(
			<LibrarySync
				item={{
					id: "rules--ghost",
					name: "ghost",
					category: "rules",
					sourcePath: "/lib/rules/ghost.md",
					hasLiteralSecrets: false,
					targets: [],
					sourceMissing: true,
				}}
				onEdit={() => {}}
				onRefresh={async () => {}}
				onClose={onClose}
			/>,
		);
		expect(screen.getByText("Missing source")).toBeInTheDocument();
		expect(
			screen.queryByRole("button", { name: "Preview sync" }),
		).not.toBeInTheDocument();
		expect(
			screen.queryByRole("button", { name: /Edit item/i }),
		).not.toBeInTheDocument();
		fireEvent.click(screen.getByRole("button", { name: /Delete item/i }));
		fireEvent.click(
			await screen.findByRole("button", { name: "Confirm delete" }),
		);
		await waitFor(() =>
			expect(state.deleteItem).toHaveBeenCalledWith("rules--ghost", undefined),
		);
		await waitFor(() => expect(onClose).toHaveBeenCalled());
	});

	it("deletes an item whose source vanished after its content was read", async () => {
		const queryClient = createTestQueryClient();
		queryClient.setQueryData(["library-item", "rules--ghost"], {
			content: "gone",
			secretSpans: [],
		});
		renderWithQuery(
			<LibrarySync
				item={{
					id: "rules--ghost",
					name: "ghost",
					category: "rules",
					sourcePath: "/lib/rules/ghost.md",
					hasLiteralSecrets: false,
					targets: [],
					sourceMissing: true,
				}}
				onEdit={() => {}}
				onRefresh={async () => {}}
				onClose={() => {}}
			/>,
			queryClient,
		);
		fireEvent.click(screen.getByRole("button", { name: /Delete item/i }));
		fireEvent.click(
			await screen.findByRole("button", { name: "Confirm delete" }),
		);
		await waitFor(() =>
			expect(state.deleteItem).toHaveBeenCalledWith("rules--ghost", undefined),
		);
	});

	it("repairs a drifted symlink target preserving the symlink strategy", async () => {
		state.preview.mockResolvedValue([
			{
				targetPath: "/skills/demo/SKILL.md",
				agent: "codex",
				scope: "global",
				sshEnvId: null,
				strategy: "symlink",
				currentContent: "# Old",
				proposedContent: "# New",
				currentSecretSpans: [],
				proposedSecretSpans: [],
				expectedSha256: null,
				changed: true,
				warnings: [],
			},
		]);
		renderWithQuery(
			<LibrarySync
				item={{
					id: "skills--demo",
					name: "demo",
					category: "skills",
					sourcePath: "/lib/skills/demo/SKILL.md",
					hasLiteralSecrets: false,
					targets: [
						{
							agent: "codex",
							scope: "global",
							path: "/skills/demo/SKILL.md",
							status: "drifted",
							strategy: "symlink",
						},
					],
				}}
				onEdit={() => {}}
				onRefresh={async () => {}}
				onClose={() => {}}
			/>,
		);
		fireEvent.click(screen.getByRole("button", { name: "Inspect / repair" }));
		fireEvent.click(screen.getByRole("button", { name: "Preview sync" }));
		await waitFor(() =>
			expect(state.preview).toHaveBeenCalledWith("skills--demo", [
				expect.objectContaining({ agent: "codex", copy: false }),
			]),
		);
	});

	it("dedupes Global + project rooted at home: preview subsequence reaches Apply with only the deduped selection", async () => {
		state.listProjects.mockResolvedValue([
			{
				id: "proj-home",
				name: "home-proj",
				rootPath: "/home/user",
				addedAt: "2026-01-01T00:00:00Z",
				available: true,
			},
		]);
		// Backend dedupes Global and the home-rooted project to one plan.
		state.preview.mockResolvedValue([
			{
				targetPath: "/home/user/.codex/AGENTS.md",
				agent: "codex",
				scope: "global",
				sshEnvId: null,
				strategy: "copy",
				currentContent: "old",
				proposedContent: "new",
				currentSecretSpans: [],
				proposedSecretSpans: [],
				expectedSha256: "hash-dedupe",
				changed: true,
				warnings: [],
			},
		]);
		renderWithQuery(
			<LibrarySync
				item={{
					id: "rules--demo",
					name: "demo",
					category: "rules",
					sourcePath: "/lib/rules/demo.md",
					hasLiteralSecrets: false,
					targets: [],
				}}
				onEdit={() => {}}
				onRefresh={async () => {}}
				onClose={() => {}}
			/>,
		);
		fireEvent.click(
			await screen.findByRole("checkbox", { name: "Codex · Global" }),
		);
		fireEvent.click(
			await screen.findByRole("checkbox", { name: "Codex · home-proj" }),
		);
		fireEvent.click(screen.getByRole("button", { name: "Preview sync" }));
		const applyButton = await screen.findByRole("button", {
			name: "Apply sync",
		});
		expect(applyButton).toBeEnabled();
		fireEvent.click(applyButton);
		await waitFor(() =>
			expect(state.apply).toHaveBeenCalledWith("rules--demo", [
				{
					selection: expect.objectContaining({
						agent: "codex",
						scope: "global",
					}),
					expectedSha256: "hash-dedupe",
				},
			]),
		);
	});

	it("matchPreviewToSelections disambiguates two same-root projects plus a third by projectId", () => {
		const sel = (projectId: string) => ({
			agent: "codex" as const,
			scope: "project" as const,
			projectId,
		});
		// proj-a and proj-b share a root (same agent/scope): the backend
		// dedupes them and previews only proj-a (kept) and proj-c. Without
		// projectId the proj-c preview would wrongly pair with proj-b and
		// its expectedSha256 would surface as a spurious ExternalConflict.
		const requested = [sel("proj-a"), sel("proj-b"), sel("proj-c")];
		const preview = [
			{
				agent: "codex" as const,
				scope: "project" as const,
				projectId: "proj-a",
				sshEnvId: null,
			},
			{
				agent: "codex" as const,
				scope: "project" as const,
				projectId: "proj-c",
				sshEnvId: null,
			},
		];
		expect(matchPreviewToSelections(requested, preview)).toEqual([
			requested[0],
			requested[2],
		]);
	});

	it("unlinks an SSH target passing its sshEnvId", async () => {
		renderWithQuery(
			<LibrarySync
				item={{
					id: "rules--demo",
					name: "demo",
					category: "rules",
					sourcePath: "/lib/rules/demo.md",
					hasLiteralSecrets: false,
					targets: [
						{
							agent: "codex",
							scope: "global",
							projectId: null,
							sshEnvId: "ssh-1",
							path: "/remote/.codex/AGENTS.md",
							status: "in-sync",
						},
					],
				}}
				onEdit={() => {}}
				onRefresh={async () => {}}
				onClose={() => {}}
			/>,
		);
		fireEvent.click(screen.getByRole("button", { name: "Unlink" }));
		await waitFor(() =>
			expect(state.unlink).toHaveBeenCalledWith(
				"rules--demo",
				"/remote/.codex/AGENTS.md",
				"ssh-1",
			),
		);
	});

	it("optimistically unlinks a target from cached items and rolls back on error", async () => {
		const queryClient = createTestQueryClient();
		const cachedItem = {
			id: "rules--demo",
			name: "demo",
			category: "rules" as const,
			sourcePath: "/lib/rules/demo.md",
			hasLiteralSecrets: false,
			targets: [
				{
					agent: "codex" as const,
					scope: "global" as const,
					projectId: null,
					sshEnvId: "ssh-1",
					path: "/remote/.codex/AGENTS.md",
					status: "in-sync" as const,
				},
			],
		};
		queryClient.setQueryData(["library-items"], [cachedItem]);

		let rejectUnlink: (err: Error) => void = () => {};
		state.unlink.mockImplementationOnce(
			() =>
				new Promise((_resolve, reject) => {
					rejectUnlink = reject;
				}),
		);

		renderWithQuery(
			<LibrarySync
				item={cachedItem}
				onEdit={() => {}}
				onRefresh={async () => {}}
				onClose={() => {}}
			/>,
			queryClient,
		);

		fireEvent.click(screen.getByRole("button", { name: "Unlink" }));
		await waitFor(() =>
			expect(queryClient.getQueryData(["library-items"])).toEqual([
				{ ...cachedItem, targets: [] },
			]),
		);

		rejectUnlink(new Error("unlink failed"));
		expect(await screen.findByText(/unlink failed/)).toBeInTheDocument();
		expect(queryClient.getQueryData(["library-items"])).toEqual([cachedItem]);
	});

	it("optimistically deletes item from cached items and rolls back on error", async () => {
		const queryClient = createTestQueryClient();
		const cachedItem = {
			id: "rules--demo",
			name: "demo",
			category: "rules" as const,
			sourcePath: "/lib/rules/demo.md",
			hasLiteralSecrets: false,
			targets: [],
		};
		queryClient.setQueryData(["library-items"], [cachedItem]);

		let rejectDelete: (err: Error) => void = () => {};
		state.deleteItem.mockImplementationOnce(
			() =>
				new Promise((_resolve, reject) => {
					rejectDelete = reject;
				}),
		);

		renderWithQuery(
			<LibrarySync
				item={cachedItem}
				onEdit={() => {}}
				onRefresh={async () => {}}
				onClose={() => {}}
			/>,
			queryClient,
		);

		fireEvent.click(screen.getByRole("button", { name: /Delete item/i }));
		fireEvent.click(
			await screen.findByRole("button", { name: "Confirm delete" }),
		);

		await waitFor(() =>
			expect(queryClient.getQueryData(["library-items"])).toEqual([]),
		);

		rejectDelete(new Error("delete failed"));
		expect(await screen.findByText(/delete failed/)).toBeInTheDocument();
		expect(queryClient.getQueryData(["library-items"])).toEqual([cachedItem]);
	});
});
