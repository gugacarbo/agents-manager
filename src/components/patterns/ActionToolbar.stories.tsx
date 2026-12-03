import type { Meta, StoryObj } from "@storybook/react-vite";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { ActionToolbar } from "./ActionToolbar";

const meta: Meta<typeof ActionToolbar> = {
	title: "Patterns/ActionToolbar",
	component: ActionToolbar,
};

export default meta;
type Story = StoryObj<typeof ActionToolbar>;

export const Plain: Story = {
	args: {
		ariaLabel: "Filter items",
		start: (
			<>
				<Input
					aria-label="Search entries"
					placeholder="Search entries..."
					className="max-w-xs"
				/>
				<Badge variant="muted">14 total</Badge>
			</>
		),
		end: (
			<>
				<Button variant="outline" size="sm">
					Refresh
				</Button>
				<Button size="sm">Add item</Button>
			</>
		),
	},
};

export const CardSurface: Story = {
	args: {
		ariaLabel: "Sync controls",
		surface: "card",
		start: (
			<>
				<Input
					aria-label="Filter targets"
					placeholder="Filter targets..."
					className="max-w-xs"
				/>
				<Badge variant="success">In sync</Badge>
			</>
		),
		end: (
			<Button variant="outline" size="sm">
				Preview diff
			</Button>
		),
	},
};
