import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { DiffDemoPage } from "./DiffDemoPage";

vi.mock("@/components/widgets/CodeEditor", () => ({
	CodeEditor: ({
		value,
		onChange,
		readOnly,
		revealSecrets,
		secretSpans,
		ariaLabel,
	}: {
		value: string;
		onChange?: (value: string) => void;
		readOnly?: boolean;
		revealSecrets?: boolean;
		secretSpans?: unknown[];
		ariaLabel: string;
	}) => (
		<textarea
			aria-label={ariaLabel}
			value={value}
			readOnly={readOnly}
			data-read-only={readOnly ? "true" : "false"}
			data-has-on-change={onChange ? "true" : "false"}
			data-reveal-secrets={revealSecrets ? "true" : "false"}
			data-secret-span-count={secretSpans?.length ?? 0}
			onChange={(event) => onChange?.(event.target.value)}
		/>
	),
}));

const originalInnerWidth = window.innerWidth;

function setViewportWidth(width: number) {
	Object.defineProperty(window, "innerWidth", {
		configurable: true,
		writable: true,
		value: width,
	});
	window.dispatchEvent(new Event("resize"));
}

describe("DiffDemoPage", () => {
	afterEach(() => {
		cleanup();
		setViewportWidth(originalInnerWidth);
	});

	it("renders a read-only masked sample with diff in wide viewport and no editing/reset", () => {
		setViewportWidth(1280);
		render(<DiffDemoPage />);

		expect(screen.getByRole("heading", { name: "Diff demo" })).toBeVisible();
		// No editing affordance: the sample is read-only, so there is no
		// Reset button and no effective onChange to mutate the draft.
		expect(screen.queryByRole("button", { name: "Reset sample" })).toBeNull();

		const editor = screen.getByLabelText("Sample editor");
		expect(editor).toHaveAttribute("data-read-only", "true");
		expect(editor).toHaveAttribute("data-has-on-change", "false");
		expect(editor).toHaveAttribute("data-reveal-secrets", "false");
		expect(editor).toHaveAttribute("data-secret-span-count", "0");
		expect(editor).toHaveProperty("readOnly", true);

		// Attempting to edit cannot change the displayed sample.
		fireEvent.change(editor, { target: { value: '{"changed":true}' } });
		expect((editor as HTMLTextAreaElement).value).toContain("/home/demo");

		// The masked diff is present and shows the sample difference.
		const diffSection = screen.getByLabelText("Changes from original");
		expect(diffSection).toHaveTextContent("/workspace");
		expect(diffSection).toHaveTextContent("/home/demo");
	});

	it("switches to tabbed layout on narrow viewports", () => {
		setViewportWidth(720);
		render(<DiffDemoPage />);

		const editorTab = screen.getByRole("tab", { name: "Sample editor" });
		const diffTab = screen.getByRole("tab", { name: "Changes from original" });
		expect(editorTab).toBeVisible();
		expect(diffTab).toBeVisible();

		const editor = screen.getByLabelText("Sample editor");
		expect(editor).toHaveAttribute("data-read-only", "true");
		expect(editor).toHaveAttribute("data-has-on-change", "false");

		fireEvent.mouseDown(diffTab);
		fireEvent.click(diffTab);
		expect(screen.getByLabelText("Changes from original")).toBeVisible();
		expect(screen.getByLabelText("Changes from original")).toHaveTextContent(
			"/home/demo",
		);
	});
});
