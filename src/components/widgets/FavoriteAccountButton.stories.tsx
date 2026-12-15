import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, userEvent, within } from "storybook/test";
import { FavoriteAccountButton } from "./FavoriteAccountButton";

const meta: Meta<typeof FavoriteAccountButton> = {
	title: "Components/FavoriteAccountButton",
	component: FavoriteAccountButton,
	args: { id: "example:account", name: "Example account" },
};
export default meta;
type Story = StoryObj<typeof FavoriteAccountButton>;
export const Default: Story = {
	play: async ({ canvasElement }) => {
		const canvas = within(canvasElement);
		const button = canvas.getByRole("button");
		const initialPressed = button.getAttribute("aria-pressed");
		await expect(button).toBeVisible();
		await userEvent.click(button);
		await expect(button).toHaveAttribute(
			"aria-pressed",
			initialPressed === "true" ? "false" : "true",
		);
		const stored = JSON.parse(
			window.localStorage.getItem("coding-plans-favorite-accounts") ?? "[]",
		) as string[];
		if (initialPressed === "true") {
			await expect(stored).not.toContain("example:account");
		} else {
			await expect(stored).toContain("example:account");
		}
		// Restore the initial state so other stories/tests are unaffected.
		await userEvent.click(button);
		await expect(button).toHaveAttribute("aria-pressed", initialPressed);
	},
};
