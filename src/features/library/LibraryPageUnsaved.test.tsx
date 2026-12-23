import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { LibraryPage } from "./LibraryPage";

vi.mock("@/lib/ipc/library", async (original) => ({
	...(await original<typeof import("@/lib/ipc/library")>()),
	library: {
		list: async () => [],
		getSource: async () => ({ kind: "local" }),
		message: String,
	},
}));
vi.mock("@/lib/ipc/environments", async (original) => ({
	...(await original<typeof import("@/lib/ipc/environments")>()),
	environments: { list: async () => [] },
}));

afterEach(cleanup);

describe("LibraryPage unsaved draft", () => {
	it("asks before cancelling a new item with typed content", async () => {
		render(
			<QueryClientProvider client={new QueryClient()}>
				<LibraryPage />
			</QueryClientProvider>,
		);
		fireEvent.click(await screen.findByRole("button", { name: "New item" }));
		fireEvent.change(screen.getByLabelText("Name"), {
			target: { value: "draft" },
		});
		fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
		expect(
			await screen.findByText("Discard unsaved changes?"),
		).toBeInTheDocument();
	});
});
