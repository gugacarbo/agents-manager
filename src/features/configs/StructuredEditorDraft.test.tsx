import {
	cleanup,
	fireEvent,
	render,
	screen,
	waitFor,
} from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { StructuredEditor } from "./StructuredEditor";

afterEach(cleanup);

function setup() {
	const onPreview = vi.fn().mockResolvedValue(undefined);
	render(
		<StructuredEditor
			content='{"env":{"A":"1","B":"2"}}'
			format="json"
			category="settings"
			busy={false}
			reveal
			onPreview={onPreview}
			onChange={() => {}}
		/>,
	);
	const type = (value: string) =>
		fireEvent.change(screen.getByLabelText("env"), { target: { value } });
	const click = (name: string) =>
		fireEvent.click(
			screen.getByRole("button", { name: new RegExp(`^${name}$`, "i") }),
		);
	return { onPreview, type, click };
}

describe("StructuredEditor draft", () => {
	it("keeps the same control while the JSON is half typed", () => {
		const { type } = setup();
		const control = screen.getByLabelText("env");
		type('{"A":"1",');
		expect(screen.getByLabelText("env")).toBe(control);
	});

	it("sends a nested removal as a path, leaving the sibling keys", async () => {
		const { onPreview, type, click } = setup();
		type('{"A":"1"}');
		click("Preview changes");
		await waitFor(() =>
			expect(onPreview).toHaveBeenCalledWith(
				{
					settingsPatch: { env: { A: "1" } },
					settingsRemovePaths: [["env", "B"]],
				},
				false,
			),
		);
	});

	it("carries form edits over to Raw", async () => {
		const { onPreview, type, click } = setup();
		type('{"A":"9","B":"2"}');
		click("Switch to raw");
		await waitFor(() =>
			expect(onPreview).toHaveBeenCalledWith(
				{ settingsPatch: { env: { A: "9", B: "2" } } },
				true,
			),
		);
	});

	it("asks before dropping a form it cannot carry over", async () => {
		const { onPreview, type, click } = setup();
		type("{broken");
		click("Switch to raw");
		expect(
			await screen.findByText("Discard unsaved changes?"),
		).toBeInTheDocument();
		expect(onPreview).not.toHaveBeenCalled();
		click("Discard");
		expect(onPreview).toHaveBeenCalledWith({}, true);
	});
});
