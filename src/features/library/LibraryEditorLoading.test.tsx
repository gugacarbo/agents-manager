import { EditorView } from "@codemirror/view";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, cleanup, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { LibraryItem } from "@/lib/ipc/library";
import { LibraryEditor } from "./LibraryEditor";

const { read } = vi.hoisted(() => ({ read: vi.fn() }));
vi.mock("@/lib/ipc/library", async (original) => ({
	...(await original<typeof import("@/lib/ipc/library")>()),
	library: { read, message: String },
}));

afterEach(cleanup);

const item: LibraryItem = {
	id: "rules/demo",
	category: "rules",
	name: "demo",
	sourcePath: "/demo.md",
	hasLiteralSecrets: false,
	targets: [],
};

function renderEditor() {
	const client = new QueryClient({
		defaultOptions: { queries: { retry: false } },
	});
	render(
		<QueryClientProvider client={client}>
			<LibraryEditor item={item} onClose={() => {}} onSaved={async () => {}} />
		</QueryClientProvider>,
	);
	return client;
}

describe("LibraryEditor before the content arrives", () => {
	it.each([
		["is loading", () => new Promise(() => {})],
		["failed to load", () => Promise.reject(new Error("offline"))],
	])("blocks editing while it %s", async (_name, result) => {
		read.mockImplementation(result);
		renderEditor();
		await waitFor(() => expect(read).toHaveBeenCalled());
		expect(screen.getByLabelText("Name")).toBeDisabled();
		expect(screen.getByRole("button", { name: "Save item" })).toBeDisabled();
		expect(
			screen.getByLabelText("Library item content").closest(".cm-editor"),
		).not.toBeNull();
	});

	it("enables editing once loaded", async () => {
		read.mockResolvedValue({ content: "hello", secretSpans: [] });
		renderEditor();
		await waitFor(() =>
			expect(screen.getByLabelText("Name")).not.toBeDisabled(),
		);
	});
});

describe("LibraryEditor with a draft", () => {
	it("does not reread the item behind the draft", async () => {
		read.mockReset();
		read.mockResolvedValue({ content: "hello", secretSpans: [] });
		const client = renderEditor();
		await waitFor(() =>
			expect(screen.getByLabelText("Name")).not.toBeDisabled(),
		);
		const editor = screen
			.getByLabelText("Library item content")
			.closest(".cm-editor") as HTMLElement;
		const view = EditorView.findFromDOM(editor);
		act(() => view?.dispatch({ changes: { from: 0, insert: "mine " } }));
		await act(() =>
			client.invalidateQueries({ queryKey: ["library-item", item.id] }),
		);
		expect(read).toHaveBeenCalledTimes(1);
		expect(screen.getByLabelText("Name")).not.toBeDisabled();
	});
});
