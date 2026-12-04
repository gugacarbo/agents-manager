import AxeBuilder from "@axe-core/playwright";
import { expect, test } from "@playwright/test";

for (const theme of ["light", "dark"] as const) {
	test(`opens Codex accounts, adds an account, and renders its quota (${theme})`, async ({
		page,
	}, testInfo) => {
		const width = theme === "light" ? 1280 : 900;
		await page.setViewportSize({ width, height: 800 });
		await page.addInitScript((activeTheme) => {
			localStorage.setItem("agents-manager-theme", activeTheme);
			const account = {
				id: "example",
				email: "demo@example.com",
				plan: "plus",
				status: "ready",
				quota: {
					fetchedAt: "2026-12-03T14:00:00Z",
					groups: [
						{
							id: "codex",
							name: "Codex",
							primary: {
								usedPercent: 37,
								windowDurationMins: 300,
								resetsAt: 1796320800,
							},
							secondary: null,
						},
					],
				},
				stale: false,
				error: null,
			};
			let signedIn = false;
			let loginPending = true;
			Object.defineProperty(window, "__TAURI_INTERNALS__", {
				value: {
					transformCallback: () => 1,
					invoke: async (command: string) => {
						switch (command) {
							case "list_agents":
							case "list_ssh_environments":
								return [];
							case "get_claude_switcher_state":
								return {
									accounts: [
										{
											uuid: "claude-1",
											orgUuid: "org-1",
											displayName: "Example",
											email: "claude@example.com",
											plan: "Pro",
											active: true,
											usage: {
												session: 48,
												sessionReset: "2026-12-04T00:00:00Z",
												weekly: 90,
												weeklyReset: "2026-12-07T00:00:00Z",
												checkedAt: "2026-12-03T14:00:00Z",
											},
											problem: null,
										},
									],
									activeAccountId: "claude-1",
									sshImport: false,
									lastSwitchAt: null,
									desktopRunning: true,
								};
							case "get_codex_accounts":
							case "refresh_all_codex_account_quotas":
								return signedIn ? [account] : [];
							case "start_codex_login":
								return {
									attemptId: "example",
									authUrl: "https://auth.openai.com/simulated",
								};
							case "complete_codex_login":
								if (loginPending) {
									loginPending = false;
									return { status: "pending" };
								}
								signedIn = true;
								return { status: "completed", account };
							default:
								return null;
						}
					},
				},
			});
		}, theme);
		await page.goto("/");
		await page.getByRole("link", { name: "Coding plans", exact: true }).click();
		await expect(
			page.getByRole("heading", { name: "Coding plans", level: 1 }),
		).toHaveCSS("font-size", "24px");
		await expect(page.getByRole("article", { name: "Example" })).toBeVisible();
		await expect(
			page.getByText("Manage your accounts and check usage limits."),
		).toHaveCount(0);
		const overview = page.getByRole("button", { name: "All providers" });
		const addButton = page.getByRole("button", { name: "Add account" });
		const claudeCard = page.getByRole("article", { name: "Example" });
		await expect(addButton).toHaveCount(0);
		const refreshButton = page.getByRole("button", { name: "Refresh quotas" });
		await expect(refreshButton).toBeVisible();
		const titleBounds = await page
			.getByRole("heading", { name: "Coding plans", level: 1 })
			.boundingBox();
		const tabBounds = await overview.boundingBox();
		const refreshBounds = await refreshButton.boundingBox();
		const listBounds = await page
			.getByRole("heading", { name: "Claude", exact: true })
			.boundingBox();
		if (!titleBounds || !tabBounds || !refreshBounds || !listBounds)
			throw new Error("Coding plans header and list must be visible");
		expect(tabBounds.x).toBeCloseTo(titleBounds.x, 0);
		expect(tabBounds.y).toBeGreaterThanOrEqual(
			titleBounds.y + titleBounds.height,
		);
		expect(refreshBounds.y).toBeCloseTo(tabBounds.y, 0);
		expect(refreshBounds.x).toBeGreaterThan(tabBounds.x + tabBounds.width);
		const titleBarBounds = await page
			.getByTestId("desktop-title-bar")
			.boundingBox();
		if (!titleBarBounds) throw new Error("Desktop title bar must be visible");
		expect(
			titleBounds.y - (titleBarBounds.y + titleBarBounds.height),
		).toBeLessThanOrEqual(24);
		expect(refreshBounds.y + refreshBounds.height).toBeLessThanOrEqual(
			listBounds.y,
		);
		await expect(
			page.getByRole("button", { name: "Import chats" }),
		).toHaveCount(0);
		await expect(
			page.getByRole("switch", { name: "Import SSH chats on switch" }),
		).toHaveCount(0);
		await expect(
			claudeCard.getByRole("button", { name: "Remove Example" }),
		).toHaveCount(0);
		await expect(
			claudeCard.getByRole("button", { name: "Switch to Example" }),
		).toBeVisible();
		await expect(
			claudeCard.getByRole("button", { name: "Refresh quota for Example" }),
		).toBeVisible();
		await expect(
			claudeCard.getByRole("group", { name: "5-hour quota" }),
		).toContainText("48%");
		await expect(claudeCard.getByText(/Last checked:/)).toHaveCount(0);
		const nameBounds = await claudeCard
			.getByText("Example", { exact: true })
			.boundingBox();
		const sessionBar = await claudeCard
			.getByRole("group", { name: "5-hour quota" })
			.locator('[data-slot="progress"]')
			.boundingBox();
		const weeklyBar = await claudeCard
			.getByRole("group", { name: "7-day quota" })
			.locator('[data-slot="progress"]')
			.boundingBox();
		if (!nameBounds || !sessionBar || !weeklyBar)
			throw new Error("Account name and quota bars must be visible");
		expect(sessionBar.x).toBeGreaterThan(nameBounds.x + nameBounds.width);
		expect(sessionBar.y).toBeLessThan(nameBounds.y + nameBounds.height + 10);
		expect(weeklyBar.x).toBeCloseTo(sessionBar.x, 0);
		expect(weeklyBar.width).toBeCloseTo(sessionBar.width, 0);
		expect(weeklyBar.y).toBeGreaterThan(sessionBar.y);
		const claudeQuota = claudeCard.getByRole("group", { name: "5-hour quota" });
		const quotaPadding = await claudeQuota.evaluate(
			(el) => getComputedStyle(el).padding,
		);
		await page.getByRole("button", { name: "Claude", exact: true }).click();
		await expect(claudeQuota).toHaveCSS("padding", quotaPadding);
		await expect(addButton).toBeVisible();
		await expect(
			page.getByRole("button", { name: "Import chats" }),
		).toBeVisible();
		await expect(
			page.getByRole("switch", { name: "Import SSH chats on switch" }),
		).toBeVisible();
		await expect(
			claudeCard.getByRole("button", { name: "Remove Example" }),
		).toBeVisible();
		await expect(claudeCard.getByText(/Last checked:/)).toBeVisible();
		await overview.click();
		await page.getByRole("button", { name: "Codex", exact: true }).click();
		await page.getByRole("button", { name: "Add account" }).click();
		await expect(page.getByText("demo@example.com")).toBeVisible();
		await expect(
			page
				.getByRole("group", { name: "Primary quota" })
				.getByText("63%", { exact: true }),
		).toBeVisible();
		await expect(
			page
				.getByRole("article", { name: "demo@example.com" })
				.getByText(/Last checked:/),
		).toBeVisible();
		await expect(page.getByRole("group", { name: "Primary quota" })).toHaveCSS(
			"padding",
			quotaPadding,
		);
		await page.screenshot({ path: testInfo.outputPath("codex-accounts.png") });
		await overview.click();
		const codexCard = page.getByRole("article", { name: "demo@example.com" });
		const codexQuota = codexCard.getByRole("group", { name: "Primary quota" });
		await expect(codexQuota.getByText("5h", { exact: true })).toBeVisible();
		await expect(codexQuota.getByText("63%", { exact: true })).toBeVisible();
		const codexName = await codexCard
			.getByRole("heading", { name: "demo@example.com" })
			.boundingBox();
		const codexBar = await codexQuota
			.locator('[data-slot="progress"]')
			.boundingBox();
		if (!codexName || !codexBar)
			throw new Error("Codex name and quota must be visible");
		expect(codexBar.x).toBeGreaterThan(codexName.x + codexName.width);
		expect(codexBar.y).toBeLessThan(codexName.y + codexName.height + 10);
		await expect(
			codexCard.getByRole("button", {
				name: "Refresh quota for demo@example.com",
			}),
		).toBeVisible();
		await expect(codexCard.getByText(/Last checked:/)).toHaveCount(0);
		expect(
			await page.evaluate(() => document.documentElement.scrollWidth),
		).toBeLessThanOrEqual(width);
		const { violations } = await new AxeBuilder({ page })
			.withTags(["wcag2a", "wcag2aa"])
			.analyze();
		expect(
			violations.filter(
				({ impact }) => impact === "critical" || impact === "serious",
			),
		).toEqual([]);
		await page.screenshot({
			path: testInfo.outputPath("coding-plans-overview.png"),
		});
	});
}
