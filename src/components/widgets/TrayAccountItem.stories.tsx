import type { Meta, StoryObj } from "@storybook/react-vite";
import { fn } from "storybook/test";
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
			label: "5h",
			used: 0,
			resetAt: null,
		},
		{
			label: "7d",
			hoverLabel: "week",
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
		isHovered: false,
		isBusy: false,
		showSwitchAction: true,
		switchProps: {
			isSwitching: false,
			isConfirmingSwitch: false,
			confirmPrompt: "Close Claude Desktop and switch?",
			confirmActionLabel: "Close & switch",
			onSwitch: fn(),
			onConfirmSwitch: fn(),
			onCancelSwitch: fn(),
		},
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

export const ActiveAccount: StoryObj<typeof TrayAccountItem> = {};

export const Hovered: StoryObj<typeof TrayAccountItem> = {
	args: { isHovered: true },
};

export const ConfirmingSwitch: StoryObj<typeof TrayAccountItem> = {
	args: {
		data: { ...base, id: "acct-work", label: "Work", active: false },
		switchProps: {
			isSwitching: false,
			isConfirmingSwitch: true,
			confirmPrompt: "Close Claude Desktop and switch to Work?",
			confirmActionLabel: "Close & switch",
			onSwitch: fn(),
			onConfirmSwitch: fn(),
			onCancelSwitch: fn(),
		},
	},
};

export const ReadOnlyMultiWindow: StoryObj<typeof TrayAccountItem> = {
	args: {
		data: {
			id: "platon-story",
			label: "team-key",
			plan: "Plan",
			planStatus: "Ready",
			stale: true,
			windows: [
				{ label: "Auto 7d", used: 99.8, resetAt: "2026-12-08T13:00:00Z" },
				{ label: "Named 7d", used: 100, resetAt: null },
			],
		},
		service: "platon",
		showSwitchAction: false,
		switchProps: undefined,
	},
};

export const QuotaUnavailable: StoryObj<typeof TrayAccountItem> = {
	args: {
		data: { ...base, windows: [] },
	},
};
