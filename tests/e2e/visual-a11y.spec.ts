import AxeBuilder from "@axe-core/playwright";
import { expect, type Page, test } from "@playwright/test";

const THEME_STORAGE_KEY = "agents-manager-theme";

const ROUTES = [
	{ name: "agents", path: "/", heading: "Local agents" },
	{ name: "projects", path: "/projects", heading: "Projects" },
	{ name: "library", path: "/library", heading: "Library" },
	{ name: "mcps", path: "/mcps", heading: "MCPs" },
	{ name: "diff-demo", path: "/demo", heading: "Diff demo" },
	{ name: "agent-configs", path: "/agents/codex", heading: "Codex · Global" },
	{
		name: "project-agent-configs",
		path: "/projects/demo/agents/codex",
		heading: "Codex · Project",
	},
] as const;

// Intentionally excluded: /accounts, /accounts/claude, /accounts/codex and
// /system-monitor are desktop-only — `requireDesktop` in src/router.tsx
// redirects them to "/" in the web (non-Tauri) harness, so they never render
// here (only the redirected agents page would be scanned). /library has no
// such guard and renders in the web harness, so it stays in the sweep.

const THEMES = ["light", "dark"] as const;

type Theme = (typeof THEMES)[number];

interface AxeViolationSummary {
	id: string;
	impact?: string | null | undefined;
	help: string;
	helpUrl: string;
	nodes: {
		target: unknown[];
		failureSummary?: string;
	}[];
}

function formatViolations(violations: AxeViolationSummary[]): string {
	return violations
		.map((violation) => {
			const nodes = violation.nodes
				.map(
					(node) =>
						`  - target: ${JSON.stringify(node.target)}${
							node.failureSummary ? `\n    ${node.failureSummary}` : ""
						}`,
				)
				.join("\n");
			return `[${violation.impact ?? "unknown"}] ${violation.id}: ${violation.help} (${violation.helpUrl})\n${nodes}`;
		})
		.join("\n\n");
}

async function applyTheme(page: Page, theme: Theme) {
	await page.addInitScript(
		({ key, value }) => {
			window.localStorage.setItem(key, value);
		},
		{ key: THEME_STORAGE_KEY, value: theme },
	);
}

async function assertNoBlockingA11yViolations(
	page: Page,
	contextLabel: string,
) {
	const results = await new AxeBuilder({ page })
		.withTags(["wcag2a", "wcag2aa"])
		.analyze();
	const blocking = results.violations.filter(
		(violation) =>
			violation.impact === "critical" || violation.impact === "serious",
	);
	expect(
		blocking,
		`Expected no critical or serious axe violations on ${contextLabel}, found:\n${formatViolations(blocking)}`,
	).toEqual([]);
}

for (const route of ROUTES) {
	for (const theme of THEMES) {
		test(`${route.name} (${theme}) passes layout overflow and wcag2a/wcag2aa checks at 1280x800`, async ({
			page,
		}, testInfo) => {
			await page.setViewportSize({ width: 1280, height: 800 });
			await applyTheme(page, theme);
			await page.goto(`/#${route.path}`);

			const root = page.locator("html");
			if (theme === "dark") {
				await expect(root).toHaveClass(/\bdark\b/);
			} else {
				await expect(root).not.toHaveClass(/\bdark\b/);
			}

			await expect(
				page.getByRole("heading", { name: route.heading, level: 1 }),
			).toBeVisible();

			const scrollWidth = await page.evaluate(
				() => document.documentElement.scrollWidth,
			);
			expect(
				scrollWidth,
				`Expected zero horizontal overflow on ${route.name} (${theme}) at 1280px`,
			).toBeLessThanOrEqual(1280);

			await assertNoBlockingA11yViolations(
				page,
				`${route.name} (${theme}) at 1280x800`,
			);

			const screenshot = await page.screenshot({ fullPage: true });
			await testInfo.attach(`${route.name}-${theme}`, {
				body: screenshot,
				contentType: "image/png",
			});
		});
	}
}

test("agents (dark) passes layout overflow and wcag2a/wcag2aa checks at compact 900x700 viewport", async ({
	page,
}) => {
	await page.setViewportSize({ width: 900, height: 700 });
	await applyTheme(page, "dark");
	await page.goto("/#/");

	await expect(page.locator("html")).toHaveClass(/\bdark\b/);
	await expect(
		page.getByRole("heading", { name: "Local agents", level: 1 }),
	).toBeVisible();

	const scrollWidth = await page.evaluate(
		() => document.documentElement.scrollWidth,
	);
	expect(
		scrollWidth,
		"Expected zero horizontal overflow on agents (dark) at 900px",
	).toBeLessThanOrEqual(900);

	await assertNoBlockingA11yViolations(page, "agents (dark) at 900x700");
});

for (const theme of THEMES) {
	test(`settings dialog (${theme}) remains accessible in a narrow window`, async ({
		page,
	}) => {
		await page.setViewportSize({ width: 480, height: 600 });
		await applyTheme(page, theme);
		await page.goto("/#/");
		await page.getByRole("button", { name: "Settings", exact: true }).click();
		const dialog = page.getByRole("dialog", { name: "Settings" });
		await expect(dialog).toBeVisible();
		const bounds = await dialog.boundingBox();
		expect(bounds).not.toBeNull();
		expect(bounds?.x).toBeGreaterThanOrEqual(0);
		expect((bounds?.x ?? 0) + (bounds?.width ?? 0)).toBeLessThanOrEqual(480);
		await assertNoBlockingA11yViolations(page, `settings (${theme})`);
		await page.keyboard.press("Escape");
		await expect(dialog).toBeHidden();
	});
}

test("settings dialog has a bounded width on a wide window", async ({
	page,
}) => {
	await page.setViewportSize({ width: 1600, height: 900 });
	await page.goto("/");
	await page.getByRole("button", { name: "Settings", exact: true }).click();
	const dialog = page.getByRole("dialog", { name: "Settings" });
	await expect(dialog).toBeVisible();
	const bounds = await dialog.boundingBox();
	expect(bounds?.width).toBeGreaterThan(1200);
	expect(bounds?.width).toBeLessThanOrEqual(1360);
});
