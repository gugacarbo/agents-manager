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
				quotaIcon: {
					outerPct: 37,
					outerTone: "normal",
					outerTrackTone: "neutral",
					innerPct: null,
					innerTone: "normal",
					innerTrackTone: "neutral",
					showExclamation: false,
					offline: false,
				},
				stale: false,
				error: null,
			};
			const budget = {
				duration: "7d",
				maxBudget: 10,
				spent: 7,
				pct: 70,
				resetAt: "2026-12-10T15:00:00Z",
				esgotado: false,
			};
			const platonAccount = {
				id: "example-platon",
				name: "Platon team",
				keyAlias: null,
				status: "ready",
				credentialSource: "environment",
				stale: false,
				error: null,
				rateLimits: null,
				usage: {
					fetchedAt: "2026-12-04T15:00:00Z",
					keyAlias: null,
					blocked: false,
					totalSpend: 12,
					creditsPerUsd: 100,
					currency: "USD",
					regime: "plano",
					windows: [],
					payg: null,
					pools: {
						modo: "pools",
						auto: [budget],
						nomeados: [{ ...budget, spent: 5, pct: 50 }],
					},
				},
				quotaIcon: {
					outerPct: 70,
					outerTone: "normal",
					outerTrackTone: "neutral",
					innerPct: 50,
					innerTone: "normal",
					innerTrackTone: "neutral",
					showExclamation: false,
					offline: false,
				},
			};
			const claudeState = {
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
						quotaIcon: {
							outerPct: 90,
							outerTone: "critical",
							outerTrackTone: "neutral",
							innerPct: 48,
							innerTone: "normal",
							innerTrackTone: "neutral",
							showExclamation: false,
							offline: false,
						},
					},
				],
				activeAccountId: "claude-1",
				sshImport: false,
				lastSwitchAt: null,
				desktopRunning: true,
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
							case "get_platon_accounts":
								return [platonAccount];
							case "refresh_platon_account":
								return platonAccount;
							case "get_meta_accounts":
								return [];
							case "get_openrouter_accounts":
								return [];
							case "get_claude_switcher_state":
							case "refresh_claude_desktop_quotas":
								return claudeState;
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
		await page
			.getByRole("button", { name: "All providers", exact: true })
			.click();
		await expect(
			page.getByRole("heading", { name: "Coding plans", level: 1 }),
		).toHaveCSS("font-size", "24px");
		await expect(page.getByRole("article", { name: "Example" })).toBeVisible();
		await expect(
			page.getByText("Manage your accounts and check usage limits."),
		).toHaveCount(0);
		const overview = page.getByRole("button", { name: "All providers" });
		const addButton = page.getByRole("button", { name: "Add account" });
		const claudeCard = page.getByRole("article", {
			name: "Example",
			exact: true,
		});
		await expect(addButton).toBeVisible();
		const refreshButton = page.getByRole("button", { name: "Refresh quotas" });
		await expect(refreshButton).toBeVisible();
		const titleBounds = await page
			.getByRole("heading", { name: "Coding plans", level: 1 })
			.boundingBox();
		const tabBounds = await page
			.getByRole("button", { name: "Favorites", exact: true })
			.boundingBox();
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
		const switchBounds = await claudeCard
			.getByRole("button", { name: "Switch to Example" })
			.boundingBox();
		const refreshAccountBounds = await claudeCard
			.getByRole("button", { name: "Refresh quota for Example" })
			.boundingBox();
		const accountBounds = await claudeCard.boundingBox();
		const sessionBar = await claudeCard
			.getByRole("group", { name: "5-hour quota" })
			.locator('[data-slot="progress"]')
			.boundingBox();
		const weeklyBar = await claudeCard
			.getByRole("group", { name: "7-day quota" })
			.locator('[data-slot="progress"]')
			.boundingBox();
		if (
			!accountBounds ||
			!nameBounds ||
			!switchBounds ||
			!refreshAccountBounds ||
			!sessionBar ||
			!weeklyBar
		)
			throw new Error("Account name, actions and quota bars must be visible");
		expect(refreshAccountBounds.y).toBeGreaterThan(
			switchBounds.y + switchBounds.height,
		);
		expect(refreshAccountBounds.x).toBeCloseTo(switchBounds.x, 0);
		expect(nameBounds.y - accountBounds.y).toBeLessThanOrEqual(18);
		if (width === 1280) {
			expect(sessionBar.x).toBeGreaterThan(nameBounds.x + nameBounds.width);
			expect(sessionBar.y).toBeLessThan(nameBounds.y + nameBounds.height + 10);
		} else {
			expect(sessionBar.y).toBeGreaterThan(nameBounds.y + nameBounds.height);
		}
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
		const quotaLabel = codexQuota.getByText("5h", { exact: true });
		const labelBounds = await quotaLabel.boundingBox();
		const quotaBounds = await codexQuota.boundingBox();
		if (!codexName || !codexBar || !labelBounds || !quotaBounds)
			throw new Error("Codex name, quota label and bar must be visible");
		expect(labelBounds.x).toBeCloseTo(codexBar.x, 0);
		const labelGap = codexBar.y - (labelBounds.y + labelBounds.height);
		expect(labelGap).toBeGreaterThan(0);
		expect(labelGap).toBeLessThanOrEqual(3);
		expect(codexBar.width).toBeCloseTo(quotaBounds.width, 0);
		if (width === 1280) {
			expect(codexBar.x).toBeGreaterThan(codexName.x + codexName.width);
			expect(codexBar.y).toBeLessThan(codexName.y + codexName.height + 16);
		} else {
			expect(codexBar.y).toBeGreaterThan(codexName.y + codexName.height);
		}
		const platonCard = page.getByRole("article", { name: "Platon team" });
		await expect(
			platonCard.getByRole("group", { name: "Named models, 7d" }),
		).toBeVisible();
		const overviewBars = page
			.getByRole("region", { name: "Coding plans" })
			.locator('[data-slot="progress"]:visible');
		await expect(overviewBars).toHaveCount(5);
		for (const viewportWidth of [width, 790]) {
			await page.setViewportSize({ width: viewportWidth, height: 800 });
			const boxes = await Promise.all(
				(await overviewBars.all()).map((bar) => bar.boundingBox()),
			);
			const reference = boxes[0];
			const card = await claudeCard.boundingBox();
			if (!reference || !card)
				throw new Error("Overview quota bar and card must be visible");
			expect(reference.x + reference.width / 2).toBeCloseTo(
				card.x + card.width / 2,
				0,
			);
			for (const bounds of boxes) {
				if (!bounds) throw new Error("Overview quota bar must be visible");
				expect(bounds.x).toBeCloseTo(reference.x, 0);
				expect(bounds.width).toBeCloseTo(reference.width, 0);
				expect(bounds.width).toBeGreaterThan(0);
			}
		}
		await page.setViewportSize({ width, height: 800 });
		await claudeCard
			.getByRole("button", { name: "Add Example to favorites" })
			.click();
		await expect(
			page.getByRole("region", { name: "Claude account limits" }),
		).toContainText("Example");
		await expect(
			page.getByRole("button", { name: "Collapse favorite limits" }),
		).toHaveCSS("border-top-width", "1px");
		await codexCard
			.getByRole("button", { name: "Add demo@example.com to favorites" })
			.click();
		await platonCard
			.getByRole("button", { name: "Add Platon team to favorites" })
			.click();
		await expect(
			page.getByRole("region", { name: "Platon account limits" }),
		).toContainText("Platon team");
		await expect(
			page.getByRole("region", { name: "Codex account limits" }),
		).toContainText("demo@example.com");
		await expect(
			page
				.getByRole("region", { name: "Codex account limits" })
				.getByRole("img", { name: /63% remaining/ }),
		).toBeVisible();
		const sidebarName = page
			.getByRole("region", { name: "Codex account limits" })
			.getByText("demo@example.com");
		const nameMetrics = await sidebarName.evaluate((element) => {
			const original = element.textContent;
			element.textContent =
				"an-extremely-long-account-name-that-should-not-push-the-indicator@example.com";
			const metrics = {
				scroll: element.scrollWidth,
				client: element.clientWidth,
				overflow: getComputedStyle(element).textOverflow,
			};
			element.textContent = original;
			return metrics;
		});
		expect(nameMetrics.scroll).toBeGreaterThan(nameMetrics.client);
		expect(nameMetrics.overflow).toBe("ellipsis");
		for (const provider of ["Claude", "Codex", "Platon"]) {
			await expect(
				page
					.getByRole("region", { name: `${provider} account limits` })
					.locator('[data-slot="separator"]'),
			).toHaveCount(0);
		}
		await page
			.getByRole("button", { name: "Collapse favorite limits" })
			.click();
		await expect(
			page.getByRole("button", { name: "Expand favorite limits" }),
		).toBeVisible();
		await expect(
			page
				.getByRole("region", { name: "Codex account limits" })
				.getByText("demo@example.com"),
		).toBeHidden();
		await expect(
			page
				.getByRole("region", { name: "Codex account limits" })
				.getByRole("img", { name: /63% remaining/ }),
		).toBeVisible();
		const compactIcon = page
			.getByRole("region", { name: "Codex account limits" })
			.getByRole("img", { name: /63% remaining/ });
		await expect(compactIcon).toHaveCSS("width", "18px");
		await page.screenshot({
			path: testInfo.outputPath("favorite-limits-compact.png"),
			animations: "disabled",
		});
		await page.getByRole("button", { name: "Expand favorite limits" }).click();
		await expect(
			page
				.getByRole("region", { name: "Codex account limits" })
				.getByText("demo@example.com"),
		).toBeVisible();
		await page.screenshot({
			path: testInfo.outputPath("favorite-limits.png"),
			animations: "disabled",
		});
		await page.getByRole("button", { name: "Favorites", exact: true }).click();
		await expect(claudeCard).toBeVisible();
		await expect(codexCard).toBeVisible();
		await expect(platonCard).toBeVisible();
		await platonCard
			.getByRole("button", { name: "Remove Platon team from favorites" })
			.click();
		await codexCard
			.getByRole("button", { name: "Remove demo@example.com from favorites" })
			.click();
		await claudeCard
			.getByRole("button", { name: "Remove Example from favorites" })
			.click();
		await expect(page.getByText("No favorite accounts yet.")).toBeVisible();
		await overview.click();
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
