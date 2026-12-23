import type { Meta, StoryObj } from "@storybook/react-vite";
import { CodeEditor } from "./CodeEditor";

const meta: Meta<typeof CodeEditor> = {
	title: "Components/CodeEditor",
	component: CodeEditor,
};

export default meta;
type Story = StoryObj<typeof CodeEditor>;

export const JsonConfig: Story = {
	args: {
		language: "json",
		value: '{\n  "mcpServers": {\n    "github": { "command": "npx" }\n  }\n}',
	},
};

export const MaskedSecret: Story = {
	args: {
		language: "json",
		value: '{"token":"example-secret"}',
		secretSpans: [{ startByte: 10, endByte: 24, kind: "token" }],
	},
};
