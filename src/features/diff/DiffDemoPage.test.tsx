import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { DiffDemoPage } from "./DiffDemoPage";

vi.mock("@/components/widgets/CodeEditor", () => ({
	CodeEditor: ({
		value,
		onChange,
		ariaLabel,
	}: {
		value: string;
		onChange: (value: string) => void;
		ariaLabel: string;
	}) => (
		<textarea
			aria-label={ariaLabel}
			value={value}
			onChange={(event) => onChange(event.target.value)}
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

	it("renders split editor and diff in wide viewport and resets edits", () => {
		setViewportWidth(1280);
		render(<DiffDemoPage />);

		expect(screen.getByRole("heading", { name: "Diff demo" })).toBeVisible();
		const resetButton = screen.getByRole("button", { name: "Reset sample" });
		expect(resetButton).toBeDisabled();

		const diffSection = screen.getByLabelText("Changes from original");
		expect(diffSection).toHaveTextContent("/workspace");
		expect(diffSection).toHaveTextContent("/home/demo");

		const editor = screen.getByLabelText("Sample editor");
		fireEvent.change(editor, {
			target: {
				value: `{
  "mcpServers": {
    "filesystem": {
      "command": "npx",
      "args": ["-y", "@modelcontextprotocol/server-filesystem", "/workspace"]
    }
  }
}`,
			},
		});

		expect(resetButton).toBeEnabled();
		expect(screen.getByText("No changes from the original.")).toBeVisible();

		fireEvent.click(resetButton);
		expect(resetButton).toBeDisabled();
		expect(diffSection).toHaveTextContent("/home/demo");
	});

	it("switches to tabbed layout on narrow viewports", () => {
		setViewportWidth(720);
		render(<DiffDemoPage />);

		const editorTab = screen.getByRole("tab", { name: "Sample editor" });
		const diffTab = screen.getByRole("tab", { name: "Changes from original" });
		expect(editorTab).toBeVisible();
		expect(diffTab).toBeVisible();

		fireEvent.mouseDown(diffTab);
		fireEvent.click(diffTab);
		expect(screen.getByLabelText("Changes from original")).toBeVisible();
	});
});
