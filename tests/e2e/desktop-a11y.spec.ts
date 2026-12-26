import AxeBuilder from "@axe-core/playwright";
import { expect, type Page, test } from "@playwright/test";

// Desktop-only routes render only when the Tauri runtime is present, so each
// test installs the same IPC stub the other desktop specs use.
async function installTauriStub(page: Page, monitorIconsExpanded: boolean) {
	await page.addInitScript(
		({ expanded }) => {
			localStorage.setItem("agents-manager-theme", "light");
			const trayIconState = {
				primaryAccountKey: null,
				effectivePrimaryAccountKey: null,
				extrasExpanded: false,
				canExpandExtras: false,
				monitorIconsExpanded: expanded,
				canExpandMonitorIcons: true,
			};
			const switcherState = {
				accounts: [],
				activeAccountId: null,
				sshImport: false,
				lastSwitchAt: null,
				desktopRunning: false,
				persistFailed: false,
			};
			Object.defineProperty(window, "__TAURI_INTERNALS__", {
				value: {
					transformCallback: () => 1,
					invoke: async (command: string) => {
						switch (command) {
							case "list_agents":
							case "list_ssh_environments":
							case "get_codex_accounts":
							case "get_platon_accounts":
							case "get_meta_accounts":
							case "get_openrouter_accounts":
								return [];
							case "get_claude_switcher_state":
								return switcherState;
							case "get_tray_icon_state":
								return trayIconState;
							default:
								return null;
						}
					},
				},
			});
		},
		{ expanded: monitorIconsExpanded },
	);
}

async function expectNoBlockingA11yViolations(page: Page, label: string) {
	const results = await new AxeBuilder({ page })
		.withTags(["wcag2a", "wcag2aa"])
		.analyze();
	const blocking = results.violations.filter(
		(violation) =>
			violation.impact === "critical" || violation.impact === "serious",
	);
	expect(
		blocking.map((violation) => `${violation.id}: ${violation.help}`),
		`Expected no critical or serious axe violations on ${label}`,
	).toEqual([]);
}

test("accounts page passes wcag2a/wcag2aa checks in the desktop shell", async ({
	page,
}) => {
	await page.setViewportSize({ width: 1280, height: 800 });
	await installTauriStub(page, false);
	await page.goto("/#/accounts");
	await expect(
		page.getByRole("heading", { name: "Coding plans", level: 1 }),
	).toBeVisible();
	await expectNoBlockingA11yViolations(page, "/accounts at 1280x800");
});

test("system monitor page passes wcag2a/wcag2aa checks in the desktop shell", async ({
	page,
}) => {
	await page.setViewportSize({ width: 1280, height: 800 });
	await installTauriStub(page, false);
	await page.goto("/#/system-monitor");
	await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
	await expectNoBlockingA11yViolations(page, "/system-monitor at 1280x800");
});

test("tray menu with system monitor sensors passes wcag2a/wcag2aa checks", async ({
	page,
}) => {
	await page.setViewportSize({ width: 360, height: 640 });
	await installTauriStub(page, true);
	await page.goto("/#/tray-menu");
	await expect(
		page.getByRole("button", {
			name: "Monitor: hide enabled system monitor sensors",
		}),
	).toBeVisible();
	await expect(page.getByRole("button", { name: "Quit" })).toBeVisible();
	await expectNoBlockingA11yViolations(page, "tray menu with monitor on");
});

test("title bar breadcrumbs navigate while the rest of the bar drags", async ({
	page,
}) => {
	await page.setViewportSize({ width: 1280, height: 800 });
	await installTauriStub(page, false);
	await page.goto("/#/accounts");
	const bar = page.getByTestId("desktop-title-bar");
	// The text of the current page lets the pointer through to the drag region.
	const current = bar.getByText("Coding plans", { exact: true });
	const box = await current.boundingBox();
	if (!box) throw new Error("breadcrumb not rendered");
	const dragsUnderCurrent = await page.evaluate(
		([x, y]) =>
			document.elementFromPoint(x, y)?.hasAttribute("data-tauri-drag-region"),
		[box.x + box.width / 2, box.y + box.height / 2] as const,
	);
	expect(dragsUnderCurrent).toBe(true);
	await bar.getByRole("link", { name: "Workspace" }).click();
	await expect(page).toHaveURL(/#\/$/);
});
