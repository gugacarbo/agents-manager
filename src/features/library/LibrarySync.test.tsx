import {
	cleanup,
	fireEvent,
	render,
	screen,
	waitFor,
} from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { LibrarySync } from "./LibrarySync";

const { state } = vi.hoisted(() => ({
	state: {
		preview: vi.fn(),
		listProjects: vi.fn(),
		listEnvs: vi.fn(),
	},
}));

vi.mock("@/lib/ipc/library", () => ({
	library: { preview: state.preview, message: String },
}));
vi.mock("@/lib/ipc/projects", () => ({
	projects: { list: state.listProjects },
}));
vi.mock("@/lib/ipc/environments", () => ({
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
	state.preview.mockReset();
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
		render(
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
		render(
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
		render(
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
		render(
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
});
