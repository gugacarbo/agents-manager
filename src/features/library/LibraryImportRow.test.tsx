import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import type { LibraryImportCandidate } from "@/lib/ipc/library";
import { LibraryImportRow } from "./LibraryImportRow";

const secret = "hidden-secret-value";

function candidate(
	overrides: Partial<LibraryImportCandidate>,
): LibraryImportCandidate {
	return {
		candidateId: "c1",
		category: "mcps",
		name: "demo",
		slug: "demo",
		targetItemId: "demo",
		agent: "claude",
		sourceKind: "global",
		sourceLabel: "global",
		sourcePath: "/home/user/.claude.json",
		conflictStatus: "new",
		hasLiteralSecrets: true,
		previewContent: `"env": {"ANTHROPIC_AUTH_TOKEN": "${secret}"}`,
		...overrides,
	} as LibraryImportCandidate;
}

const draft = {
	selected: false,
	conflictAction: "skip",
	customName: "",
} as const;

describe("LibraryImportRow preview", () => {
	afterEach(() => {
		cleanup();
	});

	it("masks previewed secrets until the reveal control is used", () => {
		render(
			<ul>
				<LibraryImportRow
					candidate={candidate({})}
					draft={{ ...draft }}
					isDuplicate={false}
					onChange={() => {}}
				/>
			</ul>,
		);
		fireEvent.click(screen.getByRole("button", { name: /preview/i }));
		expect(document.querySelector("pre")?.textContent).not.toContain(secret);

		fireEvent.click(screen.getByRole("button", { name: /reveal|mostrar/i }));
		expect(document.querySelector("pre")?.textContent).toContain(secret);
	});

	it("shows plain previews for candidates without secrets", () => {
		const content = '"name": "plain"';
		render(
			<ul>
				<LibraryImportRow
					candidate={candidate({
						hasLiteralSecrets: false,
						previewContent: content,
					})}
					draft={{ ...draft }}
					isDuplicate={false}
					onChange={() => {}}
				/>
			</ul>,
		);
		fireEvent.click(screen.getByRole("button", { name: /preview/i }));
		expect(document.querySelector("pre")?.textContent).toBe(content);
		expect(
			screen.queryByRole("button", { name: /reveal|mostrar/i }),
		).toBeNull();
	});
});
