import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, fn, userEvent, within } from "storybook/test";
import { PreviousVersionsDialog } from "./PreviousVersionsDialog";

const meta: Meta<typeof PreviousVersionsDialog> = {
	title: "Widgets/Previous versions dialog",
	component: PreviousVersionsDialog,
	args: {
		open: true,
		onOpenChange: fn(),
		versions: [{ id: "a", createdAt: "2026-01-02T03:04:05Z" }],
		selected: "a",
		onSelect: fn(),
		diff: { current: '{"model":"new"}', previous: '{"model":"old"}' },
		language: "json",
		confirming: false,
		busy: false,
		error: "",
		onRestore: fn(),
	},
};
export default meta;
type Story = StoryObj<typeof PreviousVersionsDialog>;

export const WithSelection: Story = {
	play: async ({ args }) => {
		const dialog = within(within(document.body).getByRole("dialog"));
		await userEvent.click(
			dialog.getByRole("button", { name: /Restore|Restaurar/i }),
		);
		await expect(args.onRestore).toHaveBeenCalled();
	},
};

export const Empty: Story = {
	args: { versions: [], selected: null, diff: null },
};
