import type { Meta, StoryObj } from "@storybook/react-vite";
import { ErrorBoundary } from "./ErrorBoundary";

function BrokenPanel(): null {
	throw new Error("Story render failure");
}

const meta: Meta<typeof ErrorBoundary> = {
	title: "Components/Shell/ErrorBoundary",
	component: ErrorBoundary,
	args: {
		fallback: (reset) => (
			<button type="button" onClick={reset}>
				Try again
			</button>
		),
	},
};

export default meta;
type Story = StoryObj<typeof ErrorBoundary>;

export const Healthy: Story = {
	args: {
		children: <p>Content renders normally.</p>,
	},
};

export const Failed: Story = {
	args: {
		children: <BrokenPanel />,
	},
};
