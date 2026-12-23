import AxeBuilder from "@axe-core/playwright";
import { expect, test } from "@playwright/test";

// cspell:words creditos

test("summarizes Platon in All providers and retains detailed account actions", async ({
	page,
}, testInfo) => {
	await page.addInitScript(() => {
		localStorage.setItem("agents-manager-theme", "dark");
		const account = {
			id: "example-platon",
			name: "Development plan",
			status: "ready",
			keyAlias: "Development plan",
			credentialSource: "environment",
			usage: {
				fetchedAt: "2026-12-04T15:00:00Z",
				keyAlias: "Development plan",
				blocked: false,
				totalSpend: 6,
				creditsPerUsd: 100,
				currency: "creditos",
				regime: "plano",
				windows: [
					{
						duration: "7d",
						maxBudget: 10,
						spent: 6,
						pct: 60,
						resetAt: "2026-12-10T15:00:00Z",
						esgotado: null,
					},
				],
				pools: {
					modo: "pools",
					auto: [
						{
							duration: "7d",
							maxBudget: 8,
							spent: 4.8,
							pct: 60,
							resetAt: "2026-12-10T15:00:00Z",
							esgotado: false,
						},
					],
					nomeados: [
						{
							duration: "7d",
							maxBudget: 2,
							spent: 0.7,
							pct: 35,
							resetAt: "2026-12-10T15:00:00Z",
							esgotado: false,
						},
					],
				},
				payg: null,
			},
			rateLimits: null,
			quotaIcon: {
				outerPct: 60,
				outerTone: "normal",
				outerTrackTone: "neutral",
				innerPct: 35,
				innerTone: "normal",
				innerTrackTone: "neutral",
				showExclamation: false,
				offline: false,
			},
			stale: false,
			error: null,
		};
		let saved = false;
		let refreshes = 0;
		let rateTests = 0;
		Object.defineProperty(window, "__TAURI_INTERNALS__", {
			value: {
				transformCallback: () => 1,
				invoke: async (command: string, args?: Record<string, unknown>) => {
					switch (command) {
						case "list_agents":
						case "list_ssh_environments":
						case "get_codex_accounts":
						case "refresh_all_codex_account_quotas":
							return [];
						case "get_claude_switcher_state":
							return {
								accounts: [],
								activeAccountId: null,
								sshImport: false,
								desktopRunning: false,
								lastSwitchAt: null,
							};
						case "get_platon_accounts":
							return saved ? [account] : [];
						case "add_platon_account": {
							const credential = args?.credential as
								| { kind?: string; variableName?: string }
								| undefined;
							if (
								credential?.kind !== "environment" ||
								credential.variableName !== "PLATON_LLM_KEY"
							) {
								throw new Error("Expected the Platon environment reference");
							}
							saved = true;
							return account;
						}
						case "refresh_platon_account":
							refreshes += 1;
							if (refreshes === 1) {
								return { ...account, stale: true, error: "Could not refresh" };
							}
							return account;
						case "remove_platon_account":
							saved = false;
							return null;
						case "test_platon_rate_limits":
							rateTests += 1;
							document.documentElement.dataset.platonRateTests =
								String(rateTests);
							return {
								sampledAt: "2026-12-04T15:00:00Z",
								modelsAvailable: true,
								publicFreeModelsAvailable: true,
								inferenceAttempted: true,
								inferenceSucceeded: true,
								limits: {
									requestsLimit: 200,
									requestsRemaining: 190,
									tokensLimit: null,
									tokensRemaining: null,
									maxParallelRequestsLimit: 40,
									maxParallelRequestsRemaining: null,
								},
							};
						default:
							return null;
					}
				},
			},
		});
	});

	await page.goto("/");
	await page.getByRole("link", { name: "Coding plans", exact: true }).click();
	await page
		.getByRole("button", { name: "All providers", exact: true })
		.click();
	await page.getByRole("button", { name: "Add account" }).click();
	await page
		.getByRole("dialog", { name: "Choose provider" })
		.getByRole("button", { name: "Platon", exact: true })
		.click();
	const dialog = page.getByRole("dialog", { name: "Add Platon account" });
	await expect(
		dialog.getByRole("textbox", { name: "Environment variable" }),
	).toHaveValue("PLATON_LLM_KEY");
	await dialog
		.getByRole("button", { name: "Add account", exact: true })
		.click();
	const card = page.getByRole("article", { name: "Development plan" });
	const autoQuota = card.getByRole("group", { name: "Automatic models, 7d" });
	const namedQuota = card.getByRole("group", { name: "Named models, 7d" });
	await expect(autoQuota).toContainText("60% used");
	await expect(namedQuota).toContainText("35% used");
	await expect(namedQuota.locator('[data-slot="progress"]')).toBeVisible();
	await expect(card.getByText("Total spend")).toHaveCount(0);
	await expect(
		card.getByRole("button", { name: /test rate limits|remove/i }),
	).toHaveCount(0);
	await page.screenshot({
		path: testInfo.outputPath("platon-overview.png"),
		animations: "disabled",
	});
	await page.setViewportSize({ width: 900, height: 800 });
	await page
		.locator("html")
		.evaluate((element) => element.classList.remove("dark"));
	await page.screenshot({
		path: testInfo.outputPath("platon-overview-light.png"),
		animations: "disabled",
	});
	expect(
		await page.evaluate(() => document.documentElement.scrollWidth),
	).toBeLessThanOrEqual(900);

	await page
		.getByRole("button", { name: "Refresh quotas", exact: true })
		.click();
	await expect(card.getByText(/could not refresh/i)).toBeVisible();
	await expect(autoQuota).toContainText("60% used");

	await page.getByRole("button", { name: "Platon", exact: true }).click();
	await expect(
		page.getByRole("heading", { name: "Claude", exact: true }),
	).toBeHidden();
	await card
		.getByRole("button", { name: "Refresh quota for Development plan" })
		.click();
	await expect(card.getByText(/could not refresh/i)).toBeHidden();
	await expect(card).toContainText("60% used");
	await expect(card).toContainText(/600(?:[.,]00)? credits/i);
	const rateTest = card.getByRole("button", {
		name: /Test rate limits/,
	});
	const confirmation = page.getByRole("alertdialog", {
		name: "Test rate limits",
	});
	await rateTest.click();
	await confirmation.getByRole("button", { name: "Cancel" }).click();
	await expect(page.locator("html")).not.toHaveAttribute(
		"data-platon-rate-tests",
	);
	await rateTest.click();
	await confirmation.getByRole("button", { name: "Test rate limits" }).click();
	await expect(card).toContainText("RPM");
	await expect(card).toContainText("200");
	await expect(card).toContainText("Unavailable");
	await expect(page.locator("html")).toHaveAttribute(
		"data-platon-rate-tests",
		"1",
	);
	// A toast fading out behind a newer one has a transient, low contrast.
	await page.waitForFunction(() =>
		document
			.getAnimations()
			.every(
				(animation) =>
					animation.playState !== "running" ||
					animation.effect?.getComputedTiming().endTime ===
						Number.POSITIVE_INFINITY,
			),
	);
	const { violations } = await new AxeBuilder({ page })
		.withTags(["wcag2a", "wcag2aa"])
		.analyze();
	expect(
		violations.filter(
			({ impact }) => impact === "critical" || impact === "serious",
		),
	).toEqual([]);
	await card.getByRole("button", { name: "Remove Development plan" }).click();
	await page
		.getByRole("alertdialog", { name: "Remove Platon account?" })
		.getByRole("button", { name: "Remove account" })
		.click();
	await expect(card).toHaveCount(0);
});
