import type { Meta, StoryObj } from "@storybook/react-vite";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { expect, fn, userEvent, within } from "storybook/test";
import { PreviousVersions } from "./PreviousVersions";

const meta: Meta<typeof PreviousVersions> = {
	title: "Widgets/Previous versions",
	component: PreviousVersions,
	decorators: [
		(Story) => (
			<QueryClientProvider client={new QueryClient()}>
				<Story />
			</QueryClientProvider>
		),
	],
	args: {
		queryKey: ["previous-versions-story"],
		list: async () => [{ id: "a", createdAt: "2026-01-02T03:04:05Z" }],
		read: async () => ({ content: "# Older", secretSpans: [] }),
		restore: fn(async () => {}),
		current: { content: "# Current", secretSpans: [] },
		language: "markdown",
		onRestored: async () => {},
		onSettled: fn(),
		errorMessage: String,
	},
};
export default meta;
type Story = StoryObj<typeof PreviousVersions>;

export const Closed: Story = {
	play: async ({ canvasElement }) => {
		await userEvent.click(within(canvasElement).getByRole("button"));
		await expect(
			await within(document.body).findByRole("dialog"),
		).toBeVisible();
	},
};
