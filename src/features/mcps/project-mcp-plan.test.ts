import { describe, expect, it } from "vitest";
import type { Server } from "@/lib/utils/structured";
import type { McpDestination } from "./mcp-data";
import { planProjectMcpToggle } from "./project-mcp-plan";

const source: Server = {
	name: "docs",
	transport: "stdio",
	command: "node",
	args: [],
	env: [],
	enabled: true,
};

function destination(
	agent: McpDestination["agent"],
	servers: Server[],
): McpDestination {
	return {
		id: agent,
		agent,
		agentName: agent,
		scope: "project",
		projectId: "p1",
		path: "/" + agent,
		format: "json",
		exists: true,
		content: "",
		sha256: "",
		servers,
		unsupported: [],
		error: "",
	};
}

describe("project-wide MCP activation", () => {
	it("adds missing definitions and preserves each agent's existing command", () => {
		const custom = { ...source, command: "custom", enabled: false };
		const plan = planProjectMcpToggle(
			[
				destination("codex", [custom]),
				destination("antigravity", []),
				destination("claude-code", [source]),
			],
			source,
			true,
		);
		expect(plan).toHaveLength(2);
		expect(plan[0]?.servers[0]).toEqual({ ...custom, enabled: true });
		expect(plan[1]?.servers[0]).toEqual(source);
	});

	it("marks non-native disabling as removal and leaves inactive entries alone", () => {
		const plan = planProjectMcpToggle(
			[
				destination("claude-code", [source]),
				destination("codex", [source]),
				destination("antigravity", [{ ...source, enabled: false }]),
			],
			source,
			false,
		);
		expect(plan).toHaveLength(2);
		expect(plan[0]?.remove).toBe(true);
		expect(plan[0]?.servers).toEqual([]);
		expect(plan[1]?.servers[0]?.enabled).toBe(false);
	});
});
