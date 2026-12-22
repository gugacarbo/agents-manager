import { expect, test } from "@playwright/test";

interface SavedRequest {
	path: string;
	names: string[];
	url?: string;
}

test("saves MCP servers globally and per destination, then removes with confirmation", async ({
	page,
}) => {
	await page.setViewportSize({ width: 1280, height: 800 });
	await page.addInitScript(() => {
		const emptySha =
			"e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
		const agents = [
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
		];
		const project = {
			id: "p1",
			name: "agents-manager",
			rootPath: "/home/u/projects/agents-manager",
			addedAt: "2026-01-01T00:00:00Z",
			available: true,
		};
		const claudeGlobal = "/home/u/.claude.json";
		const nestedClaudeGlobal = "/home/u/.claude/.claude.json";
		const codexGlobal = "/home/u/.codex/config.toml";
		const claudeProject = "/home/u/projects/agents-manager/.mcp.json";
		const codexProject = "/home/u/projects/agents-manager/.codex/config.toml";
		const files: Record<
			string,
			{
				entry: {
					agent: string;
					category: string;
					label: string;
					path: string;
					format: string;
					exists: boolean;
				};
				content: string;
				sha256: string;
			}
		> = {
			[claudeGlobal]: {
				entry: {
					agent: "claude-code",
					category: "mcps",
					label: "MCP servers",
					path: claudeGlobal,
					format: "json",
					exists: true,
				},
				content: JSON.stringify(
					{
						mcpServers: {
							github: {
								url: "https://old.example/github",
								enabled: true,
							},
						},
					},
					null,
					2,
				),
				sha256: "sha-claude",
			},
			[nestedClaudeGlobal]: {
				entry: {
					agent: "claude-code",
					category: "mcps",
					label: "MCP servers",
					path: nestedClaudeGlobal,
					format: "json",
					exists: true,
				},
				content: "{}",
				sha256: "sha-nested",
			},
			[codexGlobal]: {
				entry: {
					agent: "codex",
					category: "mcps",
					label: "MCP servers",
					path: codexGlobal,
					format: "toml",
					exists: true,
				},
				content:
					'model = "gpt-5"\n\n[mcp_servers.github]\nurl = "https://old.example/github"\nenabled = true\n',
				sha256: "sha-codex",
			},
			[claudeProject]: {
				entry: {
					agent: "claude-code",
					category: "mcps",
					label: "MCP servers",
					path: claudeProject,
					format: "json",
					exists: true,
				},
				content: JSON.stringify(
					{
						mcpServers: {
							github: {
								url: "https://project-old.example/github",
								enabled: true,
							},
						},
					},
					null,
					2,
				),
				sha256: "sha-project-claude",
			},
			[codexProject]: {
				entry: {
					agent: "codex",
					category: "mcps",
					label: "MCP servers",
					path: codexProject,
					format: "toml",
					exists: false,
				},
				content: "",
				sha256: emptySha,
			},
		};
		const saved: SavedRequest[] = [];
		const libraryItems: Record<string, { name: string; content: string }> = {};
		const libraryItem = (id: string) => ({
			id,
			category: "mcps",
			name: libraryItems[id]?.name ?? "",
			sourcePath: `/home/u/library/${id}.json`,
			hasLiteralSecrets: false,
			targets: [],
		});
		Object.defineProperty(window, "__saved", { value: saved });
		Object.defineProperty(window, "__TAURI_INTERNALS__", {
			value: {
				transformCallback: () => 1,
				invoke: async (command: string, args?: Record<string, unknown>) => {
					switch (command) {
						case "list_ssh_environments":
							return [];
						case "list_agents":
							return agents;
						case "get_library_source":
							return { kind: "local" };
						case "list_library_items":
							return Object.keys(libraryItems).map(libraryItem);
						case "read_library_item":
							return {
								content: libraryItems[String(args?.itemId)]?.content,
								secretSpans: [],
							};
						case "save_library_item": {
							const request = args?.request as {
								name: string;
								content: string;
							};
							const id = `mcps--${request.name}`;
							libraryItems[id] = request;
							return libraryItem(id);
						}
						case "list_projects":
							return [project];
						case "list_agent_configs": {
							const kind = args?.kind;
							if (kind === "claude-code") {
								return [
									files[claudeGlobal]?.entry,
									files[nestedClaudeGlobal]?.entry,
								];
							}
							if (kind === "codex") return [files[codexGlobal]?.entry];
							return [];
						}
						case "list_project_configs": {
							const kind = args?.kind;
							if (kind === "claude-code") {
								return [files[claudeProject]?.entry];
							}
							if (kind === "codex") return [files[codexProject]?.entry];
							return [];
						}
						case "read_config_file": {
							const path = String(args?.path ?? "");
							const file = files[path];
							if (!file) throw new Error(`Unknown config path: ${path}`);
							return {
								entry: file.entry,
								content: file.content,
								sha256: file.sha256,
								secretSpans: [],
							};
						}
						case "save_structured_config": {
							const request = args?.request as {
								path: string;
								expectedSha256: string;
								mcpServers: Array<{
									name: string;
									transport: "stdio" | "http";
									command?: string;
									args?: string[];
									url?: string;
									env: Array<{ key: string; value: string }>;
									enabled: boolean;
								}>;
							};
							const file = files[request.path];
							if (!file) throw new Error(`Unknown save path: ${request.path}`);
							if (request.expectedSha256 !== file.sha256) {
								throw new Error("Unexpected sha256");
							}
							if (request.path.endsWith(".json")) {
								const parsed = file.content.trim()
									? (JSON.parse(file.content) as Record<string, unknown>)
									: {};
								parsed.mcpServers = Object.fromEntries(
									request.mcpServers.map((server) => [
										server.name,
										{
											...(server.transport === "http"
												? { url: server.url }
												: {
														command: server.command,
														args: server.args ?? [],
													}),
											...(server.env.length > 0
												? {
														env: Object.fromEntries(
															server.env.map((variable) => [
																variable.key,
																variable.value,
															]),
														),
													}
												: {}),
											enabled: server.enabled,
										},
									]),
								);
								file.content = JSON.stringify(parsed, null, 2);
							} else {
								const prefix = file.content.includes('model = "gpt-5"')
									? 'model = "gpt-5"\n\n'
									: "";
								const blocks = request.mcpServers.map((server) =>
									[
										`[mcp_servers.${server.name}]`,
										...(server.transport === "http"
											? [`url = "${server.url}"`]
											: [
													`command = "${server.command}"`,
													`args = ${JSON.stringify(server.args ?? [])}`,
												]),
										`enabled = ${server.enabled}`,
									].join("\n"),
								);
								file.content =
									prefix +
									blocks.join("\n\n") +
									(blocks.length > 0 ? "\n" : "");
							}
							file.sha256 = `sha-saved-${saved.length + 1}`;
							saved.push({
								path: request.path,
								names: request.mcpServers.map((server) => server.name),
								url: request.mcpServers.find(
									(server) => server.name === "github",
								)?.url,
							});
							return { sha256: file.sha256, backupPath: null };
						}
						case "plugin:event|listen":
							return 1;
						case "plugin:event|unlisten":
							return null;
						default:
							throw new Error(`Unexpected command: ${command}`);
					}
				},
			},
		});
	});

	await page.goto("/#/mcps");
	await expect(
		page.getByRole("heading", { name: "MCPs", level: 1 }),
	).toBeVisible();

	await page.getByRole("button", { name: /github/ }).click();
	const globalRegion = page.getByRole("region", {
		name: "Global definition",
	});
	const globalUrl = globalRegion.getByLabel("URL");
	await expect(globalUrl).toHaveValue("https://old.example/github");
	await globalUrl.fill("https://new.example/github");
	await globalRegion.getByRole("button", { name: "Save" }).click();
	await expect(page.getByText("Saved to all installed agents.")).toBeVisible();
	await expect(globalUrl).toHaveValue("https://new.example/github");

	const savedAfterGlobal = await page.evaluate(
		() => (window as unknown as { __saved: SavedRequest[] }).__saved,
	);
	expect(savedAfterGlobal).toHaveLength(2);
	expect(
		savedAfterGlobal.find((item) => item.path === "/home/u/.claude.json"),
	).toEqual(
		expect.objectContaining({
			names: ["github"],
			url: "https://new.example/github",
		}),
	);
	expect(
		savedAfterGlobal.find((item) => item.path === "/home/u/.codex/config.toml"),
	).toEqual(
		expect.objectContaining({
			names: ["github"],
			url: "https://new.example/github",
		}),
	);

	await page.getByRole("tab", { name: "Claude Code" }).click();
	const individualRegion = page.getByRole("region", {
		name: "This agent only",
	});
	await individualRegion.getByRole("combobox", { name: "File" }).click();
	await page.getByRole("option", { name: "agents-manager" }).click();
	const projectUrl = individualRegion.getByLabel("URL");
	await expect(projectUrl).toHaveValue("https://project-old.example/github");
	await projectUrl.fill("https://project-new.example/github");
	await individualRegion.getByRole("button", { name: "Save" }).click();
	await expect(
		page.getByText("Saved to Claude Code · agents-manager."),
	).toBeVisible();
	await expect(projectUrl).toHaveValue("https://project-new.example/github");

	const savedAfterDestination = await page.evaluate(
		() => (window as unknown as { __saved: SavedRequest[] }).__saved,
	);
	expect(savedAfterDestination).toHaveLength(3);
	expect(savedAfterDestination[2]).toEqual(
		expect.objectContaining({
			path: "/home/u/projects/agents-manager/.mcp.json",
			names: ["github"],
			url: "https://project-new.example/github",
		}),
	);

	await individualRegion.getByRole("button", { name: "Remove" }).click();
	await expect(
		page.getByText("Remove github from Claude Code · agents-manager?"),
	).toBeVisible();
	await page.getByRole("button", { name: "Remove", exact: true }).click();
	await expect(page.getByText("Server removed.")).toBeVisible();
	await expect(individualRegion.getByText("Will be added")).toBeVisible();
	await expect(
		individualRegion.getByRole("button", { name: "Add", exact: true }),
	).toBeVisible();

	const savedAfterRemove = await page.evaluate(
		() => (window as unknown as { __saved: SavedRequest[] }).__saved,
	);
	expect(savedAfterRemove).toHaveLength(4);
	expect(savedAfterRemove[3]).toEqual(
		expect.objectContaining({
			path: "/home/u/projects/agents-manager/.mcp.json",
			names: [],
		}),
	);

	// Off for every agent: gone from the files, still listed, back on demand.
	await page.getByRole("tab", { name: "Global" }).click();
	const allAgents = globalRegion.getByRole("switch", {
		name: "Enabled",
		exact: true,
	});
	await allAgents.click();
	await globalRegion.getByRole("button", { name: "Save" }).click();
	await expect(page.getByText("The server stays in the library")).toBeVisible();
	await expect(page.getByRole("button", { name: /github.*Off/ })).toBeVisible();
	await expect(allAgents).not.toBeChecked();
	await expect(globalUrl).toHaveValue("https://new.example/github");

	await allAgents.click();
	await globalRegion.getByRole("button", { name: "Save" }).click();
	await expect(
		page.getByRole("button", { name: /github.*Claude Code, Codex/ }),
	).toBeVisible();
	const names = await page.evaluate(() =>
		(window as unknown as { __saved: SavedRequest[] }).__saved
			.slice(4)
			.map((item) => item.names),
	);
	expect(names).toEqual([[], [], ["github"], ["github"]]);
});
