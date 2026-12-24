import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

afterEach(cleanup);

import { McpForm } from "./McpForm";

describe("MCP form", () => {
	it("masks env values and explains environment references", () => {
		render(
			<McpForm
				servers={[
					{
						name: "demo",
						transport: "stdio",
						command: "node",
						env: [
							{
								key: "TOKEN",
								value: "secret",
								isSecret: true,
								isEnvRef: false,
							},
						],
						enabled: true,
					},
				]}
				onChange={vi.fn()}
			/>,
		);
		const value = screen.getByLabelText("Environment value 1");
		expect(value).toHaveAttribute("type", "password");
		expect(
			screen.getByText(/environment variable reference/),
		).toBeInTheDocument();
		fireEvent.click(screen.getByRole("button", { name: "Reveal" }));
		expect(value).toHaveAttribute("type", "text");
	});

	it("honors the controlled reveal shared with the editor's main toggle", () => {
		const server = {
			name: "demo",
			transport: "stdio" as const,
			command: "node",
			env: [
				{
					key: "TOKEN",
					value: "secret",
					isSecret: true,
					isEnvRef: false,
				},
			],
			enabled: true,
		};
		const onRevealChange = vi.fn();
		const { rerender } = render(
			<McpForm
				servers={[server]}
				onChange={vi.fn()}
				reveal={false}
				onRevealChange={onRevealChange}
			/>,
		);
		const value = screen.getByLabelText("Environment value 1");
		expect(value).toHaveAttribute("type", "password");
		fireEvent.click(screen.getByRole("button", { name: "Reveal" }));
		expect(onRevealChange).toHaveBeenCalledWith(true);
		rerender(
			<McpForm
				servers={[server]}
				onChange={vi.fn()}
				reveal={true}
				onRevealChange={onRevealChange}
			/>,
		);
		expect(value).toHaveAttribute("type", "text");
	});

	it("removes servers and env variables and allows renaming", () => {
		const onChange = vi.fn();
		render(
			<McpForm
				servers={[
					{
						name: "demo",
						transport: "stdio",
						command: "node",
						env: [
							{
								key: "TOKEN",
								value: "secret",
								isSecret: true,
								isEnvRef: false,
							},
						],
						enabled: true,
					},
				]}
				onChange={onChange}
			/>,
		);
		const name = screen.getByDisplayValue("demo");
		expect(name).not.toHaveAttribute("readonly");
		fireEvent.change(name, { target: { value: "renamed" } });
		expect(onChange).toHaveBeenLastCalledWith([
			expect.objectContaining({ name: "renamed" }),
		]);
		fireEvent.click(
			screen.getByRole("button", { name: "Remove environment variable 1" }),
		);
		expect(onChange).toHaveBeenLastCalledWith([
			expect.objectContaining({ env: [] }),
		]);
		fireEvent.click(screen.getByRole("button", { name: "Remove server" }));
		expect(onChange).toHaveBeenLastCalledWith([]);
	});

	it("offers the enabled switch only where the file controls it", () => {
		const servers = [
			{
				name: "demo",
				transport: "stdio" as const,
				command: "node",
				env: [],
				enabled: true,
			},
		];
		const { rerender } = render(
			<McpForm servers={servers} agent="codex" onChange={vi.fn()} />,
		);
		expect(screen.getByRole("switch", { name: "Enabled" })).toBeChecked();
		expect(screen.queryByText(/use the MCPs screen/)).toBeNull();

		rerender(
			<McpForm servers={servers} agent="claude-code" onChange={vi.fn()} />,
		);
		expect(screen.queryByRole("switch")).toBeNull();
		expect(screen.getByText(/use the MCPs screen/)).toBeVisible();
	});

	it("hides environment variables for Codex HTTP servers", () => {
		const servers = [
			{
				name: "docs",
				transport: "http" as const,
				url: "https://example.test/mcp",
				env: [],
				enabled: true,
			},
		];
		const { rerender } = render(
			<McpForm servers={servers} agent="codex" onChange={vi.fn()} />,
		);
		expect(screen.queryByRole("button", { name: "Add variable" })).toBeNull();
		expect(
			screen.getByText(
				"Codex does not support environment variables on HTTP servers.",
			),
		).toBeVisible();

		rerender(
			<McpForm servers={servers} agent="claude-code" onChange={vi.fn()} />,
		);
		expect(
			screen.getByRole("button", { name: "Add variable" }),
		).toBeInTheDocument();
	});
});
