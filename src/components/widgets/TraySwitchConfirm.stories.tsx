import type { Meta, StoryObj } from "@storybook/react-vite";
import { TraySwitchConfirm } from "./TraySwitchConfirm";

const meta: Meta<typeof TraySwitchConfirm> = {
	title: "Components/TraySwitchConfirm",
	component: TraySwitchConfirm,
	args: {
		label: "Claude account",
		prompt: "Switch to Claude account?",
		actionLabel: "Switch",
		isBusy: false,
		onCancel: () => undefined,
		onConfirm: () => undefined,
	},
	decorators: [
		(Story) => (
			<div className="w-72 bg-popover p-2">
				<Story />
			</div>
		),
	],
};
export default meta;

export const Default: StoryObj<typeof TraySwitchConfirm> = {};

export const Busy: StoryObj<typeof TraySwitchConfirm> = {
	args: { isBusy: true },
};
