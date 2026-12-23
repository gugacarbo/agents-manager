import { beforeEach, describe, expect, it, vi } from "vitest";

const { files, agent, projectList } = vi.hoisted(() => ({
	projectList: [] as unknown[],
	files: { current: {} as Record<string, string> },
	agent: {
		kind: "claude-code",
		name: "Claude Code",
		detection: { status: "detected" },
	},
}));

vi.mock("@/lib/ipc/agents", () => ({
	isTauriRuntime: () => true,
	listAgents: async () => [agent],
}));

vi.mock("@/lib/ipc/projects", () => ({
	projects: { list: async () => projectList },
}));

vi.mock("@/lib/ipc/configs", () => ({
	configs: {
		listForScope: async (projectId?: string) => [
			...(projectId
				? ["settings.json", "settings.local.json"].map((name) => ({
						agent: "claude-code",
						category: "settings",
						label: name,
						path: `/work/.claude/${name}`,
						format: "json",
						exists: false,
					}))
				: []),
			{
				agent: "claude-code",
				category: "mcps",
				label: "Claude",
				path: "/home/user/.claude.json",
				format: "json",
				exists: true,
			},
			{
				agent: "claude-code",
				category: "settings",
				label: "Settings",
				path: "/home/user/.claude/settings.json",
				format: "json",
				exists: true,
			},
		],
		read: async (path: string) => ({
			content: files.current[path] ?? "",
			sha256: "sha",
		}),
		message: (error: unknown) =>
			error instanceof Error ? error.message : String(error),
	},
}));

import { loadMcpSnapshot } from "./mcp-data";

const mcpFile = "/home/user/.claude.json";
const settingsFile = "/home/user/.claude/settings.json";
const mcpContent = JSON.stringify({
	mcpServers: { demo: { command: "demo-server" } },
});

describe("loadMcpSnapshot deny list", () => {
	beforeEach(() => {
		files.current = { [mcpFile]: mcpContent };
		projectList.length = 0;
	});

	it("marks a server denied in settings.json as disabled", async () => {
		files.current[settingsFile] = JSON.stringify({
			deniedMcpServers: [{ serverName: "demo" }],
		});
		const snapshot = await loadMcpSnapshot();
		const [destination] = snapshot.destinations;
		expect(destination?.error).toBe("");
		expect(destination?.servers[0]?.enabled).toBe(false);
	});

	it("surfaces an unreadable settings.json instead of treating servers as enabled", async () => {
		files.current[settingsFile] = "{ not json";
		const snapshot = await loadMcpSnapshot();
		const [destination] = snapshot.destinations;
		expect(destination?.error).not.toBe("");
		expect(destination?.servers).toEqual([]);
	});

	it("surfaces a deny list with an unexpected shape", async () => {
		files.current[settingsFile] = JSON.stringify({
			deniedMcpServers: "demo",
		});
		const snapshot = await loadMcpSnapshot();
		const [destination] = snapshot.destinations;
		expect(destination?.error).not.toBe("");
		expect(destination?.servers).toEqual([]);
	});

	it("turns project servers off in settings.local.json and still reads the shared file", async () => {
		projectList.push({
			id: "p1",
			name: "Work",
			path: "/work",
			available: true,
		});
		files.current["/work/.claude/settings.json"] = JSON.stringify({
			deniedMcpServers: [{ serverName: "demo" }],
		});
		const { destinations } = await loadMcpSnapshot();
		const project = destinations.find((item) => item.scope === "project");
		expect(project?.denyFile?.path).toBe("/work/.claude/settings.local.json");
		expect(project?.sharedDenyFile?.path).toBe("/work/.claude/settings.json");
		expect(project?.servers[0]?.enabled).toBe(false);
		const global = destinations.find((item) => item.scope === "global");
		expect(global?.denyFile?.path).toBe(settingsFile);
		expect(global?.sharedDenyFile).toBeUndefined();
	});
});
