import type { Meta, StoryObj } from "@storybook/react-vite";
import { RemoteInventoryPanel } from "./RemoteInventoryPanel";

const meta: Meta<typeof RemoteInventoryPanel> = {
	title: "Features/Remote inventory",
	component: RemoteInventoryPanel,
	args: {
		selected: {
			id: "example",
			name: "Work server",
			connection: { mode: "alias", alias: "work" },
		},
		inventory: {
			host: "server.example",
			user: "developer",
			port: 22,
			claude: true,
			codex: false,
		},
		loading: false,
		error: "",
		formOpen: false,
		onRefresh: () => {},
		onEdit: () => {},
		onRemove: () => {},
	},
};
export default meta;
export const Connected: StoryObj<typeof RemoteInventoryPanel> = {};
