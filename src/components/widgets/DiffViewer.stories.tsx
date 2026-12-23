import type { Meta, StoryObj } from "@storybook/react-vite";
import { DiffViewer } from "./DiffViewer";

const meta: Meta<typeof DiffViewer> = {
	title: "Components/DiffViewer",
	component: DiffViewer,
};

export default meta;
type Story = StoryObj<typeof DiffViewer>;

export const ConfigDiff: Story = {
	args: {
		language: "json",
		original: '{\n  "model": "sonnet"\n}',
		modified: '{\n  "model": "sonnet",\n  "sandbox": true\n}',
	},
};
