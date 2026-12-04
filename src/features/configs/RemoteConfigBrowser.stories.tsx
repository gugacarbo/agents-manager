import type { Meta, StoryObj } from "@storybook/react-vite";
import { RemoteConfigBrowser } from "./RemoteConfigBrowser";

const meta: Meta<typeof RemoteConfigBrowser> = {
	title: "Features/Remote configuration browser",
	component: RemoteConfigBrowser,
	args: { environmentId: "example", claude: true, codex: true },
};
export default meta;
export const AvailableAgents: StoryObj<typeof RemoteConfigBrowser> = {};
