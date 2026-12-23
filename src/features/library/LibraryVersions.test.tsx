import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { LibraryVersions } from "./LibraryVersions";

const { restoreVersion } = vi.hoisted(() => ({
	restoreVersion: vi.fn(async () => {}),
}));
vi.mock("@/lib/ipc/library", () => ({
	libraryItemsQueryKey: ["library-items"] as const,
	libraryItemContentQueryKey: (id: string) => ["library-item", id] as const,
	libraryImportCandidatesQueryKey: ["library-import-candidates"] as const,
	library: {
		versions: async () => [{ id: "v1", createdAt: "2026-01-02T03:04:05Z" }],
		readVersion: async () => ({ content: "older text", secretSpans: [] }),
		restoreVersion,
		message: String,
	},
}));
vi.mock("@/components/widgets/CodeEditor", () => ({
	DiffViewer: ({ modified }: { modified: string }) => <pre>{modified}</pre>,
}));

afterEach(cleanup);

describe("LibraryVersions", () => {
	it("restores over the content the user was shown", async () => {
		render(
			<QueryClientProvider client={new QueryClient()}>
				<LibraryVersions
					item={{
						id: "rules--demo",
						name: "demo",
						category: "rules",
						sourcePath: "/lib/rules/demo.md",
						hasLiteralSecrets: false,
						targets: [],
					}}
					current={{ content: "shown text", secretSpans: [] }}
				/>
			</QueryClientProvider>,
		);
		fireEvent.click(screen.getByRole("button", { name: "Previous versions" }));
		fireEvent.click(await screen.findByRole("button", { name: /2026/ }));
		await screen.findByText("older text");
		fireEvent.click(
			screen.getByRole("button", { name: "Restore this version" }),
		);
		fireEvent.click(screen.getByRole("button", { name: "Confirm restore" }));

		await vi.waitFor(() =>
			expect(restoreVersion).toHaveBeenCalledWith(
				"rules--demo",
				"v1",
				"shown text",
			),
		);
	});
});
