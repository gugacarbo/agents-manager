import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { PlatonAccountDialog } from "./PlatonAccountDialog";

afterEach(() => {
	cleanup();
	localStorage.clear();
});

describe("PlatonAccountDialog", () => {
	it("defaults to the environment variable and submits the name only", async () => {
		const onSubmit = vi.fn().mockResolvedValue(true);
		render(
			<PlatonAccountDialog
				open
				onOpenChange={vi.fn()}
				onSubmit={onSubmit}
				isPending={false}
				errorMessage={null}
			/>,
		);
		expect(screen.getByLabelText("Environment variable")).toHaveValue(
			"PLATON_LLM_KEY",
		);
		fireEvent.click(screen.getByRole("button", { name: "Add account" }));
		expect(onSubmit).toHaveBeenCalledWith({
			kind: "environment",
			variableName: "PLATON_LLM_KEY",
		});
	});

	it("masks a pasted key and does not persist it in browser storage", async () => {
		const onSubmit = vi.fn().mockResolvedValue(true);
		render(
			<PlatonAccountDialog
				open
				onOpenChange={vi.fn()}
				onSubmit={onSubmit}
				isPending={false}
				errorMessage={null}
			/>,
		);
		fireEvent.click(screen.getByRole("radio", { name: "Paste an API key" }));
		const key = screen.getByLabelText("API key");
		expect(key).toHaveAttribute("type", "password");
		fireEvent.change(key, { target: { value: "secret-platon-value" } });
		fireEvent.click(screen.getByRole("button", { name: "Add account" }));
		expect(onSubmit).toHaveBeenCalledWith({
			kind: "pasted",
			credential: "secret-platon-value",
		});
		expect(localStorage.length).toBe(0);
	});
});
