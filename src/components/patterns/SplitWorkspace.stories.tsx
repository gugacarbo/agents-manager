import type { Meta, StoryObj } from "@storybook/react-vite";
import { Badge } from "@/components/ui/badge";
import { SplitWorkspace } from "./SplitWorkspace";

const meta: Meta<typeof SplitWorkspace> = {
	title: "Patterns/SplitWorkspace",
	component: SplitWorkspace,
};

export default meta;
type Story = StoryObj<typeof SplitWorkspace>;

export const Default: Story = {
	args: {
		className: "h-80",
		primary: (
			<div className="flex h-full flex-col">
				<div className="border-b border-border px-4 py-3 text-xs font-medium text-muted-foreground">
					Configuration files
				</div>
				<ul className="divide-y divide-border text-sm">
					<li className="flex items-center justify-between bg-muted/50 px-4 py-3">
						<span className="font-medium text-foreground">CLAUDE.md</span>
						<Badge variant="muted">Active</Badge>
					</li>
					<li className="flex items-center justify-between px-4 py-3">
						<span className="text-foreground">settings.json</span>
						<span className="text-xs text-muted-foreground">Global</span>
					</li>
					<li className="flex items-center justify-between px-4 py-3">
						<span className="text-foreground">mcp.json</span>
						<span className="text-xs text-muted-foreground">3 servers</span>
					</li>
				</ul>
			</div>
		),
		secondary: (
			<div className="flex h-full flex-col">
				<div className="flex items-center justify-between border-b border-border px-4 py-3">
					<span className="text-sm font-medium text-foreground">CLAUDE.md</span>
					<span className="text-xs text-muted-foreground">Global scope</span>
				</div>
				<div className="p-4 text-sm text-muted-foreground">
					Follow repository conventions, keep changes scoped, and run validation
					checks before committing.
				</div>
			</div>
		),
	},
};
