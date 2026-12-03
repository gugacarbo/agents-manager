import type { Meta, StoryObj } from "@storybook/react-vite";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { ActionToolbar } from "./ActionToolbar";
import { SectionCard } from "./SectionCard";

const meta: Meta<typeof SectionCard> = {
	title: "Patterns/SectionCard",
	component: SectionCard,
};

export default meta;
type Story = StoryObj<typeof SectionCard>;

export const Default: Story = {
	args: {
		title: "Workspace summary",
		children: (
			<p className="text-sm text-muted-foreground">
				Shared MCP servers and rules are ready to synchronize.
			</p>
		),
	},
};

export const WithToolbarAndMeta: Story = {
	args: {
		title: "MCP servers",
		meta: "4 enabled",
		actions: (
			<Button variant="outline" size="sm">
				Add server
			</Button>
		),
		toolbar: (
			<ActionToolbar
				ariaLabel="Filter MCP servers"
				start={
					<Input
						aria-label="Search servers"
						placeholder="Search servers..."
						className="max-w-xs"
					/>
				}
				end={<Badge variant="success">Healthy</Badge>}
			/>
		),
		children: (
			<p className="text-sm text-muted-foreground">
				Configured servers matching the current filter appear here.
			</p>
		),
	},
};

export const FlushContent: Story = {
	args: {
		title: "Recent sync activity",
		meta: "2 entries",
		flush: true,
		children: (
			<ul className="divide-y divide-border border-t border-border text-sm">
				<li className="flex items-center justify-between px-4 py-3 sm:px-6">
					<span className="font-medium text-foreground">Claude Code</span>
					<span className="text-xs text-muted-foreground">Synced 2m ago</span>
				</li>
				<li className="flex items-center justify-between px-4 py-3 sm:px-6">
					<span className="font-medium text-foreground">Codex</span>
					<span className="text-xs text-muted-foreground">Synced 14m ago</span>
				</li>
			</ul>
		),
	},
};
