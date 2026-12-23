import type { Meta, StoryObj } from "@storybook/react-vite";
import { fn } from "storybook/test";
import { TrayFallback } from "./TrayFallback";

const meta: Meta<typeof TrayFallback> = {
	title: "Components/Shell/TrayFallback",
	component: TrayFallback,
	args: {
		onRetry: fn(),
	},
};

export default meta;
type Story = StoryObj<typeof TrayFallback>;

export const Default: Story = {};
