import type { Meta, StoryObj } from "@storybook/react-vite";
import { FolderGit2 } from "lucide-react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { ListRow } from "./ListRow";
import { SectionCard } from "./SectionCard";

const meta: Meta<typeof ListRow> = {
	title: "Patterns/ListRow",
	component: ListRow,
	decorators: [
		(Story) => (
			<SectionCard title="Registered workspaces" flush>
				<div className="divide-y divide-border border-t border-border">
					<Story />
				</div>
			</SectionCard>
		),
	],
};

export default meta;
type Story = StoryObj<typeof ListRow>;

export const Default: Story = {
	args: {
		title: "agents-manager",
		description: "/home/developer/workspaces/agents-manager",
	},
};

export const WithMetaAndActions: Story = {
	args: {
		leading: (
			<div className="flex size-8 items-center justify-center rounded-md bg-muted text-muted-foreground">
				<FolderGit2 className="size-4" aria-hidden="true" />
			</div>
		),
		title: "platform-toolkit-monorepo",
		description:
			"/home/developer/workspaces/organization/long-nested-directory/platform-toolkit-monorepo",
		meta: <Badge variant="success">Synced</Badge>,
		actions: (
			<>
				<Button variant="outline" size="sm">
					Inspect
				</Button>
				<Button variant="ghost" size="sm">
					Remove
				</Button>
			</>
		),
	},
};
