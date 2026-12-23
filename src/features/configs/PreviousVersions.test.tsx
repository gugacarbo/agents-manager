import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { PreviousVersions } from "./PreviousVersions";

const { restore } = vi.hoisted(() => ({ restore: vi.fn() }));
vi.mock("@/lib/ipc/configs-backups", () => ({
	configBackups: {
		list: async () => [{ id: "v1", createdAt: "2026-01-02T03:04:05Z" }],
		read: async () => ({
			content: '{"env":{"API_KEY":"sk-previous-secret-value"}}',
			secretSpans: [],
		}),
		restore,
	},
}));
vi.mock("@/components/widgets/CodeEditor", () => ({
	DiffViewer: ({ modified }: { modified: string }) => <pre>{modified}</pre>,
}));

afterEach(cleanup);

describe("PreviousVersions", () => {
	it("shows a masked version and restores it only after confirmation", async () => {
		restore.mockResolvedValue({ sha256: "new", backupPath: "" });
		const onRestored = vi.fn(async () => {});
		render(
			<QueryClientProvider client={new QueryClient()}>
				<PreviousVersions
					base={{
						entry: {
							agent: "claude-code",
							category: "settings",
							label: "Settings",
							path: "/s.json",
							format: "json",
							exists: true,
						},
						content: "{}",
						sha256: "current",
						secretSpans: [],
					}}
					reveal={false}
					disabled={false}
					onRestored={onRestored}
				/>
			</QueryClientProvider>,
		);
		fireEvent.click(screen.getByRole("button", { name: "Previous versions" }));
		fireEvent.click(await screen.findByRole("button", { name: /2026/ }));
		await screen.findByText(/API_KEY/);
		expect(screen.queryByText(/sk-previous-secret-value/)).toBeNull();

		fireEvent.click(
			screen.getByRole("button", { name: "Restore this version" }),
		);
		expect(restore).not.toHaveBeenCalled();
		fireEvent.click(screen.getByRole("button", { name: "Confirm restore" }));
		await vi.waitFor(() => expect(onRestored).toHaveBeenCalled());
		expect(restore).toHaveBeenCalledWith("/s.json", "v1", "current");
	});
});
