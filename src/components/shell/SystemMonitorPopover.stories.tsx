import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, userEvent, within } from "storybook/test";
import { ThemeProvider } from "@/components/shell/ThemeProvider";
import { SystemMonitorPopover } from "./SystemMonitorPopover";

const meta: Meta<typeof SystemMonitorPopover> = {
	title: "Components/SystemMonitorPopover",
	component: SystemMonitorPopover,
	decorators: [
		(Story) => (
			<ThemeProvider defaultTheme="dark" storageKey="storybook-sysmon-popover">
				<div className="flex justify-start p-8">
					<Story />
				</div>
			</ThemeProvider>
		),
	],
};

export default meta;
type Story = StoryObj<typeof SystemMonitorPopover>;

export const Default: Story = {};

export const Opened: Story = {
	play: async ({ canvasElement }) => {
		const canvas = within(canvasElement.ownerDocument.body);
		const trigger = canvas.getByRole("button");
		await expect(trigger).toBeVisible();
		await userEvent.click(trigger);
		const switches = await canvas.findAllByRole("switch");
		await expect(switches).toHaveLength(8);
	},
};
