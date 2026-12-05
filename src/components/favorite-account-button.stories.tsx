import type { Meta, StoryObj } from "@storybook/react-vite";
import { FavoriteAccountButton } from "./favorite-account-button";

const meta: Meta<typeof FavoriteAccountButton> = {
	title: "Components/FavoriteAccountButton",
	component: FavoriteAccountButton,
	args: { id: "example:account", name: "Example account" },
};
export default meta;
type Story = StoryObj<typeof FavoriteAccountButton>;
export const Default: Story = {};
