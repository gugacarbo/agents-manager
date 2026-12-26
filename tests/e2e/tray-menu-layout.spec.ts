import { expect, type Page, test } from "@playwright/test";

const QUOTA_ICON = {
	outerPct: 0,
	outerTone: "normal",
	outerTrackTone: "neutral",
	innerPct: 0,
	innerTone: "normal",
	innerTrackTone: "neutral",
	showExclamation: false,
	offline: false,
};

async function openTray(page: Page, accountCount: number, monitor = false) {
	await page.setViewportSize({ width: 360, height: 400 });
	const accounts = Array.from({ length: accountCount }, (_, index) => ({
		uuid: `acct-${index}`,
		orgUuid: `org-${index}`,
		displayName: `Account ${index}`,
		email: `account-${index}@example.com`,
		plan: "pro",
		active: index === 0,
		usage: {
			session: 20,
			sessionReset: null,
			weekly: 80,
			weeklyReset: null,
			checkedAt: new Date().toISOString(),
		},
		problem: null,
		quotaIcon: QUOTA_ICON,
	}));
	await page.addInitScript(
		({ accounts, monitor }) => {
			localStorage.setItem("app-language", "en");
			localStorage.setItem(
				"coding-plans-favorite-accounts",
				JSON.stringify(accounts.map((account) => `claude:${account.uuid}`)),
			);
			const switcherState = {
				accounts,
				activeAccountId: "acct-0",
				sshImport: false,
				lastSwitchAt: null,
				desktopRunning: true,
				persistFailed: false,
			};
			const trayIconState = {
				primaryAccountKey: "claude:acct-0",
				effectivePrimaryAccountKey: "claude:acct-0",
				extrasExpanded: false,
				canExpandExtras: true,
				monitorIconsExpanded: monitor,
				canExpandMonitorIcons: true,
			};
			Object.assign(window, {
				__TAURI_EVENT_PLUGIN_INTERNALS__: { unregisterListener: () => {} },
			});
			Object.defineProperty(window, "__TAURI_INTERNALS__", {
				value: {
					transformCallback: () => 1,
					invoke: async (command: string) => {
						if (/tray_icon_state|sync_tray_(favorites|monitor)/.test(command))
							return trayIconState;
						if (/claude_(switcher_state|desktop_quotas)/.test(command))
							return switcherState;
						if (command === "get_system_metrics")
							return {
								cpu: null,
								ram: null,
								swap: null,
								gpu: null,
								network: null,
								storage: null,
								power: null,
							};
						return null;
					},
				},
			});
		},
		{ accounts, monitor },
	);
	await page.goto("/#/tray-menu");
	await expect(page.getByText("Account 0", { exact: true })).toBeVisible();
}

for (const accountCount of [2, 4]) {
	test(`tray with ${accountCount} accounts scrolls and keeps Quit clickable`, async ({
		page,
	}) => {
		await openTray(page, accountCount);
		const main = page.getByRole("main");
		const mainBox = await main.boundingBox();
		const footerBox = await page.locator("footer").boundingBox();
		if (!mainBox || !footerBox) throw new Error("tray not rendered");
		expect(mainBox.y + mainBox.height).toBeLessThanOrEqual(footerBox.y + 0.5);

		await main.hover();
		await page.mouse.wheel(0, 5000);
		await expect(page.getByText("Showing quota used")).toBeInViewport();

		// A real click fails when another element covers the button.
		await page.getByRole("button", { name: "Quit" }).click({ timeout: 2000 });
		await expect(
			page.getByRole("button", { name: "Confirm quit" }),
		).toBeVisible();
	});
}

test("tray keeps controls and quota bars usable with text at 200%", async ({
	page,
}) => {
	await openTray(page, 2);
	await page.addStyleTag({ content: "html { font-size: 200%; }" });
	const main = page.getByRole("main");
	const refresh = page.getByRole("button", { name: "Refresh quotas" });
	await expect(refresh).toBeInViewport({ ratio: 1 });
	const barWidth = await page
		.locator("main [data-slot=progress]")
		.first()
		.evaluate((bar) => bar.getBoundingClientRect().width);
	expect(barWidth).toBeGreaterThan(60);
	const mainHeight = await main.evaluate((element) => element.clientHeight);
	expect(mainHeight).toBeGreaterThan(150);
	const overflow = await main.evaluate(
		(element) => element.scrollWidth - element.clientWidth,
	);
	expect(overflow).toBeLessThanOrEqual(0);
});

test("tray readings take one tab stop per group", async ({ page }) => {
	await openTray(page, 1, true);
	const quotas = page.getByRole("group", { name: /^5h session: 20% used/ });
	await quotas.focus();
	await expect(page.getByRole("tooltip")).toContainText("7d week 80%");
	await page.keyboard.press("Tab");
	await expect(page.getByRole("group", { name: /^CPU/ })).toBeFocused();
	await page.keyboard.press("ArrowRight");
	await expect(page.getByRole("group", { name: /^RAM/ })).toBeFocused();
	await page.keyboard.press("Tab");
	await expect(page.getByRole("button", { name: "Quit" })).toBeFocused();
});
