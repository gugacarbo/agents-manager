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
		await page
			.getByRole("link", { name: "Codex accounts", exact: true })
			.click();
		await expect(
			page.getByRole("heading", { name: "Codex accounts", level: 1 }),
		).toBeVisible();
		await page.getByRole("button", { name: "Add account" }).click();
		await expect(page.getByText("demo@example.com")).toBeVisible();
		await expect(
			page.getByText("63% remaining", { exact: false }),
		).toBeVisible();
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
		await page.screenshot({ path: testInfo.outputPath("codex-accounts.png") });
	});
}
