import type { Meta, StoryObj } from "@storybook/react-vite";
import { AccountPlanBadge } from "./account-plan-badge";

const meta: Meta<typeof AccountPlanBadge> = {
	title: "Components/AccountPlanBadge",
	component: AccountPlanBadge,
	args: { plan: "pro" },
};
export default meta;
export const Active: StoryObj<typeof AccountPlanBadge> = {
	args: { active: true },
};
export const Inactive: StoryObj<typeof AccountPlanBadge> = {
	args: { active: false },
};
export const Ready: StoryObj<typeof AccountPlanBadge> = {
	args: { status: "Ready" },
};
export const Unavailable: StoryObj<typeof AccountPlanBadge> = {
	args: { status: "Unavailable" },
};
