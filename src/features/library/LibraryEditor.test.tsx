import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { LibraryEditor } from "./LibraryEditor";

const { libraryApi } = vi.hoisted(() => ({
	libraryApi: {
		read: vi.fn(),
		save: vi.fn(),
		message: (e: unknown) => (e instanceof Error ? e.message : String(e)),
	},
}));
vi.mock("@/lib/ipc/library", () => ({ library: libraryApi }));
vi.mock("@/components/widgets/CodeEditor", () => ({
	CodeEditor: ({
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
	),
}));

describe("LibraryEditor secret confirmation", () => {
	afterEach(() => cleanup());
	beforeEach(() => vi.clearAllMocks());

	it("shows confirmation when save rejects with Error+code (not a raw string)", async () => {
		libraryApi.save.mockRejectedValueOnce(
			Object.assign(new Error("Literal secret confirmation required."), {
				code: "SecretConfirmationRequired",
			}),
		);
		render(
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
});
