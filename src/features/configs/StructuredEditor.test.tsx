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

describe("StructuredEditor", () => {
	it("switching to Raw is never blocked by unsupported values", async () => {
		const onPreview = vi.fn().mockResolvedValue(undefined);
		render(
			<StructuredEditor
				// env.PORT is a number: outside the structured model.
				content='{"mcpServers":{"sample":{"command":"run","env":{"PORT":3000}}}}'
				format="json"
				category="mcps"
				busy={false}
				onPreview={onPreview}
				onChange={() => {}}
			/>,
		);
		expect(
			screen.getByRole("button", { name: "Preview changes" }),
		).toBeDisabled();
		fireEvent.click(screen.getByRole("button", { name: "Switch to Raw" }));
		await waitFor(() => expect(onPreview).toHaveBeenCalledWith({}, true));
	});

	it("removed settings are sent via settingsRemove, not a null sentinel", async () => {
		const onPreview = vi.fn().mockResolvedValue(undefined);
		render(
			<StructuredEditor
				content='{"keep":1,"drop":2}'
				format="json"
				category="settings"
				busy={false}
				onPreview={onPreview}
				onChange={() => {}}
			/>,
		);
		const removeDrop = screen.getAllByRole("button", {
			name: "Remove setting",
		})[1];
		if (!removeDrop) throw new Error("expected a Remove setting button");
		fireEvent.click(removeDrop);
		fireEvent.click(screen.getByRole("button", { name: "Preview changes" }));
		await waitFor(() => expect(onPreview).toHaveBeenCalled());
		const [patch, toRaw] = onPreview.mock.calls[0] as [
			{ settingsPatch?: Record<string, unknown>; settingsRemove?: string[] },
			boolean,
		];
		expect(toRaw).toBe(false);
		expect(patch.settingsRemove).toEqual(["drop"]);
		expect(patch.settingsPatch).toEqual({});
	});

	it("removes a setting named like an Object.prototype member", async () => {
		const onPreview = vi.fn().mockResolvedValue(undefined);
		render(
			<StructuredEditor
				content='{"keep":1,"constructor":2}'
				format="json"
				category="settings"
				busy={false}
				onPreview={onPreview}
				onChange={() => {}}
			/>,
		);
		const removeButton = screen.getAllByRole("button", {
			name: "Remove setting",
		})[1];
		if (!removeButton) throw new Error("expected a Remove setting button");
		fireEvent.click(removeButton);
		fireEvent.click(screen.getByRole("button", { name: "Preview changes" }));
		await waitFor(() => expect(onPreview).toHaveBeenCalled());
		const [patch] = onPreview.mock.calls[0] as [
			{ settingsRemove?: string[] },
			boolean,
		];
		expect(patch.settingsRemove).toEqual(["constructor"]);
	});
});
