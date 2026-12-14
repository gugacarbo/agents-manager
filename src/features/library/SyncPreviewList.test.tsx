import { render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { SyncPreviewList } from "./SyncPreviewList";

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
describe("sync preview", () => {
	it("masks secrets in both versions without changing other content", () => {
		render(
			<SyncPreviewList
				items={[
					{
						targetPath: "/target",
						agent: "codex",
						scope: "global",
						projectId: null,
						strategy: "merge",
						currentContent: "token=old-value",
						proposedContent: "token=new-value",
						currentSecretSpans: [{ startByte: 6, endByte: 15, kind: "token" }],
						proposedSecretSpans: [{ startByte: 6, endByte: 15, kind: "token" }],
						expectedSha256: "hash",
						changed: true,
						warnings: [],
						sshEnvId: null,
						skillAuxFiles: [],
					},
				]}
			/>,
		);
		expect(screen.getByText(/token=••••••/)).toBeInTheDocument();
		expect(screen.queryByText(/old-value|new-value/)).not.toBeInTheDocument();
	});

	it("lists skill auxiliary inventory with change status and secret badge", () => {
		render(
			<SyncPreviewList
				items={[
					{
						targetPath: "/target/skills/demo/SKILL.md",
						agent: "codex",
						scope: "global",
						projectId: null,
						strategy: "copy",
						currentContent: "# Old",
						proposedContent: "# New",
						currentSecretSpans: [],
						proposedSecretSpans: [],
						expectedSha256: "hash",
						changed: true,
						warnings: [],
						sshEnvId: null,
						skillAuxFiles: [
							{
								relativePath: "references/old.md",
								currentSha256: "aaa",
								proposedSha256: null,
								changed: true,
								hasLiteralSecrets: true,
							},
							{
								relativePath: "scripts/run.sh",
								currentSha256: null,
								proposedSha256: "bbb",
								changed: true,
								hasLiteralSecrets: false,
							},
						],
					},
				]}
			/>,
		);
		expect(screen.getByText("references/old.md")).toBeInTheDocument();
		expect(screen.getByText("Removed")).toBeInTheDocument();
		expect(screen.getByText("Contains secrets")).toBeInTheDocument();
		expect(screen.getByText("scripts/run.sh")).toBeInTheDocument();
		expect(screen.getByText("New")).toBeInTheDocument();
	});
});
