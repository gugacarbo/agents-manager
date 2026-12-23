import { EditorView } from "@codemirror/view";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import {
	act,
	cleanup,
	fireEvent,
	render,
	screen,
	waitFor,
} from "@testing-library/react";
import type { ReactNode } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { LibraryEditor } from "./LibraryEditor";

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

const { libraryApi } = vi.hoisted(() => ({
	libraryApi: {
		read: vi.fn(),
		save: vi.fn(),
		message: (e: unknown) => (e instanceof Error ? e.message : String(e)),
	},
}));
vi.mock("@/lib/ipc/library", () => ({
	libraryItemsQueryKey: ["library-items"] as const,
	libraryItemContentQueryKey: (id: string) => ["library-item", id] as const,
	libraryImportCandidatesQueryKey: ["library-import-candidates"] as const,
	library: libraryApi,
}));
const { editorMode } = vi.hoisted(() => ({ editorMode: { real: false } }));
vi.mock("@/components/widgets/CodeEditor", async (original) => {
	const actual =
		await original<typeof import("@/components/widgets/CodeEditor")>();
	const Textarea = ({
		value,
		onChange,
		ariaLabel,
	}: {
		value: string;
		onChange: (value: string, masked: string) => void;
		ariaLabel: string;
	}) => (
		<textarea
			aria-label={ariaLabel}
			value={value}
			onChange={(event) => onChange(event.target.value, event.target.value)}
		/>
	);
	return {
		CodeEditor: (props: Parameters<typeof actual.CodeEditor>[0]) =>
			editorMode.real ? (
				<actual.CodeEditor {...props} />
			) : (
				<Textarea {...(props as Parameters<typeof Textarea>[0])} />
			),
	};
});

describe("LibraryEditor secret confirmation", () => {
	afterEach(() => cleanup());
	beforeEach(() => vi.clearAllMocks());

	it("shows confirmation when save rejects with Error+code (not a raw string)", async () => {
		libraryApi.save.mockRejectedValueOnce(
			Object.assign(new Error("Literal secret confirmation required."), {
				code: "SecretConfirmationRequired",
			}),
		);
		renderWithQuery(
			<LibraryEditor item={null} onClose={() => {}} onSaved={async () => {}} />,
		);
		const nameInput = screen.getByLabelText(/^name$/i);
		fireEvent.change(nameInput, { target: { value: "My item" } });
		const content = await screen.findByLabelText(/content/i);
		fireEvent.change(content, { target: { value: "token=abc" } });
		expect(screen.queryByRole("checkbox")).not.toBeInTheDocument();
		fireEvent.click(screen.getByRole("button", { name: "Save item" }));
		const checkbox = await screen.findByRole("checkbox");
		expect(checkbox).not.toBeChecked();
		expect(
			screen.getByText(/This item contains literal secrets/),
		).toBeInTheDocument();
		expect(screen.getByRole("button", { name: "Save item" })).toBeDisabled();
		fireEvent.click(checkbox);
		expect(screen.getByRole("button", { name: "Save item" })).toBeEnabled();
	});

	it("optimistically updates cached item content on save and rolls back on error", async () => {
		const queryClient = createTestQueryClient();
		libraryApi.read.mockResolvedValue({
			content: "initial content",
			secretSpans: [],
		});
		let rejectSave: (err: Error) => void = () => {};
		libraryApi.save.mockImplementationOnce(
			() =>
				new Promise((_resolve, reject) => {
					rejectSave = reject;
				}),
		);

		renderWithQuery(
			<LibraryEditor
				item={{
					id: "rules--style",
					name: "style",
					category: "rules",
					sourcePath: "/lib/rules/style.md",
					hasLiteralSecrets: false,
					targets: [],
				}}
				onClose={() => {}}
				onSaved={async () => {}}
			/>,
			queryClient,
		);

		const textarea = await screen.findByLabelText(/content/i);
		await waitFor(() => expect(textarea).toHaveValue("initial content"));

		fireEvent.change(textarea, { target: { value: "updated content" } });
		fireEvent.click(screen.getByRole("button", { name: "Save item" }));

		await waitFor(() =>
			expect(
				queryClient.getQueryData(["library-item", "rules--style"]),
			).toEqual({
				content: "updated content",
				secretSpans: [],
			}),
		);

		rejectSave(new Error("disk full"));

		expect(await screen.findByText("disk full")).toBeInTheDocument();
		expect(queryClient.getQueryData(["library-item", "rules--style"])).toEqual({
			content: "initial content",
			secretSpans: [],
		});
	});
});

describe("LibraryEditor new item with the real CodeEditor", () => {
	beforeEach(() => {
		vi.clearAllMocks();
		editorMode.real = true;
	});
	afterEach(() => {
		cleanup();
		editorMode.real = false;
	});

	it("saves what is typed into an empty editor", async () => {
		libraryApi.save.mockResolvedValue(undefined);
		renderWithQuery(
			<LibraryEditor item={null} onClose={() => {}} onSaved={async () => {}} />,
		);
		expect(
			screen.getByRole("heading", { name: "New item" }),
		).toBeInTheDocument();
		fireEvent.change(screen.getByLabelText(/^name$/i), {
			target: { value: "style" },
		});
		const textbox = await screen.findByRole("textbox", { name: /content/i });
		expect(textbox).toHaveAttribute("contenteditable", "true");
		const view = EditorView.findFromDOM(textbox);
		if (!view) throw new Error("expected a CodeMirror editor");
		act(() => {
			view.dispatch({ changes: { from: 0, insert: "# Style" } });
		});

		fireEvent.click(screen.getByRole("button", { name: "Save item" }));

		await waitFor(() => expect(libraryApi.save).toHaveBeenCalled());
		expect(JSON.stringify(libraryApi.save.mock.calls[0])).toContain("# Style");
		expect(libraryApi.read).not.toHaveBeenCalled();
	});
});
