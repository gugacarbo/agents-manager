import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import { McpDetail } from "./McpDetail";

afterEach(cleanup);

function detail(command: string) {
	const server = {
		name: "demo",
		transport: "stdio" as const,
		command,
		args: [],
		env: [],
		enabled: true,
	};
	const destination = {
		id: "codex:global",
		agent: "codex" as const,
		agentName: "Codex",
		scope: "global" as const,
		path: "/config.toml",
		format: "toml" as const,
		exists: true,
		content: "",
		sha256: command,
		servers: [server],
		unsupported: [],
		error: "",
	};
	const done = async () => true;
	return (
		<McpDetail
			scope="global"
			entry={{
				name: "demo",
				locations: [{ destination, server }],
				transports: ["stdio"],
				detail: command,
			}}
			names={["demo"]}
			destinations={[destination]}
			selectedDestinationId=""
			pending={false}
			onSelectDestination={() => {}}
			onSaveGlobal={done}
			onRemoveGlobal={done}
			onSaveDestination={done}
			onRemoveDestination={done}
			onSavedName={() => {}}
			onDirtyChange={() => {}}
		/>
	);
}

describe("MCP draft across refreshes", () => {
	it("follows the file while untouched and keeps an edited draft", () => {
		const { rerender } = render(detail("one"));
		rerender(detail("two"));
		const field = screen.getByDisplayValue("two");
		fireEvent.change(field, { target: { value: "mine" } });
		rerender(detail("theirs"));
		expect(screen.getByDisplayValue("mine")).toBeInTheDocument();
		fireEvent.click(screen.getByRole("button", { name: "Load from disk" }));
		expect(screen.getByDisplayValue("theirs")).toBeInTheDocument();
	});
});
