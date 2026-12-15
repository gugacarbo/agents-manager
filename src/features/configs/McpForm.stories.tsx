import type { Meta, StoryObj } from "@storybook/react-vite";
import { useState } from "react";
import { expect, userEvent, within } from "storybook/test";
import type { Server } from "@/lib/utils/structured";
import { McpForm } from "./McpForm";

const meta: Meta<typeof McpForm> = {
	title: "Features/MCP form",
	component: McpForm,
};
export default meta;
export const WithServer: StoryObj<typeof McpForm> = {
	render: () => <Example />,
	play: async ({ canvasElement }) => {
		const canvas = within(canvasElement);
		// Storybook renders with the pt-BR locale; accept en too for safety.
		const nameLabel = /^(Name|Nome)$/i;
		const nameInput = canvas.getByLabelText(nameLabel);
		await expect(nameInput).toHaveValue("example");
		await userEvent.clear(nameInput);
		await userEvent.type(nameInput, "renamed-server");
		await expect(nameInput).toHaveValue("renamed-server");

		const enabledSwitch = canvas.getByRole("switch");
		await expect(enabledSwitch).toHaveAttribute("aria-checked", "true");
		await userEvent.click(enabledSwitch);
		await expect(enabledSwitch).toHaveAttribute("aria-checked", "false");

		const nameInputsBefore = canvas.getAllByLabelText(nameLabel);
		const addButton = canvas.getByRole("button", {
			name: /^(Add server|Adicionar servidor)$/i,
		});
		await userEvent.click(addButton);
		await expect(canvas.getAllByLabelText(nameLabel)).toHaveLength(
			nameInputsBefore.length + 1,
		);
	},
};
function Example() {
	const [servers, setServers] = useState<Server[]>([
		{
			name: "example",
			transport: "stdio",
			command: "node",
			args: ["server.js"],
			enabled: true,
			env: [
				{
					key: "TOKEN",
					value: "synthetic-secret",
					isSecret: true,
					isEnvRef: false,
				},
			],
		},
	]);
	return <McpForm servers={servers} onChange={setServers} />;
}
