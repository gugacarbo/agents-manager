import type { Meta, StoryObj } from "@storybook/react-vite";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { RemoteConfigBrowser } from "./RemoteConfigBrowser";

const queryClient = new QueryClient({
	defaultOptions: { queries: { retry: false } },
});

const meta: Meta<typeof RemoteConfigBrowser> = {
	title: "Features/Remote configuration browser",
	component: RemoteConfigBrowser,
	args: { environmentId: "example", claude: true, codex: true },
	decorators: [
		(Story) => (
			<QueryClientProvider client={queryClient}>
				<Story />
			</QueryClientProvider>
		),
	],
};
export default meta;
export const AvailableAgents: StoryObj<typeof RemoteConfigBrowser> = {};
