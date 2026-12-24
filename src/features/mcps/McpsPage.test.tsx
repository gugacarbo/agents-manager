import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import {
	cleanup,
	fireEvent,
	render,
	screen,
	waitFor,
} from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { ConfigEntry } from "@/lib/ipc/configs";
import type { AgentSummary } from "@/lib/ipc/schemas";
import { McpsPage } from "./McpsPage";

function nth<T>(items: T[], index: number): T {
	const item = items[index];
	if (item === undefined) throw new Error(`Missing item at index ${index}`);
	return item;
}

const mocks = vi.hoisted(() => ({
	listAgents: vi.fn(),
	listProjects: vi.fn(),
	listForScope: vi.fn(),
	read: vi.fn(),
	save: vi.fn(),
	librarySource: vi.fn(),
	libraryList: vi.fn(),
	libraryRead: vi.fn(),
	librarySave: vi.fn(),
	libraryDelete: vi.fn(),
	message: vi.fn((error: unknown) =>
		error instanceof Error ? error.message : String(error),
	),
	isExternalConflict: vi.fn((_error: unknown) => false),
	toast: { success: vi.fn(), error: vi.fn() },
}));

vi.mock("sonner", () => ({ toast: mocks.toast }));
vi.mock("@/lib/ipc/agents", () => ({
	isTauriRuntime: () => true,
	listAgents: () => mocks.listAgents(),
}));
vi.mock("@/lib/ipc/projects", () => ({
	projects: { list: () => mocks.listProjects() },
}));
vi.mock("@/lib/ipc/library", () => ({
	libraryItemsQueryKey: ["library-items"],
	library: {
		getSource: () => mocks.librarySource(),
		list: () => mocks.libraryList(),
		read: (id: string) => mocks.libraryRead(id),
		save: (request: unknown) => mocks.librarySave(request),
		delete: (id: string) => mocks.libraryDelete(id),
	},
}));
vi.mock("@/lib/ipc/configs", () => ({
	configs: {
		listForScope: (projectId: string | undefined, kind: string) =>
			mocks.listForScope(projectId, kind),
		read: (path: string, entry?: ConfigEntry) => mocks.read(path, entry),
		message: (error: unknown) => mocks.message(error),
	},
	structuredConfigs: { save: (...args: unknown[]) => mocks.save(...args) },
	isExternalConflict: (error: unknown) => mocks.isExternalConflict(error),
}));

const agents: AgentSummary[] = [
	{
		kind: "claude-code",
		name: "Claude Code",
		detection: { status: "detected", path: "/home/u/.claude" },
	},
	{
		kind: "codex",
		name: "Codex",
		detection: { status: "detected", path: "/home/u/.codex" },
	},
	{
		kind: "antigravity",
		name: "Antigravity",
		detection: { status: "missing" },
	},
];

const claudeGlobal = "/home/u/.claude.json";
const claudeSettings = "/home/u/.claude/settings.json";
const codexGlobal = "/home/u/.codex/config.toml";
const claudeProject = "/home/u/projects/agents-manager/.mcp.json";
const codexProject = "/home/u/projects/agents-manager/.codex/config.toml";

const claudeContent = JSON.stringify(
	{
		mcpServers: {
			github: { url: "https://old.example/github", enabled: true },
			context7: {
				command: "npx",
				args: ["-y", "@upstash/context7-mcp"],
				enabled: true,
			},
		},
	},
	null,
	2,
);
const codexContent = [
	'model = "gpt-5"',
	"",
	"[mcp_servers.github]",
	'url = "https://old.example/github"',
	"enabled = true",
	"",
	"[mcp_servers.sentry]",
	'url = "https://sentry.example/sse"',
	"enabled = true",
	"",
].join("\n");
const claudeProjectContent = JSON.stringify(
	{
		mcpServers: {
			github: { url: "https://old.example/github", enabled: true },
			local: { command: "node", args: ["server.js"], enabled: true },
		},
	},
	null,
	2,
);
const codexProjectContent = [
	"[mcp_servers.context7]",
	'command = "npx"',
	'args = ["-y", "@upstash/context7-mcp"]',
	"enabled = true",
	"",
].join("\n");

function entry(
	agent: ConfigEntry["agent"],
	path: string,
	format: ConfigEntry["format"],
	exists = true,
): ConfigEntry {
	return {
		agent,
		category: "mcps",
		label: "MCP servers",
		path,
		format,
		exists,
	};
}

function documents() {
	return new Map<string, { entry: ConfigEntry; content: string; sha: string }>([
		[
			claudeGlobal,
			{
				entry: entry("claude-code", claudeGlobal, "json"),
				content: claudeContent,
				sha: "sha-claude",
			},
		],
		[
			codexGlobal,
			{
				entry: entry("codex", codexGlobal, "toml"),
				content: codexContent,
				sha: "sha-codex",
			},
		],
		[
			claudeProject,
			{
				entry: entry("claude-code", claudeProject, "json"),
				content: claudeProjectContent,
				sha: "sha-claude-project",
			},
		],
		[
			codexProject,
			{
				entry: entry("codex", codexProject, "toml"),
				content: codexProjectContent,
				sha: "sha-codex-project",
			},
		],
	]);
}

function renderPage() {
	const queryClient = new QueryClient({
		defaultOptions: {
			queries: { retry: false },
			mutations: { retry: false },
		},
	});
	return render(
		<QueryClientProvider client={queryClient}>
			<McpsPage />
		</QueryClientProvider>,
	);
}

async function selectGithub() {
	fireEvent.click(await screen.findByRole("button", { name: /github/ }));
	await screen.findByRole("heading", { level: 2, name: "github" });
}

function selectTab(name: string) {
	fireEvent.mouseDown(screen.getByRole("tab", { name }), { button: 0 });
}

beforeEach(() => {
	mocks.listAgents.mockReset().mockResolvedValue(agents);
	mocks.listProjects.mockReset().mockResolvedValue([
		{
			id: "p1",
			name: "agents-manager",
			rootPath: "/home/u/projects/agents-manager",
			addedAt: "2026-01-01T00:00:00Z",
			available: true,
		},
		{
			id: "p2",
			name: "missing",
			rootPath: "/home/u/projects/missing",
			addedAt: "2026-01-01T00:00:00Z",
			available: false,
		},
	]);
	mocks.listForScope.mockImplementation(
		async (projectId: string | undefined, kind: string) => {
			if (!projectId && kind === "claude-code") {
				return [
					entry("claude-code", claudeGlobal, "json"),
					entry("claude-code", "/home/u/.claude/.claude.json", "json"),
					{
						...entry("claude-code", claudeSettings, "json"),
						category: "settings",
					},
				];
			}
			if (!projectId && kind === "codex") {
				return [entry("codex", codexGlobal, "toml")];
			}
			if (projectId === "p1" && kind === "claude-code") {
				return [entry("claude-code", claudeProject, "json")];
			}
			if (projectId === "p1" && kind === "codex") {
				return [entry("codex", codexProject, "toml")];
			}
			return [];
		},
	);
	const docs = documents();
	mocks.read.mockImplementation(
		async (path: string, entryArg?: ConfigEntry) => {
			const found = docs.get(path);
			if (!found) {
				return {
					entry: entryArg,
					content: "",
					sha256: "empty",
					secretSpans: [],
				};
			}
			return {
				entry: entryArg ?? found.entry,
				content: found.content,
				sha256: found.sha,
				secretSpans: [],
			};
		},
	);
	mocks.save.mockReset().mockResolvedValue({ sha256: "new", backupPath: null });
	mocks.librarySource.mockReset().mockResolvedValue({ kind: "local" });
	mocks.libraryList.mockReset().mockResolvedValue([]);
	mocks.libraryRead.mockReset();
	mocks.librarySave.mockReset().mockResolvedValue({});
	mocks.libraryDelete.mockReset().mockResolvedValue(null);
	mocks.message.mockClear();
	mocks.isExternalConflict.mockReset().mockReturnValue(false);
	mocks.toast.success.mockReset();
	mocks.toast.error.mockReset();
});

afterEach(() => {
	cleanup();
});

describe("McpsPage", () => {
	it("renders the shared catalog and saves a server to every installed agent", async () => {
		renderPage();

		await screen.findByRole("button", { name: /github/ });
		expect(screen.queryByText("Antigravity")).not.toBeInTheDocument();
		expect(mocks.listForScope).not.toHaveBeenCalledWith(
			"p2",
			expect.anything(),
		);
		expect(mocks.read).not.toHaveBeenCalledWith(
			"/home/u/.claude/.claude.json",
			expect.anything(),
		);

		await selectGithub();
		const urlInputs = screen.getAllByLabelText("URL");
		expect(urlInputs).toHaveLength(1);
		fireEvent.change(nth(urlInputs, 0), {
			target: { value: "https://new.example/github" },
		});
		fireEvent.click(screen.getByRole("button", { name: "Save" }));

		await waitFor(() => expect(mocks.save).toHaveBeenCalledTimes(2));
		const requests = mocks.save.mock.calls.map(
			(call) =>
				call[0] as {
					path: string;
					expectedSha256: string;
					mcpServers: Array<{ name: string; url?: string }>;
				},
		);
		const claudeSave = requests.find(
			(request) => request.path === claudeGlobal,
		);
		expect(claudeSave?.expectedSha256).toBe("sha-claude");
		expect(claudeSave?.mcpServers.map((server) => server.name)).toEqual([
			"github",
			"context7",
		]);
		expect(
			claudeSave?.mcpServers.find((server) => server.name === "github")?.url,
		).toBe("https://new.example/github");
		const codexSave = requests.find((request) => request.path === codexGlobal);
		expect(codexSave?.expectedSha256).toBe("sha-codex");
		expect(codexSave?.mcpServers.map((server) => server.name)).toEqual([
			"github",
			"sentry",
		]);
		expect(
			mocks.save.mock.calls.find(
				(call) => (call[0] as { path: string }).path === codexGlobal,
			)?.[1],
		).toBe(codexContent);
		await waitFor(() =>
			expect(mocks.toast.success).toHaveBeenCalledWith(
				"Saved to all installed agents.",
			),
		);
	});

	it("filters the catalog and saves or removes a server in one destination", async () => {
		renderPage();
		await screen.findByRole("button", { name: /github/ });

		const search = screen.getByRole("searchbox", {
			name: "Search MCP servers",
		});
		fireEvent.change(search, { target: { value: "sentry" } });
		await waitFor(() =>
			expect(screen.queryByRole("button", { name: /github/ })).toBeNull(),
		);
		expect(screen.getByRole("button", { name: /sentry/ })).toBeVisible();
		fireEvent.change(search, { target: { value: "" } });

		selectTab("Claude Code");
		await screen.findByRole("combobox", { name: "File" });
		expect(
			screen.queryByRole("button", { name: /sentry/ }),
		).not.toBeInTheDocument();
		await selectGithub();

		fireEvent.click(screen.getByRole("combobox", { name: "File" }));
		fireEvent.click(
			await screen.findByRole("option", {
				name: "agents-manager",
			}),
		);

		const urlInputs = screen.getAllByLabelText("URL");
		expect(urlInputs).toHaveLength(1);
		fireEvent.change(nth(urlInputs, 0), {
			target: { value: "https://project.example/github" },
		});
		fireEvent.click(screen.getByRole("button", { name: "Save" }));
		await waitFor(() => expect(mocks.save).toHaveBeenCalledTimes(1));
		const destinationRequest = mocks.save.mock.calls[0]?.[0] as {
			path: string;
			mcpServers: Array<{ name: string; url?: string }>;
		};
		expect(destinationRequest.path).toBe(claudeProject);
		expect(destinationRequest.mcpServers.map((server) => server.name)).toEqual([
			"github",
			"local",
		]);
		expect(
			destinationRequest.mcpServers.find((server) => server.name === "github")
				?.url,
		).toBe("https://project.example/github");
		await waitFor(() =>
			expect(mocks.toast.success).toHaveBeenCalledWith(
				"Saved to Claude Code · agents-manager.",
			),
		);

		fireEvent.click(screen.getByRole("button", { name: "Remove" }));
		expect(
			await screen.findByText(
				"Remove github from Claude Code · agents-manager?",
			),
		).toBeVisible();
		fireEvent.click(screen.getByRole("button", { name: /^Remove$/ }));
		await waitFor(() => expect(mocks.save).toHaveBeenCalledTimes(2));
		const removeRequest = mocks.save.mock.calls[1]?.[0] as {
			path: string;
			mcpServers: Array<{ name: string }>;
		};
		expect(removeRequest.path).toBe(claudeProject);
		expect(removeRequest.mcpServers.map((server) => server.name)).toEqual([
			"local",
		]);
	});

	it("scopes the catalog and editor to the selected agent tab", async () => {
		renderPage();
		await screen.findByRole("button", { name: /github/ });
		expect(screen.getByRole("tablist", { name: "Scopes" })).toBeInTheDocument();
		expect(
			screen.queryByRole("tab", { name: "Antigravity" }),
		).not.toBeInTheDocument();

		selectTab("Claude Code");
		await screen.findByRole("combobox", { name: "File" });
		expect(
			screen.queryByRole("region", { name: "Global definition" }),
		).not.toBeInTheDocument();
		expect(
			screen.getByRole("region", { name: "This agent only" }),
		).toBeVisible();
		expect(
			screen.queryByRole("button", { name: /sentry/ }),
		).not.toBeInTheDocument();
		expect(screen.getByRole("button", { name: /local/ })).toBeVisible();

		selectTab("Codex");
		await screen.findByRole("combobox", { name: "File" });
		expect(screen.getByRole("button", { name: /sentry/ })).toBeVisible();
		expect(
			screen.queryByRole("button", { name: /local/ }),
		).not.toBeInTheDocument();
		expect(
			screen.queryByRole("region", { name: "Global definition" }),
		).not.toBeInTheDocument();

		selectTab("Global");
		await screen.findByRole("region", { name: "Global definition" });
		expect(screen.getByRole("button", { name: /sentry/ })).toBeVisible();
		expect(
			screen.queryByRole("button", { name: /local/ }),
		).not.toBeInTheDocument();
	});

	it("validates the server name and validates before saving", async () => {
		renderPage();
		await selectGithub();
		const nameInputs = screen.getAllByLabelText("Name");
		fireEvent.change(nth(nameInputs, 0), { target: { value: "" } });
		fireEvent.click(screen.getByRole("button", { name: "Save" }));
		expect(await screen.findByText("Enter a server name.")).toBeVisible();
		expect(nth(nameInputs, 0)).toHaveFocus();
		expect(mocks.save).not.toHaveBeenCalled();

		fireEvent.change(nth(nameInputs, 0), { target: { value: "context7" } });
		fireEvent.click(screen.getByRole("button", { name: "Save" }));
		expect(
			await screen.findByText("A server with this name already exists."),
		).toBeVisible();
		expect(mocks.save).not.toHaveBeenCalled();
	});

	it("creates a new server and appends it to every global destination", async () => {
		renderPage();
		await screen.findByRole("button", { name: /github/ });
		fireEvent.click(screen.getByRole("button", { name: "Add server" }));
		const nameInputs = screen.getAllByLabelText("Name");
		const commandInputs = screen.getAllByLabelText("Command");
		const argsInputs = screen.getAllByLabelText("Arguments");
		fireEvent.change(nth(nameInputs, 0), { target: { value: "playwright" } });
		fireEvent.change(nth(commandInputs, 0), { target: { value: "npx" } });
		fireEvent.change(nth(argsInputs, 0), {
			target: { value: "@playwright/mcp\n--headless" },
		});
		fireEvent.click(screen.getByRole("button", { name: "Save" }));
		await waitFor(() => expect(mocks.save).toHaveBeenCalledTimes(2));
		for (const call of mocks.save.mock.calls) {
			const request = call[0] as {
				mcpServers: Array<{
					name: string;
					command?: string;
					args?: string[];
				}>;
			};
			const created = request.mcpServers.find(
				(server) => server.name === "playwright",
			);
			expect(created?.command).toBe("npx");
			expect(created?.args).toEqual(["@playwright/mcp", "--headless"]);
		}
	});

	it("asks before discarding unsaved edits", async () => {
		renderPage();
		await selectGithub();
		fireEvent.change(screen.getByLabelText("URL"), {
			target: { value: "https://draft.example/github" },
		});
		fireEvent.click(screen.getByRole("button", { name: /context7/ }));
		expect(await screen.findByText("Discard unsaved changes?")).toBeVisible();
		fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
		expect(screen.getByLabelText("URL")).toHaveValue(
			"https://draft.example/github",
		);

		fireEvent.click(screen.getByRole("button", { name: /context7/ }));
		fireEvent.click(await screen.findByRole("button", { name: "Discard" }));
		expect(
			await screen.findByRole("heading", { level: 2, name: "context7" }),
		).toBeVisible();
		expect(mocks.save).not.toHaveBeenCalled();
	});

	it("reports which destinations were saved when a later one fails", async () => {
		mocks.save
			.mockResolvedValueOnce({ sha256: "new", backupPath: null })
			.mockRejectedValueOnce(new Error("disk full"));
		renderPage();
		await selectGithub();
		fireEvent.change(screen.getByLabelText("URL"), {
			target: { value: "https://new.example/github" },
		});
		fireEvent.click(screen.getByRole("button", { name: "Save" }));
		await waitFor(() =>
			expect(mocks.toast.error).toHaveBeenCalledWith(
				"Saved to Claude Code · Global. Failed on Codex · Global: disk full",
			),
		);
	});

	function overrideDocument(path: string, content: string) {
		const read = mocks.read.getMockImplementation();
		mocks.read.mockImplementation(
			async (target: string, entryArg?: ConfigEntry) => {
				const doc = await read?.(target, entryArg);
				return target === path ? { ...doc, content } : doc;
			},
		);
	}

	it("warns when saving would replace a different definition", async () => {
		overrideDocument(
			codexGlobal,
			codexContent.replace("https://old.example", "https://other.example"),
		);
		renderPage();
		await selectGithub();
		expect(screen.getByText("Will be replaced")).toBeVisible();
		expect(screen.getByText(/different definitions/)).toBeVisible();
	});

	it("does not warn when every agent shares the definition", async () => {
		renderPage();
		await selectGithub();
		expect(screen.queryByText("Will be replaced")).toBeNull();
		expect(screen.queryByText(/different definitions/)).toBeNull();
	});

	it("enables saving only when a file would change and previews the draft", async () => {
		renderPage();
		await selectGithub();
		const save = screen.getByRole("button", { name: "Save" });
		const url = screen.getByLabelText("URL");
		expect(save).toBeDisabled();

		fireEvent.change(url, { target: { value: "https://new.example/github" } });
		expect(screen.getAllByText("Will be replaced")).toHaveLength(2);
		expect(save).toBeEnabled();

		fireEvent.change(url, { target: { value: "https://old.example/github" } });
		expect(screen.queryByText("Will be replaced")).toBeNull();
		expect(save).toBeDisabled();
	});

	it("adds a server to another agent only when its switch is on", async () => {
		renderPage();
		fireEvent.click(await screen.findByRole("button", { name: /sentry/ }));
		const claude = await screen.findByRole("switch", {
			name: "Enabled in Claude Code",
		});
		expect(claude).not.toBeChecked();
		expect(screen.getByRole("button", { name: "Save" })).toBeDisabled();

		fireEvent.click(claude);
		expect(screen.getAllByText("Will be added")).toHaveLength(1);
		fireEvent.click(screen.getByRole("button", { name: "Save" }));
		await waitFor(() => expect(mocks.save).toHaveBeenCalledTimes(1));
		expect(mocks.save.mock.calls[0]?.[0]).toMatchObject({ path: claudeGlobal });
		await waitFor(() =>
			expect(mocks.toast.success).toHaveBeenCalledWith("Saved to Claude Code."),
		);
	});

	it("removes a server from one agent's file when its switch is off", async () => {
		renderPage();
		await selectGithub();
		fireEvent.click(screen.getByRole("switch", { name: "Enabled in Codex" }));
		expect(screen.getAllByText("Will be removed")).toHaveLength(1);
		expect(screen.getByRole("switch", { name: "Enabled" })).toBeChecked();
		fireEvent.click(screen.getByRole("button", { name: "Save" }));

		await waitFor(() => expect(mocks.save).toHaveBeenCalledTimes(1));
		const request = mocks.save.mock.calls[0]?.[0] as {
			path: string;
			mcpServers: Array<{ name: string }>;
		};
		expect(request.path).toBe(codexGlobal);
		expect(request.mcpServers.map(({ name }) => name)).toEqual(["sentry"]);
	});

	it("keeps a server in the library before its last agent drops it", async () => {
		overrideDocument(
			codexGlobal,
			codexContent.replace(
				'url = "https://sentry.example/sse"',
				'url = "https://sentry.example/sse"\nstartup_timeout_sec = 20',
			),
		);
		renderPage();
		fireEvent.click(await screen.findByRole("button", { name: /sentry/ }));
		fireEvent.click(
			await screen.findByRole("switch", { name: "Enabled in Codex" }),
		);
		fireEvent.click(screen.getByRole("button", { name: "Save" }));

		await waitFor(() => expect(mocks.save).toHaveBeenCalledTimes(1));
		const kept = mocks.librarySave.mock.calls[0]?.[0] as {
			name: string;
			content: string;
			confirmLiteralSecrets: boolean;
		};
		expect(kept).toMatchObject({ name: "sentry", confirmLiteralSecrets: true });
		expect(JSON.parse(kept.content)).toEqual({
			mcpServers: {
				sentry: {
					url: "https://sentry.example/sse",
					startup_timeout_sec: 20,
				},
			},
		});
		expect(nth(mocks.librarySave.mock.invocationCallOrder, 0)).toBeLessThan(
			nth(mocks.save.mock.invocationCallOrder, 0),
		);
	});

	it("does not touch the agent files when the library refuses", async () => {
		mocks.librarySave.mockRejectedValue(new Error("offline"));
		renderPage();
		fireEvent.click(await screen.findByRole("button", { name: /sentry/ }));
		fireEvent.click(
			await screen.findByRole("switch", { name: "Enabled in Codex" }),
		);
		fireEvent.click(screen.getByRole("button", { name: "Save" }));
		await waitFor(() =>
			expect(mocks.toast.error).toHaveBeenCalledWith("offline"),
		);
		expect(mocks.save).not.toHaveBeenCalled();
	});

	it("shows a library read failure on the MCPs page", async () => {
		mocks.libraryList.mockRejectedValue(new Error("ssh host offline"));
		renderPage();
		expect(await screen.findByText("ssh host offline")).toBeInTheDocument();
		expect(
			screen.getByRole("button", { name: "Try again" }),
		).toBeInTheDocument();
	});

	it("does not confirm literal secrets for a library on an SSH host", async () => {
		mocks.librarySource.mockResolvedValue({ kind: "ssh" });
		renderPage();
		fireEvent.click(await screen.findByRole("button", { name: /sentry/ }));
		fireEvent.click(
			await screen.findByRole("switch", { name: "Enabled in Codex" }),
		);
		fireEvent.click(screen.getByRole("button", { name: "Save" }));
		await waitFor(() =>
			expect(mocks.librarySave).toHaveBeenCalledWith(
				expect.objectContaining({ confirmLiteralSecrets: false }),
			),
		);
	});

	function keepInLibrary() {
		mocks.libraryList.mockResolvedValue([
			{ id: "mcps--linear", category: "mcps", name: "linear" },
			{ id: "rules--x", category: "rules", name: "x" },
		]);
		mocks.libraryRead.mockResolvedValue({
			content: JSON.stringify({
				mcpServers: { linear: { url: "https://linear.example/mcp" } },
			}),
		});
	}

	it("lists a server only the library has and turns it back on", async () => {
		keepInLibrary();
		renderPage();
		fireEvent.click(await screen.findByRole("button", { name: /linear.*Off/ }));
		await screen.findByRole("heading", { level: 2, name: "linear" });
		expect(screen.getByRole("switch", { name: "Enabled" })).not.toBeChecked();
		expect(screen.getByRole("button", { name: "Save" })).toBeDisabled();

		fireEvent.click(screen.getByRole("switch", { name: "Enabled" }));
		expect(screen.getAllByText("Will be added")).toHaveLength(2);
		fireEvent.click(screen.getByRole("button", { name: "Save" }));
		await waitFor(() => expect(mocks.save).toHaveBeenCalledTimes(2));
		expect(mocks.librarySave).not.toHaveBeenCalled();
	});

	it("edits a server that only the library has", async () => {
		keepInLibrary();
		renderPage();
		fireEvent.click(await screen.findByRole("button", { name: /linear/ }));
		await screen.findByRole("heading", { level: 2, name: "linear" });
		fireEvent.change(screen.getByLabelText("URL"), {
			target: { value: "https://new.example/mcp" },
		});
		fireEvent.click(screen.getByRole("button", { name: "Save" }));
		await waitFor(() =>
			expect(mocks.librarySave).toHaveBeenCalledWith(
				expect.objectContaining({
					itemId: "mcps--linear",
					content: expect.stringContaining("https://new.example/mcp"),
				}),
			),
		);
		expect(mocks.save).not.toHaveBeenCalled();
	});

	it("deletes the library copy when the server is removed", async () => {
		keepInLibrary();
		renderPage();
		fireEvent.click(await screen.findByRole("button", { name: /linear/ }));
		await screen.findByRole("heading", { level: 2, name: "linear" });
		fireEvent.click(screen.getByRole("button", { name: "Remove" }));
		await screen.findByText("Remove linear from all agents?");
		fireEvent.click(screen.getByRole("button", { name: "Remove" }));
		await waitFor(() =>
			expect(mocks.libraryDelete).toHaveBeenCalledWith("mcps--linear"),
		);
	});

	it("leaves a server that was already disabled in the file alone", async () => {
		overrideDocument(
			codexGlobal,
			codexContent.replace("enabled = true", "enabled = false"),
		);
		renderPage();
		await selectGithub();
		expect(
			screen.getByRole("switch", { name: "Enabled in Codex" }),
		).not.toBeChecked();
		expect(screen.queryByText("Will be removed")).toBeNull();
		expect(screen.getByRole("button", { name: "Save" })).toBeDisabled();
	});

	it("keeps the last definition when an agent tab turns it off", async () => {
		renderPage();
		await screen.findByRole("button", { name: /github/ });
		selectTab("Codex");
		fireEvent.click(await screen.findByRole("button", { name: /sentry/ }));
		await screen.findByRole("heading", { level: 2, name: "sentry" });
		fireEvent.click(screen.getByRole("switch", { name: "Enabled" }));
		expect(screen.getByText("Will be removed")).toBeVisible();
		fireEvent.click(screen.getByRole("button", { name: "Save" }));
		await waitFor(() => expect(mocks.save).toHaveBeenCalledTimes(1));
		expect(mocks.librarySave).toHaveBeenCalledTimes(1);
	});

	it("skips the library when another agent still has the server", async () => {
		renderPage();
		await screen.findByRole("button", { name: /github/ });
		selectTab("Codex");
		await selectGithub();
		fireEvent.click(screen.getByRole("switch", { name: "Enabled" }));
		fireEvent.click(screen.getByRole("button", { name: "Save" }));
		await waitFor(() => expect(mocks.save).toHaveBeenCalledTimes(1));
		expect(mocks.librarySave).not.toHaveBeenCalled();
	});

	it("enables Claude Code by clearing its deny list entry", async () => {
		overrideDocument(
			claudeSettings,
			JSON.stringify({ deniedMcpServers: [{ serverName: "github" }] }),
		);
		renderPage();
		await selectGithub();
		const claude = screen.getByRole("switch", {
			name: "Enabled in Claude Code",
		});
		expect(claude).not.toBeChecked();
		fireEvent.click(claude);
		fireEvent.click(screen.getByRole("button", { name: "Save" }));

		await waitFor(() => expect(mocks.save).toHaveBeenCalledTimes(1));
		expect(mocks.save.mock.calls[0]?.[0]).toMatchObject({
			path: claudeSettings,
			settingsRemove: ["deniedMcpServers"],
		});
	});

	it("turns every agent off and on from the header switch", async () => {
		renderPage();
		await selectGithub();
		const all = screen.getByRole("switch", { name: "Enabled" });
		fireEvent.click(all);
		expect(screen.getAllByText("Will be removed")).toHaveLength(2);
		fireEvent.click(all);
		expect(screen.queryByText("Will be removed")).toBeNull();
		expect(screen.getByRole("button", { name: "Save" })).toBeDisabled();
	});

	it("does not promise writes while a blocked file prevents saving", async () => {
		overrideDocument(claudeGlobal, "{ not json");
		renderPage();
		fireEvent.click(await screen.findByRole("button", { name: /sentry/ }));
		expect(await screen.findAllByText("Editing unavailable")).toHaveLength(2);
		expect(screen.queryByText("Will be added")).toBeNull();
		expect(screen.getByRole("button", { name: "Save" })).toBeDisabled();
	});

	it("disables saving one file until its definition changes", async () => {
		renderPage();
		await screen.findByRole("button", { name: /github/ });
		selectTab("Codex");
		await selectGithub();
		const save = screen.getByRole("button", { name: "Save" });
		expect(save).toBeDisabled();
		fireEvent.change(screen.getByLabelText("URL"), {
			target: { value: "https://new.example/github" },
		});
		expect(save).toBeEnabled();
	});

	it("focuses the invalid environment key after a failed save", async () => {
		renderPage();
		await selectGithub();
		fireEvent.click(screen.getByRole("button", { name: "Add variable" }));
		fireEvent.click(screen.getByRole("button", { name: "Save" }));
		await waitFor(() =>
			expect(document.activeElement).toHaveAttribute("aria-invalid", "true"),
		);
		expect(mocks.save).not.toHaveBeenCalled();
	});

	it("names the file when a destination cannot be edited", async () => {
		overrideDocument(
			claudeGlobal,
			JSON.stringify({
				mcpServers: {
					github: {
						url: "https://old.example/github",
						env: { PORT: 8080 },
					},
				},
			}),
		);
		renderPage();
		await selectGithub();
		selectTab("Claude Code");
		expect(
			await screen.findByText(/Editing \/home\/u\/\.claude\.json is blocked/),
		).toBeVisible();
	});

	it("hides environment variables on Codex HTTP servers and warns in global mode", async () => {
		renderPage();
		await selectGithub();
		expect(
			screen.getByText("Codex omits environment variables on HTTP servers."),
		).toBeVisible();
		expect(
			screen.getByRole("button", { name: "Add variable" }),
		).toBeInTheDocument();

		selectTab("Codex");
		await selectGithub();
		expect(screen.queryByRole("button", { name: "Add variable" })).toBeNull();
		expect(
			screen.getByText(
				"Codex does not support environment variables on HTTP servers.",
			),
		).toBeVisible();
	});
});
