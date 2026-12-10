import type { Meta, StoryObj } from "@storybook/react-vite";
import { fn } from "storybook/test";
import { ProviderAccountCard } from "./ProviderAccountCard";

const meta: Meta<typeof ProviderAccountCard> = {
	title: "Components/ProviderAccountCard",
	component: ProviderAccountCard,
	args: {
		data: {
			title: "Gustavo",
			subtitle: "user@example.com",
			plan: "pro",
			active: true,
			quotas: <p className="text-xs text-muted-foreground">5h / 7d quotas</p>,
		},
		actions: [
			{
				id: "refresh",
				label: "Refresh",
				ariaLabel: "Refresh quota for Gustavo",
				onClick: fn(),
			},
		],
		service: "claude",
	},
	decorators: [
		(Story) => (
			<div className="mx-auto w-full max-w-3xl">
				<Story />
			</div>
		),
	],
};
export default meta;

export const Default: StoryObj<typeof ProviderAccountCard> = {};

export const OverviewAligned: StoryObj<typeof ProviderAccountCard> = {
	args: { aligned: true },
};

export const WithErrorAndFooter: StoryObj<typeof ProviderAccountCard> = {
	args: {
		data: {
			title: "user2@example.com",
			plan: "Free",
			planStatus: "Unavailable",
			stale: true,
			quotas: <p className="text-xs text-muted-foreground">30d quota</p>,
			error: "Quota has not been checked yet.",
			lastCheckedAt: "01/12/2026, 13:00:00",
		},
		service: "codex",
	},
};
