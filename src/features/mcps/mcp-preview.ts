import { parseStructured } from "@/lib/utils/structured";
import type { McpDestination, McpFormat, McpSnapshot } from "./mcp-data";
import type { McpLibraryServer } from "./mcp-library";

function jsonContent(value: unknown): string {
	return JSON.stringify(value, null, 2);
}

function destination(input: {
	id: string;
	agent: "claude-code" | "codex" | "antigravity";
	agentName: string;
	scope: "global" | "project";
	path: string;
	format: McpFormat;
	content: string;
	projectId?: string;
	projectName?: string;
}): McpDestination {
	const parsed =
		input.content.trim() === ""
			? { servers: [], settings: {}, unsupported: [] }
			: parseStructured(input.content, input.format, input.agent);
	return {
		...input,
		exists: true,
		content: input.content,
		sha256: `sample-${input.id}`,
		servers: parsed.servers,
		unsupported: parsed.unsupported,
		error: "",
		denyFile:
			input.agent === "claude-code"
				? {
						path:
							input.scope === "global"
								? "/home/demo/.claude/settings.json"
								: "/home/demo/projects/agents-manager/.claude/settings.json",
						content: "{}",
						sha256: `sample-settings-${input.id}`,
						denied: [],
					}
				: undefined,
	};
}

export function isDevPreviewEnabled(): boolean {
	if (typeof window === "undefined" || !import.meta.env.DEV) {
		return false;
	}
	return new URLSearchParams(window.location.search).has("preview");
}

export function previewLibrary(): McpLibraryServer[] {
	return [
		{
			itemId: "mcps--linear",
			server: {
				name: "linear",
				transport: "http",
				url: "https://mcp.linear.app/mcp",
				env: [],
				enabled: false,
			},
			raw: {},
		},
	];
}

export function buildPreviewSnapshot(): McpSnapshot {
	const tokenRef = "$".concat("{GITHUB_TOKEN}");
	const github = {
		url: "https://api.githubcopilot.com/mcp/",
		env: { GITHUB_PERSONAL_ACCESS_TOKEN: tokenRef },
		enabled: true,
	};
	const context7 = {
		command: "npx",
		args: ["-y", "@upstash/context7-mcp"],
		env: {},
		enabled: true,
	};
	const playwright = {
		command: "npx",
		args: ["@playwright/mcp@latest"],
		env: {},
		enabled: true,
	};
	const sentry = {
		url: "https://mcp.sentry.dev/sse",
		env: {},
		enabled: true,
	};
	const destinations = [
		destination({
			id: "claude-code:global:global",
			agent: "claude-code",
			agentName: "Claude Code",
			scope: "global",
			path: "/home/demo/.claude.json",
			format: "json",
			content: jsonContent({
				mcpServers: { github, context7 },
				theme: "dark",
			}),
		}),
		destination({
			id: "codex:global:global",
			agent: "codex",
			agentName: "Codex",
			scope: "global",
			path: "/home/demo/.codex/config.toml",
			format: "toml",
			content: [
				'model = "gpt-5"',
				"",
				"[mcp_servers.github]",
				'url = "https://api.githubcopilot.com/mcp/"',
				"enabled = true",
				"",
				"[mcp_servers.github.env]",
				`GITHUB_PERSONAL_ACCESS_TOKEN = "${tokenRef}"`,
				"",
				"[mcp_servers.context7]",
				'command = "npx"',
				'args = ["-y", "@upstash/context7-mcp"]',
				"enabled = true",
				"",
			].join("\n"),
		}),
		destination({
			id: "antigravity:global:global",
			agent: "antigravity",
			agentName: "Antigravity",
			scope: "global",
			path: "/home/demo/.gemini/config/mcp_config.json",
			format: "json",
			content: jsonContent({
				mcpServers: { playwright, sentry },
			}),
		}),
		destination({
			id: "claude-code:project:project-1",
			agent: "claude-code",
			agentName: "Claude Code",
			scope: "project",
			projectId: "project-1",
			projectName: "agents-manager",
			path: "/home/demo/projects/agents-manager/.mcp.json",
			format: "json",
			content: jsonContent({ mcpServers: { github } }),
		}),
		destination({
			id: "codex:project:project-1",
			agent: "codex",
			agentName: "Codex",
			scope: "project",
			projectId: "project-1",
			projectName: "agents-manager",
			path: "/home/demo/projects/agents-manager/.codex/config.toml",
			format: "toml",
			content: [
				"[mcp_servers.filesystem]",
				'command = "npx"',
				'args = ["-y", "@modelcontextprotocol/server-filesystem"]',
				"enabled = true",
				"",
			].join("\n"),
		}),
	];
	return {
		agents: [
			{
				kind: "claude-code",
				name: "Claude Code",
				detection: { status: "detected", path: "/home/demo/.claude" },
			},
			{
				kind: "codex",
				name: "Codex",
				detection: { status: "detected", path: "/home/demo/.codex" },
			},
			{
				kind: "antigravity",
				name: "Antigravity",
				detection: { status: "detected", path: "/home/demo/.gemini" },
			},
		],
		projects: [
			{
				id: "project-1",
				name: "agents-manager",
				rootPath: "/home/demo/projects/agents-manager",
				addedAt: "2026-01-01T00:00:00Z",
				available: true,
			},
		],
		destinations,
		preview: true,
	};
}
