import { expect, test } from "@playwright/test";

test("adds, promotes and removes a project MCP", async ({ page }) => {
	await page.addInitScript(() => {
		const project = {
			id: "p1",
			name: "Example",
			rootPath: "/example",
			addedAt: "today",
			available: true,
		};
		const entry = {
			agent: "codex",
			category: "mcps",
			label: "MCP config",
			path: "/example/.codex/config.toml",
			format: "json",
			exists: true,
		};
		let content = '{"mcpServers":{}}';
		let sha256 = "initial";
		const items: {
			id: string;
			category: string;
			name: string;
			sourcePath: string;
			hasLiteralSecrets: boolean;
			targets: unknown[];
		}[] = [];
		const contents: Record<string, string> = {};
		Object.defineProperty(window, "__TAURI_EVENT_PLUGIN_INTERNALS__", {
			value: { unregisterListener() {} },
		});
		Object.defineProperty(window, "__TAURI_INTERNALS__", {
			value: {
				transformCallback: () => 1,
				invoke: async (command: string, args: Record<string, unknown> = {}) => {
					switch (command) {
						case "list_projects":
							return [project];
						case "list_agents":
							return [
								{
									kind: "codex",
									name: "Codex",
									detection: { status: "detected", path: "/bin/codex" },
								},
							];
						case "list_project_configs":
							return [entry];
						case "list_agent_configs":
							return [];
						case "read_config_file":
							return { entry, content, sha256, secretSpans: [] };
						case "save_structured_config": {
							const request = args.request as {
								expectedSha256: string;
								mcpServers: {
									name: string;
									command: string;
									args: string[];
									enabled: boolean;
								}[];
							};
							if (request.expectedSha256 !== sha256)
								throw new Error("Conflict");
							content = JSON.stringify({
								mcpServers: Object.fromEntries(
									request.mcpServers.map((s) => [
										s.name,
										{ command: s.command, args: s.args, enabled: s.enabled },
									]),
								),
							});
							sha256 = String((Number(sha256) || 0) + 1);
							return { sha256, backupPath: null };
						}
						case "get_library_source":
							return { kind: "local" };
						case "list_library_items":
							return items;
						case "read_library_item":
							return {
								content: contents[String(args.itemId)],
								secretSpans: [],
								sha256: "sample",
							};
						case "save_library_item": {
							const request = args.request as {
								name: string;
								category: string;
								content: string;
							};
							const id = "mcps--" + request.name;
							const item = {
								id,
								category: request.category,
								name: request.name,
								sourcePath: "/library/" + id,
								hasLiteralSecrets: false,
								targets: [],
							};
							items.push(item);
							contents[id] = request.content;
							return item;
						}
						default:
							return command.startsWith("plugin:") ? 1 : [];
					}
				},
			},
		});
	});
	await page.goto("/#/projects");
	await page.getByRole("button", { name: "Add server" }).click();
	const editor = page.getByRole("dialog");
	await editor.getByLabel("Name", { exact: true }).fill("docs");
	await editor.getByLabel("Command", { exact: true }).fill("node");
	await editor.getByRole("button", { name: "Save", exact: true }).click();
	await expect(
		page.getByRole("button", { name: "Actions for docs" }),
	).toBeVisible();
	await page.getByRole("button", { name: "Actions for docs" }).click();
	await page.getByRole("menuitem", { name: "Save docs to library" }).click();
	await page
		.getByRole("alertdialog")
		.getByRole("button", { name: "Promote to library" })
		.click();
	await expect(
		page.getByText("Added to library.", { exact: true }),
	).toBeVisible();
	const toggle = page.getByRole("switch", {
		name: "Enable docs for all agents",
	});
	await expect(toggle).toBeChecked();
	await toggle.click();
	await expect(toggle).not.toBeChecked();
	await toggle.click();
	await expect(toggle).toBeChecked();
	await page.getByRole("button", { name: "Actions for docs" }).click();
	await page.getByRole("menuitem", { name: "Remove docs" }).click();
	await page
		.getByRole("dialog")
		.getByRole("button", { name: "Remove", exact: true })
		.click();
	await expect(toggle).not.toBeChecked();
	await expect(
		page
			.getByRole("listitem")
			.filter({ hasText: "docs" })
			.getByText("Library", { exact: true }),
	).toBeVisible();
	await expect(page.getByRole("button", { name: "Edit docs" })).toBeVisible();
	await expect(
		page.getByRole("button", { name: "Actions for docs" }),
	).toHaveCount(0);
});
