import type { Meta, StoryObj } from "@storybook/react-vite";
import { useState } from "react";
import { Button } from "@/components/ui/button";
import { ConfirmDialog, type ConfirmDialogProps } from "./ConfirmDialog";

function ConfirmDialogPreview(args: ConfirmDialogProps) {
	const [open, setOpen] = useState(args.open);

	return (
		<div>
			<Button
				variant={args.variant === "destructive" ? "destructive" : "outline"}
				size="sm"
				onClick={() => setOpen(true)}
			>
				Open dialog
			</Button>
			<ConfirmDialog
				{...args}
				open={open}
				onOpenChange={setOpen}
				onConfirm={() => setOpen(false)}
			/>
		</div>
	);
}

const meta: Meta<typeof ConfirmDialog> = {
	title: "Patterns/ConfirmDialog",
	component: ConfirmDialog,
	render: (args) => <ConfirmDialogPreview {...args} />,
};

export default meta;
type Story = StoryObj<typeof ConfirmDialog>;

export const Default: Story = {
	args: {
		open: true,
		title: "Apply shared configuration?",
		description:
			"This writes the updated MCP server entries to the selected local agents.",
		confirmLabel: "Apply changes",
		cancelLabel: "Cancel",
		variant: "default",
		pending: false,
		onOpenChange: () => {},
		onConfirm: () => {},
	},
};

export const Destructive: Story = {
	args: {
		open: true,
		title: "Remove project configuration?",
		description:
			"This disconnects the workspace from the shared library and cannot be undone.",
		confirmLabel: "Remove project",
		cancelLabel: "Cancel",
		variant: "destructive",
		pending: false,
		onOpenChange: () => {},
		onConfirm: () => {},
	},
};
