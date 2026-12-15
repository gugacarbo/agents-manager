import type { Meta, StoryObj } from "@storybook/react-vite";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { ActionToolbar } from "./ActionToolbar";
import { PageShell } from "./PageShell";
import { SectionCard } from "./SectionCard";

const meta: Meta<typeof PageShell> = {
	title: "Patterns/PageShell",
	component: PageShell,
};

export default meta;
type Story = StoryObj<typeof PageShell>;

export const Default: Story = {
	args: {
		title: "Local agents",
		description: "Inspect configuration folders for supported coding agents.",
		actions: <Button size="sm">Refresh</Button>,
		children: (
			<SectionCard title="Detected environments" meta="3 agents">
				<p className="text-sm text-muted-foreground">
					All supported local agents were discovered and indexed.
				</p>
			</SectionCard>
		),
	},
};

export const WithToolbar: Story = {
	args: {
		title: "Shared skills",
		description: "Manage reusable skills synchronized across local agents.",
		actions: <Button size="sm">New skill</Button>,
		toolbar: (
			<ActionToolbar
				ariaLabel="Filter shared skills"
				surface="card"
				start={
					<Input
						aria-label="Search skills"
						placeholder="Search skills..."
						className="max-w-xs"
					/>
				}
				end={
					<Button variant="outline" size="sm">
						Reset filters
					</Button>
				}
			/>
		),
		children: (
			<SectionCard title="Catalog" meta="12 skills">
				<p className="text-sm text-muted-foreground">
					Filtered skill entries render below the toolbar.
				</p>
			</SectionCard>
		),
	},
};

export const Compact: Story = {
	args: {
		title: "System monitor",
		compact: true,
		actions: <Button size="sm">Refresh</Button>,
		children: (
			<SectionCard title="CPU usage" meta="CPU: 42%">
				<p className="text-sm text-muted-foreground">
					Title-only header: no subtitle, no divider, tighter rhythm.
				</p>
			</SectionCard>
		),
	},
};

export const Narrow: Story = {
	args: {
		title: "Application settings",
		description: "Configure local preferences and default sync behavior.",
		width: "narrow",
		children: (
			<SectionCard title="General">
				<p className="text-sm text-muted-foreground">
					Constrained to a readable measure for settings and form-driven views.
				</p>
			</SectionCard>
		),
	},
};
