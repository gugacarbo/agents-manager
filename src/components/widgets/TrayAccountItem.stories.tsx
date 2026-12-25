import type { Meta, StoryObj } from "@storybook/react-vite";
import { fn } from "storybook/test";
import { TooltipProvider } from "@/components/ui/tooltip";
import { type TrayAccountData, TrayAccountItem } from "./TrayAccountItem";

const NOW_MS = Date.parse("2026-12-01T13:00:00Z");

const base: TrayAccountData = {
	id: "acct-story",
	label: "Gustavo",
	email: "guga@example.com",
	plan: "pro",
	active: true,
	windows: [
		{
			label: "5h session",
			used: 0,
			resetAt: null,
		},
		{
			label: "7d week",
			used: 95,
			resetAt: "2026-12-03T17:04:00Z",
			includeDateInHover: true,
		},
	],
};

const meta: Meta<typeof TrayAccountItem> = {
	title: "Components/TrayAccountItem",
	component: TrayAccountItem,
	args: {
		data: base,
		service: "claude",
		nowMs: NOW_MS,
		onSelectPrimaryTray: fn(),
	},
	decorators: [
		(Story) => (
			<TooltipProvider>
				<div className="w-72 bg-popover p-2">
					<Story />
				</div>
			</TooltipProvider>
		),
	],
};
export default meta;

export const ActiveAccount: StoryObj<typeof TrayAccountItem> = {};

export const InactiveAccount: StoryObj<typeof TrayAccountItem> = {
	args: {
		data: { ...base, id: "acct-work", label: "Work", active: false },
	},
};

export const ReadOnlyMultiWindow: StoryObj<typeof TrayAccountItem> = {
	args: {
		data: {
			id: "platon-story",
			label: "team-key",
			plan: "Plan",
			planStatus: "ready",
			stale: true,
			windows: [
				{ label: "Auto 7d", used: 99.8, resetAt: "2026-12-08T13:00:00Z" },
				{ label: "Named 7d", used: 100, resetAt: null },
			],
		},
		service: "platon",
	},
};

export const ProblemAccount: StoryObj<typeof TrayAccountItem> = {
	args: {
		data: {
			...base,
			active: false,
			planStatus: "loginRequired",
			hasProblem: true,
			problemLabel: "Signed out. Add this account again.",
			windows: [],
		},
	},
};

export const QuotaUnavailable: StoryObj<typeof TrayAccountItem> = {
	args: {
		data: { ...base, windows: [] },
	},
};
