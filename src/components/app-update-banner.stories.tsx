import type { Meta, StoryObj } from "@storybook/react-vite";
import { AppUpdateBanner } from "./app-update-banner";

const meta: Meta<typeof AppUpdateBanner> = {
	title: "Components/AppUpdateBanner",
	component: AppUpdateBanner,
	args: {
		version: "0.2.0",
		isInstalling: false,
		downloadProgress: null,
		onInstall: () => {},
		onDismiss: () => {},
	},
};

export default meta;

type Story = StoryObj<typeof AppUpdateBanner>;

export const Available: Story = {};

export const Downloading: Story = {
	args: {
		isInstalling: true,
		downloadProgress: { downloaded: 42, total: 100 },
	},
};
