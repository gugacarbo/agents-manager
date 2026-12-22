import type { Meta, StoryObj } from "@storybook/react-vite";
import type { QuotaIconPlan } from "@/lib/ipc/quota-icon-plan";
import { SidebarAccountUsage } from "./SidebarAccountUsage";

const plan: QuotaIconPlan = {
	outerPct: 42,
	outerTone: "normal",
	outerTrackTone: "neutral",
	innerPct: 68,
	innerTone: "normal",
	innerTrackTone: "neutral",
	showExclamation: false,
	offline: false,
};

const meta: Meta<typeof SidebarAccountUsage> = {
	title: "Components/SidebarAccountUsage",
	component: SidebarAccountUsage,
	decorators: [
		(Story) => (
			<div className="w-54 bg-sidebar p-4 text-foreground">
				<Story />
			</div>
		),
	],
	args: {
		name: "Personal",
		detail: "Claude",
		status: "active",
		gauge: { plan, label: "5h 42% used, 7d 68% used" },
		windows: [
			{ label: "5h", value: 42, tone: "normal" },
			{ label: "7d", value: 68, tone: "normal" },
		],
	},
};

export default meta;
type Story = StoryObj<typeof SidebarAccountUsage>;

export const Active: Story = {};

export const NearLimit: Story = {
	args: {
		name: "a-very-long-shared-workspace-name",
		status: undefined,
		gauge: {
			plan: {
				...plan,
				outerPct: 96,
				outerTone: "critical",
				innerPct: 81,
				innerTone: "warning",
			},
			label: "5h 96% used, 7d 81% used",
		},
		windows: [
			{ label: "5h", value: 96, tone: "critical" },
			{ label: "7d", value: 81, tone: "warning" },
		],
	},
};

export const Unavailable: Story = {
	args: {
		status: "problem",
		gauge: {
			plan: { ...plan, outerPct: null, innerPct: null, offline: true },
			label: "Quota unavailable",
		},
		windows: [
			{ label: "5h", value: null, tone: "normal" },
			{ label: "7d", value: null, tone: "normal" },
		],
	},
};

export const Compact: Story = { args: { compact: true } };
