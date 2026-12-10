import type { Meta, StoryObj } from "@storybook/react-vite";
import { TrayQuotaWindows } from "./TrayQuotaWindows";

const meta: Meta<typeof TrayQuotaWindows> = {
	title: "Components/TrayQuotaWindows",
	component: TrayQuotaWindows,
	args: {
		windows: [
			{ label: "5h", used: 0, resetAt: null },
			{
				label: "7d",
				hoverLabel: "week",
				used: 95,
				resetAt: "2026-12-02T16:04:00Z",
				includeDateInHover: true,
			},
		],
		nowMs: Date.parse("2026-12-01T13:00:00Z"),
		preference: "service",
		service: "claude",
		hasProblem: false,
	},
	decorators: [
		(Story) => (
			<div className="group w-72 bg-popover p-2" data-hovered="true">
				<Story />
			</div>
		),
	],
};
export default meta;

export const Default: StoryObj<typeof TrayQuotaWindows> = {};

export const Unavailable: StoryObj<typeof TrayQuotaWindows> = {
	args: {
		windows: [{ label: "7d", used: null, resetAt: null }],
	},
};
