import type { Meta, StoryObj } from "@storybook/react-vite";
import { TrayShortcutDialog } from "./tray-shortcut-dialog";

const meta: Meta<typeof TrayShortcutDialog> = {
	title: "Components/TrayShortcutDialog",
	component: TrayShortcutDialog,
};

export default meta;
type Story = StoryObj<typeof TrayShortcutDialog>;

export const Configured: Story = {
	args: {
		open: true,
		currentShortcut: "Ctrl+Shift+A",
		isPending: false,
		onOpenChange: () => {},
		onSave: () => {},
	},
};

export const Unset: Story = {
	args: {
		open: true,
		currentShortcut: null,
		isPending: false,
		onOpenChange: () => {},
		onSave: () => {},
	},
};
