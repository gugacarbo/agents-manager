import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import {
	act,
	cleanup,
	fireEvent,
	render,
	screen,
	waitFor,
} from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { ConfigEditor } from "./ConfigEditor";

function renderWithQueryClient(ui: React.ReactElement) {
	const queryClient = new QueryClient({
		defaultOptions: {
			queries: { retry: false },
			mutations: { retry: false },
		},
	});
	return render(
		<QueryClientProvider client={queryClient}>{ui}</QueryClientProvider>,
	);
}

const { state, toastMocks } = vi.hoisted(() => ({
	state: {
		changed: (_hash: string | null) => {},
		reads: 0,
		readSha: "latest",
		readFails: false,
		save: vi.fn(),
		preview: vi.fn(),
		saveStructured: vi.fn(),
	},
	toastMocks: { success: vi.fn(), error: vi.fn() },
}));
vi.mock("sonner", () => ({ toast: toastMocks }));
vi.mock("@/components/widgets/CodeEditor", () => ({
	CodeEditor: ({
		value,
		onChange,
	}: {
		value: string;
		onChange: (value: string, masked: string) => void;
	}) => (
		<textarea
			aria-label="Configuration editor"
			value={value}
			onChange={(event) => onChange(event.target.value, event.target.value)}
		/>
	),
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
vi.mock("@/lib/ipc/configs", () => ({
	configs: {
		watch: async (_path: string, changed: (hash: string | null) => void) => {
			state.changed = changed;
			return () => {};
		},
		read: async () => {
			state.reads++;
			if (state.readFails) throw new Error("unreadable");
			return {
				entry: {
					agent: "codex",
					category: "settings",
					label: "Config",
					path: "/test",
					format: "json",
					exists: true,
				},
				content: '{"disk":true}',
				sha256: state.readSha,
				secretSpans: [],
			};
		},
		save: state.save,
		message: () => "Error",
	},
	structuredConfigs: { preview: state.preview, save: state.saveStructured },
	// errorCode-based, mirroring ipc-errors.ts: normalized errors carry
	// `.code === "ExternalConflict"` (raw string equality no longer holds).
	isExternalConflict: (error: unknown) =>
		typeof error === "object" &&
		error !== null &&
		(error as { code?: unknown }).code === "ExternalConflict",
}));
afterEach(cleanup);

describe("unsaved state", () => {
	it("is not raised by opening the form without editing it", async () => {
		state.preview.mockResolvedValue({ content: "{}", secretSpans: [] });
		const onDirtyChange = vi.fn();
		renderWithQueryClient(
			<ConfigEditor
				initial={{
					entry: {
						agent: "codex",
						category: "settings",
						label: "Config",
						path: "/test",
						format: "json",
						exists: true,
					},
					content: "{}",
					sha256: "old",
					secretSpans: [],
				}}
				onDirtyChange={onDirtyChange}
			/>,
		);
		fireEvent.click(screen.getByRole("button", { name: "Structured" }));
		fireEvent.click(screen.getByRole("button", { name: "Switch to Raw" }));
		await screen.findByRole("textbox", { name: "Configuration editor" });

		expect(onDirtyChange).not.toHaveBeenCalledWith(true);
	});
});

describe("external changes", () => {
	it("requires reviewing the latest disk version and saves against its hash", async () => {
		state.save.mockResolvedValue({ sha256: "saved", backupPath: "/backup" });
		renderWithQueryClient(
			<ConfigEditor
				initial={{
					entry: {
						agent: "codex",
						category: "settings",
						label: "Config",
						path: "/test",
						format: "json",
						exists: true,
					},
					content: '{"old":true,"token":"hidden-value"}',
					sha256: "old",
					secretSpans: [{ startByte: 21, endByte: 33, kind: "token" }],
				}}
			/>,
		);
		expect(screen.getByText(/••••••/)).not.toHaveTextContent("hidden-value");
		fireEvent.change(
			screen.getByRole("textbox", { name: "Configuration editor" }),
			{ target: { value: '{"draft":true}' } },
		);
		await act(async () => state.changed("changed"));
		expect(screen.getByRole("button", { name: "Save" })).toBeDisabled();
		fireEvent.click(
			screen.getByRole("button", { name: "Overwrite (review diff)" }),
		);
		expect(
			await screen.findByText(/Review the diff against/),
		).toBeInTheDocument();
		expect(screen.getByText(/"disk":true/)).toHaveTextContent('{"draft":true}');
		fireEvent.click(screen.getByRole("button", { name: "Confirm overwrite" }));
		await waitFor(() =>
			expect(state.save).toHaveBeenCalledWith(
				"/test",
				'{"draft":true}',
				"latest",
			),
		);
	});
});

describe("review invalidation", () => {
	it("editing the draft after review requires reviewing again before saving", async () => {
		state.save.mockResolvedValue({ sha256: "saved", backupPath: "/backup" });
		renderWithQueryClient(
			<ConfigEditor
				initial={{
					entry: {
						agent: "codex",
						category: "settings",
						label: "Config",
						path: "/test",
						format: "json",
						exists: true,
					},
					content: '{"old":true}',
					sha256: "old",
					secretSpans: [],
				}}
			/>,
		);
		fireEvent.change(
			screen.getByRole("textbox", { name: "Configuration editor" }),
			{ target: { value: '{"draft":true}' } },
		);
		await act(async () => state.changed("changed"));
		fireEvent.click(
			screen.getByRole("button", { name: "Overwrite (review diff)" }),
		);
		expect(
			await screen.findByText(/Review the diff against/),
		).toBeInTheDocument();
		expect(
			screen.getByRole("button", { name: "Confirm overwrite" }),
		).toBeEnabled();
		// Edit after reviewing: confirmation must be invalidated.
		fireEvent.change(
			screen.getByRole("textbox", { name: "Configuration editor" }),
			{ target: { value: '{"draft":2}' } },
		);
		expect(
			screen.queryByRole("button", { name: "Confirm overwrite" }),
		).not.toBeInTheDocument();
		expect(screen.getByRole("button", { name: "Save" })).toBeDisabled();
		expect(state.save).not.toHaveBeenCalled();
		// Reviewing the edited draft re-enables confirmation.
		fireEvent.click(
			screen.getByRole("button", { name: "Overwrite (review diff)" }),
		);
		expect(
			await screen.findByText(/Review the diff against/),
		).toBeInTheDocument();
		expect(
			screen.getByRole("button", { name: "Confirm overwrite" }),
		).toBeEnabled();
	});

	it("masks a secret typed into the raw draft in the diff", async () => {
		renderWithQueryClient(
			<ConfigEditor
				initial={{
					entry: {
						agent: "codex",
						category: "settings",
						label: "Config",
						path: "/test",
						format: "json",
						exists: true,
					},
					content: '{"name":"demo"}',
					sha256: "old",
					secretSpans: [],
				}}
			/>,
		);
		fireEvent.change(
			screen.getByRole("textbox", { name: "Configuration editor" }),
			{ target: { value: '{"name":"demo","password":"brand-new-secret"}' } },
		);
		const diff = screen.getByText(/→/);
		expect(diff).not.toHaveTextContent("brand-new-secret");
		expect(diff).toHaveTextContent("••••••");
	});
});

describe("structured editing", () => {
	it("preserves a valid raw draft and requires preview before structured save", async () => {
		state.preview.mockResolvedValue({
			content: '{"old":2,"other":true}',
			secretSpans: [],
		});
		renderWithQueryClient(
			<ConfigEditor
				initial={{
					entry: {
						agent: "codex",
						category: "settings",
						label: "Config",
						path: "/test",
						format: "json",
						exists: true,
					},
					content: '{"old":1}',
					sha256: "old",
					secretSpans: [],
				}}
			/>,
		);
		fireEvent.change(
			screen.getByRole("textbox", { name: "Configuration editor" }),
			{ target: { value: '{"old":1,"other":true}' } },
		);
		fireEvent.click(screen.getByRole("button", { name: "Structured" }));
		fireEvent.change(screen.getByLabelText("old"), { target: { value: "2" } });
		expect(screen.getByRole("button", { name: "Save" })).toBeDisabled();
		fireEvent.click(screen.getByRole("button", { name: "Preview changes" }));
		await waitFor(() =>
			expect(state.preview).toHaveBeenCalledWith(
				expect.objectContaining({
					path: "/test",
					expectedSha256: "old",
					settingsPatch: { old: 2 },
				}),
				'{"old":1,"other":true}',
			),
		);
		expect(await screen.findByText(/"old":2/)).toBeInTheDocument();
		expect(screen.getByRole("button", { name: "Save" })).toBeEnabled();
		state.saveStructured.mockResolvedValue({
			sha256: "saved",
			backupPath: "/backup",
		});
		fireEvent.click(screen.getByRole("button", { name: "Save" }));
		await waitFor(() =>
			expect(state.saveStructured).toHaveBeenCalledWith(
				expect.objectContaining({
					expectedSha256: "old",
					settingsPatch: { old: 2 },
				}),
				'{"old":1,"other":true}',
			),
		);
	});
	it("does not offer a restore that would drop unsaved form edits", () => {
		renderWithQueryClient(
			<ConfigEditor
				initial={{
					entry: {
						agent: "codex",
						category: "settings",
						label: "Config",
						path: "/test",
						format: "json",
						exists: true,
					},
					content: '{"old":1}',
					sha256: "old",
					secretSpans: [],
				}}
			/>,
		);
		const previous = screen.getByRole("button", { name: "Previous versions" });
		fireEvent.click(screen.getByRole("button", { name: "Structured" }));
		expect(previous).toBeEnabled();
		fireEvent.change(screen.getByLabelText("old"), { target: { value: "2" } });
		expect(previous).toBeDisabled();
	});
	it("blocks structured mode when raw syntax is invalid", () => {
		renderWithQueryClient(
			<ConfigEditor
				initial={{
					entry: {
						agent: "codex",
						category: "settings",
						label: "Config",
						path: "/test",
						format: "json",
						exists: true,
					},
					content: "{}",
					sha256: "old",
					secretSpans: [],
				}}
			/>,
		);
		fireEvent.change(
			screen.getByRole("textbox", { name: "Configuration editor" }),
			{ target: { value: "{" } },
		);
		expect(screen.getByRole("button", { name: "Structured" })).toBeDisabled();
		expect(screen.getByRole("alert")).toHaveTextContent("Invalid json");
	});
});

describe("save feedback", () => {
	it("shows toast.success after a structured save", async () => {
		state.readSha = "saved";
		state.preview.mockResolvedValue({
			content: '{"old":2}',
			secretSpans: [],
		});
		state.saveStructured.mockResolvedValue({
			sha256: "saved",
			backupPath: "/backup",
		});
		renderWithQueryClient(
			<ConfigEditor
				initial={{
					entry: {
						agent: "codex",
						category: "settings",
						label: "Config",
						path: "/test",
						format: "json",
						exists: true,
					},
					content: '{"old":1}',
					sha256: "old",
					secretSpans: [],
				}}
			/>,
		);
		fireEvent.change(
			screen.getByRole("textbox", { name: "Configuration editor" }),
			{ target: { value: '{"old":1}' } },
		);
		fireEvent.click(screen.getByRole("button", { name: "Structured" }));
		fireEvent.change(screen.getByLabelText("old"), { target: { value: "2" } });
		fireEvent.click(screen.getByRole("button", { name: "Preview changes" }));
		await screen.findByText(/"old":2/);
		fireEvent.click(screen.getByRole("button", { name: "Save" }));
		await waitFor(() => expect(state.saveStructured).toHaveBeenCalled());
		await waitFor(() => expect(toastMocks.success).toHaveBeenCalled());
		state.readSha = "latest";
	});

	it("keeps the old hash when a structured save cannot be read back", async () => {
		state.preview.mockResolvedValue({ content: '{"old":2}', secretSpans: [] });
		state.saveStructured.mockReset();
		state.saveStructured.mockResolvedValue({
			sha256: "saved",
			backupPath: "/backup",
		});
		renderWithQueryClient(
			<ConfigEditor
				initial={{
					entry: {
						agent: "codex",
						category: "settings",
						label: "Config",
						path: "/test",
						format: "json",
						exists: true,
					},
					content: '{"old":1}',
					sha256: "old",
					secretSpans: [],
				}}
			/>,
		);
		fireEvent.click(screen.getByRole("button", { name: "Structured" }));
		fireEvent.change(screen.getByLabelText("old"), { target: { value: "2" } });
		fireEvent.click(screen.getByRole("button", { name: "Preview changes" }));
		await screen.findByText(/"old":2/);
		state.readFails = true;
		const save = screen.getByRole("button", { name: "Save" });
		fireEvent.click(save);
		await screen.findByRole("alert");
		fireEvent.click(save);
		await waitFor(() => expect(state.saveStructured).toHaveBeenCalledTimes(2));
		expect(state.saveStructured.mock.calls[1]?.[0]).toMatchObject({
			expectedSha256: "old",
		});
		state.readFails = false;
	});
});
