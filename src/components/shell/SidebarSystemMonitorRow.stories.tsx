import type { Meta, StoryObj } from "@storybook/react-vite";
import { TooltipProvider } from "@/components/ui/tooltip";
import { SidebarSystemMonitorRow } from "./SidebarSystemMonitorRow";

const meta: Meta<typeof SidebarSystemMonitorRow> = {
	title: "Components/SidebarSystemMonitorRow",
	component: SidebarSystemMonitorRow,
	decorators: [
		(Story) => (
			<TooltipProvider>
				<div className="w-54 rounded-md border border-border bg-sidebar p-2">
					<Story />
				</div>
			</TooltipProvider>
		),
	],
};

export default meta;
type Story = StoryObj<typeof SidebarSystemMonitorRow>;

export const PercentageMetric: Story = {
	args: {
		metric: "cpu",
		percent: 42.5,
		valueText: "42.5%",
		tooltipLines: ["16 cores", "Load: 1.42, 1.18, 0.96"],
	},
};

export const ThroughputMetric: Story = {
	args: {
		metric: "network",
		percent: null,
		valueText: "↓1.2 MB/s ↑340 KB/s",
		tooltipLines: ["Down: 1.2 MB/s", "Up: 340 KB/s"],
	},
};

export const CompactPercentageMetric: Story = {
	args: {
		metric: "cpu",
		percent: 42.5,
		valueText: "42.5%",
		compact: true,
		tooltipLines: ["16 cores", "Load: 1.42, 1.18, 0.96"],
	},
};

export const CompactIconOnlyMetric: Story = {
	args: {
		metric: "power",
		percent: null,
		valueText: "46.2 W",
		compact: true,
		tooltipLines: ["Sensors: amdgpu (28.4 W), BAT0 (17.8 W)"],
	},
};

export const UnavailableMetric: Story = {
	args: {
		metric: "gpu",
		percent: null,
		valueText: "—",
		unavailable: true,
		tooltipLines: ["Unavailable"],
	},
};
