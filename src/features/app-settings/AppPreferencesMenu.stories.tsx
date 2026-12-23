import type { Meta, StoryObj } from "@storybook/react-vite";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { type ReactNode, useEffect } from "react";
import { expect, userEvent, within } from "storybook/test";
import { ThemeProvider } from "@/components/shell/ThemeProvider";
import { EnvironmentSwitcher } from "@/features/environments";
import {
	type AppPreferences,
	appPreferencesQueryKey,
} from "@/lib/ipc/preferences";
import { AppPreferencesMenu } from "./AppPreferencesMenu";

// The shared preview forces `dark` on <html>; this wrapper opts one story
// back into light theme and restores the class on unmount.
function LightTheme({ children }: { children: ReactNode }) {
	useEffect(() => {
		const root = document.documentElement;
		const hadDark = root.classList.contains("dark");
		root.classList.remove("dark");
		return () => {
			if (hadDark) root.classList.add("dark");
		};
	}, []);
	return <>{children}</>;
}

function createStoryQueryClient(preferences: AppPreferences) {
	const queryClient = new QueryClient({
		defaultOptions: {
			queries: {
				retry: false,
				staleTime: Number.POSITIVE_INFINITY,
			},
		},
	});
	queryClient.setQueryData(appPreferencesQueryKey, preferences);
	return queryClient;
}

const meta: Meta<typeof AppPreferencesMenu> = {
	title: "Components/AppPreferencesMenu",
	component: AppPreferencesMenu,
};

export default meta;
type Story = StoryObj<typeof AppPreferencesMenu>;

export const Desktop: Story = {
	render: () => (
		<ThemeProvider defaultTheme="dark" storageKey="storybook-prefs-desktop">
			<QueryClientProvider
				client={createStoryQueryClient({
					minimizeToTray: true,
					trayShortcut: "Ctrl+Shift+A",
					launchOnStartup: true,
					quotaRefreshIntervalMins: 3,
				})}
			>
				<div className="flex justify-end p-8">
					<AppPreferencesMenu
						showTrayOption
						environments={<EnvironmentSwitcher>{null}</EnvironmentSwitcher>}
					/>
				</div>
			</QueryClientProvider>
		</ThemeProvider>
	),
	play: async ({ canvasElement }) => {
		const canvas = within(canvasElement.ownerDocument.body);
		// Locale-agnostic: the settings trigger is the only button rendered.
		const trigger = canvas.getByRole("button");
		await expect(trigger).toBeVisible();
		await userEvent.click(trigger);
		const dialog = await canvas.findByRole("dialog");
		await expect(dialog).toBeInTheDocument();
		await expect(dialog).toHaveAttribute("data-state", "open");
	},
};

export const BrowserPreview: Story = {
	render: () => (
		<ThemeProvider defaultTheme="light" storageKey="storybook-prefs-web">
			<QueryClientProvider
				client={createStoryQueryClient({
					minimizeToTray: false,
					trayShortcut: null,
					launchOnStartup: true,
					quotaRefreshIntervalMins: 3,
				})}
			>
				<div className="flex justify-end p-8">
					<AppPreferencesMenu
						showTrayOption={false}
						environments={<EnvironmentSwitcher>{null}</EnvironmentSwitcher>}
					/>
				</div>
			</QueryClientProvider>
		</ThemeProvider>
	),
};

export const DesktopLight: Story = {
	decorators: [
		(Story) => (
			<LightTheme>
				<Story />
			</LightTheme>
		),
	],
	render: () => (
		<ThemeProvider defaultTheme="light" storageKey="storybook-prefs-light">
			<QueryClientProvider
				client={createStoryQueryClient({
					minimizeToTray: true,
					trayShortcut: "Ctrl+Shift+A",
					launchOnStartup: true,
					quotaRefreshIntervalMins: 3,
				})}
			>
				<div className="flex justify-end p-8">
					<AppPreferencesMenu
						showTrayOption
						environments={<EnvironmentSwitcher>{null}</EnvironmentSwitcher>}
					/>
				</div>
			</QueryClientProvider>
		</ThemeProvider>
	),
	play: async ({ canvasElement }) => {
		const canvas = within(canvasElement.ownerDocument.body);
		await expect(document.documentElement.classList.contains("dark")).toBe(
			false,
		);
		await expect(canvas.getByRole("button")).toBeVisible();
	},
};
