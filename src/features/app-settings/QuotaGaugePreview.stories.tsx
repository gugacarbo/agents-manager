import type { Meta, StoryObj } from "@storybook/react-vite";
import { useEffect } from "react";
import "@/lib/i18n/i18n";
import { QuotaGaugePreview } from "./QuotaGaugePreview";

const meta: Meta<typeof QuotaGaugePreview> = {
	title: "Features/QuotaGaugePreview",
	component: QuotaGaugePreview,
	decorators: [
		(Story) => (
			<div className="max-w-2xl rounded-lg border border-border bg-card p-4 text-foreground">
				<Story />
			</div>
		),
	],
};
export default meta;

export const Default: StoryObj<typeof QuotaGaugePreview> = {
	decorators: [
		(Story) => {
			useEffect(() => {
				localStorage.removeItem("agents-manager-quota-gauge-colors");
			}, []);
			return <Story />;
		},
	],
};

export const CustomCodex: StoryObj<typeof QuotaGaugePreview> = {
	decorators: [
		(Story) => {
			useEffect(() => {
				localStorage.setItem(
					"agents-manager-quota-gauge-colors",
					JSON.stringify({
						codex: {
							normal: "#f5c211",
							warning: "#f97316",
							critical: "#ef4444",
							offline: "#eac17b",
						},
					}),
				);
			}, []);
			return <Story />;
		},
	],
};
