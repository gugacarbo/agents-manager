import type { Meta, StoryObj } from "@storybook/react-vite";
import { AgentCard } from "./AgentCard";

const meta: Meta<typeof AgentCard> = {
	title: "Components/AgentCard",
	component: AgentCard,
};

export default meta;
type Story = StoryObj<typeof AgentCard>;

export const Detected: Story = {
	args: {
		agent: {
			kind: "claude-code",
			name: "Claude Code",
			detection: { status: "detected", path: "/home/dev/.claude" },
		},
	},
};

export const NotDetected: Story = {
	args: {
		agent: {
			kind: "codex",
			name: "Codex",
			detection: { status: "missing" },
		},
	},
};

export const Unavailable: Story = {
	args: {
		agent: {
			kind: "antigravity",
			name: "Antigravity",
			detection: {
				status: "unavailable",
				reason: "/home/dev/.gemini/config/config.json is not a file",
			},
		},
	},
};
