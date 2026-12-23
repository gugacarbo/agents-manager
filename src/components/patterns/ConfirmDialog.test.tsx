import {
	cleanup,
	fireEvent,
	render,
	screen,
	waitFor,
} from "@testing-library/react";
import { useState } from "react";
import { afterEach, describe, expect, it } from "vitest";
import { Button } from "@/components/ui/button";
import { ConfirmDialog } from "./ConfirmDialog";

function Harness() {
	const [open, setOpen] = useState(false);
	return (
		<>
			<Button onClick={() => setOpen(true)}>Open dialog</Button>
			<ConfirmDialog
				open={open}
				onOpenChange={setOpen}
				title="Remove account?"
				description="Remove Work from saved accounts?"
				variant="destructive"
				onConfirm={() => setOpen(false)}
			/>
		</>
	);
}

describe("ConfirmDialog", () => {
	afterEach(() => cleanup());

	it("returns focus to the control that opened it when closed with Escape", async () => {
		render(<Harness />);
		const opener = screen.getByRole("button", { name: "Open dialog" });
		opener.focus();
		fireEvent.click(opener);
		expect(await screen.findByRole("alertdialog")).toBeVisible();

		fireEvent.keyDown(document.activeElement ?? document.body, {
			key: "Escape",
		});
		await waitFor(() =>
			expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument(),
		);
		expect(opener).toHaveFocus();
	});

	it("uses translated default button labels", async () => {
		render(
			<ConfirmDialog
				open
				onOpenChange={() => {}}
				title="Title"
				description="Body"
				onConfirm={() => {}}
			/>,
		);
		expect(await screen.findByRole("button", { name: "Cancel" })).toBeVisible();
		expect(screen.getByRole("button", { name: "Confirm" })).toBeVisible();
	});
});
