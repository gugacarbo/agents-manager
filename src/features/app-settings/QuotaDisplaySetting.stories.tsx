import type { Meta, StoryObj } from "@storybook/react-vite";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { useEffect } from "react";
import { QuotaDisplaySetting } from "./QuotaDisplaySetting";

const queryClient = new QueryClient();

const meta: Meta<typeof QuotaDisplaySetting> = {
	title: "Features/QuotaDisplaySetting",
	component: QuotaDisplaySetting,
	decorators: [
		(Story) => (
			<QueryClientProvider client={queryClient}>
				<div className="max-w-xl bg-background p-4 text-foreground">
					<Story />
				</div>
			</QueryClientProvider>
		),
	],
};
export default meta;

export const Default: StoryObj<typeof QuotaDisplaySetting> = {
	decorators: [
		(Story) => {
			useEffect(() => {
				document.documentElement.classList.remove("dark");
				localStorage.removeItem("agents-manager-quota-refresh-interval");
			}, []);
			return <Story />;
		},
	],
};

export const InvalidMinutes: StoryObj<typeof QuotaDisplaySetting> = {
	decorators: [
		(Story) => {
			useEffect(() => {
				document.documentElement.classList.remove("dark");
				localStorage.setItem("agents-manager-quota-refresh-interval", "3");
				const timer = setTimeout(() => {
					const input = document.querySelector<HTMLInputElement>(
						'input[inputmode="numeric"]',
					);
					if (!input) return;
					input.focus();
					input.select();
					document.execCommand("insertText", false, "0");
					input.dispatchEvent(new Event("input", { bubbles: true }));
					input.blur();
				}, 300);
				return () => clearTimeout(timer);
			}, []);
			return <Story />;
		},
	],
};
