import { expect, test } from "@playwright/test";

test("skips workspace navigation by keyboard in a compact window", async ({
	page,
}) => {
	await page.setViewportSize({ width: 375, height: 667 });
	await page.goto("/");
	await expect(
		page.getByRole("heading", { name: "Local agents", level: 1 }),
	).toBeVisible();
	await page.keyboard.press("Tab");
	await expect(
		page.getByRole("button", { name: "Skip to content" }),
	).toBeFocused();
	await page.keyboard.press("Enter");
	await expect(page.getByRole("main")).toBeFocused();
	expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBe(
		375,
	);
});

for (const width of [1200, 900]) {
	test(`keeps a long configuration path readable at ${width}px`, async ({
		page,
	}) => {
		const configPath = `/home/demo/${"nested-folder".repeat(35)}/.claude`;
		await page.setViewportSize({ width, height: width === 1200 ? 800 : 600 });
		await page.addInitScript((path) => {
			Object.defineProperty(window, "__TAURI_INTERNALS__", {
				value: {
					invoke: async (command: string) =>
						command === "list_ssh_environments"
							? []
							: [
									{
										kind: "claude-code",
										name: "Claude Code",
										detection: { status: "detected", path },
									},
								],
				},
			});
		}, configPath);
		await page.goto("/");
		const row = page
			.getByRole("table", { name: "Agent inventory" })
			.locator("tbody tr");
		await expect(row.getByText("Detected", { exact: true })).toBeVisible();
		const path = row.getByText(configPath, { exact: true });
		await expect(path).toBeVisible();
		expect(
			await path.evaluate((node) => Array.from(node.getClientRects()).length),
		).toBeGreaterThan(1);
		expect(
			await page.evaluate(() => document.documentElement.scrollWidth),
		).toBeLessThanOrEqual(width);
	});
}

for (const desktop of [false, true]) {
	test(`centers global search in the ${desktop ? "desktop" : "web"} window`, async ({
		page,
	}) => {
		if (desktop) {
			await page.addInitScript(() => {
				Object.defineProperty(window, "__TAURI_INTERNALS__", {
					value: { invoke: async () => [] },
				});
			});
		}
		for (const width of [900, 375]) {
			await page.setViewportSize({ width, height: 667 });
			await page.goto("/");
			const search = page.getByRole("button", { name: /^Search/ });
			await expect(search).toBeVisible();
			const centerOffset = () =>
				search.evaluate((element) => {
					const { left, width } = element.getBoundingClientRect();
					return Math.abs(
						left + width / 2 - document.documentElement.clientWidth / 2,
					);
				});
			await expect.poll(centerOffset).toBeLessThanOrEqual(1);
			if (width >= 768) {
				await page.getByRole("button", { name: "Collapse sidebar" }).click();
				await expect.poll(centerOffset).toBeLessThanOrEqual(1);
			}
		}
	});
}

test("opens the palette by button and shortcut and restores focus on Escape", async ({
	page,
}) => {
	await page.goto("/");
	const trigger = page.getByRole("button", { name: /Search/ });
	const dialog = page.getByRole("dialog", { name: "Command palette" });
	await trigger.click();
	await expect(dialog.getByRole("combobox")).toBeFocused();
	await page.keyboard.press("Escape");
	await expect(dialog).toBeHidden();
	await expect(trigger).toBeFocused();

	await trigger.focus();
	await page.keyboard.press("Control+k");
	await expect(dialog.getByRole("combobox")).toBeFocused();
	await page.keyboard.press("Escape");
	await expect(trigger).toBeFocused();
});

test("shows the sample diff alongside the editor in a wide window", async ({
	page,
}) => {
	await page.setViewportSize({ width: 1200, height: 800 });
	await page.goto("/");
	await page.getByRole("link", { name: "Diff demo" }).click();
	await expect(page.getByText(/Local files are never modified/)).toBeVisible();
	await expect(
		page.getByRole("textbox", { name: "Sample editor" }),
	).toBeVisible();
	await expect(
		page.getByRole("region", { name: "Changes from original" }),
	).toBeVisible();
	await expect(page.getByRole("button", { name: /save|sync/i })).toHaveCount(0);
});

test("switches diff tabs by keyboard in the read-only sample diff", async ({
	page,
}) => {
	await page.setViewportSize({ width: 900, height: 600 });
	await page.goto("/#/demo");
	const editorTab = page.getByRole("tab", { name: "Sample editor" });
	const diffTab = page.getByRole("tab", { name: "Changes from original" });
	const editor = page.getByRole("textbox", { name: "Sample editor" });
	// The demo is a read-only showcase: fixed sample, no reset/edit affordance.
	await expect(editor).toContainText("/home/demo");
	await expect(page.getByRole("button", { name: "Reset sample" })).toHaveCount(
		0,
	);
	await expect(
		editor.evaluate((el) =>
			el.getAttribute("aria-readonly") === "true"
				? true
				: el.querySelector(".cm-content")?.getAttribute("contenteditable") ===
					"false",
		),
	).resolves.toBe(true);
	await editorTab.focus();
	await page.keyboard.press("ArrowRight");
	await expect(diffTab).toBeFocused();
	await expect(diffTab).toHaveAttribute("aria-selected", "true");
	await expect(editor).toBeHidden();
	await expect(
		page
			.getByRole("region", { name: "Changes from original" })
			.getByText(/\/home\/demo/)
			.first(),
	).toBeVisible();
	await page.keyboard.press("ArrowLeft");
	await expect(editor).toBeVisible();
	await expect(editor).toContainText("/home/demo");
});

test("filters settings by search and recovers from no results", async ({
	page,
}) => {
	await page.goto("/#/");
	await page.getByRole("button", { name: "Settings", exact: true }).click();
	const dialog = page.getByRole("dialog", { name: "Settings" });
	const search = dialog.getByRole("searchbox", { name: "Search settings" });
	await search.fill("quota");
	await expect(dialog.getByText("Show quota as")).toBeVisible();
	await expect(dialog.getByRole("button", { name: /Theme:/ })).toBeHidden();
	await search.fill("no matching setting");
	await expect(dialog.getByText("No settings found.")).toBeVisible();
	await search.clear();
	await expect(dialog.getByRole("button", { name: /Theme:/ })).toBeVisible();
});

test("rebinds app shortcuts and suspends them in settings", async ({
	page,
}) => {
	await page.goto("/#/");
	await page.getByRole("button", { name: "Settings", exact: true }).click();
	const dialog = page.getByRole("dialog", { name: "Settings" });
	await page.keyboard.press("Control+k");
	await expect(
		page.getByRole("dialog", { name: "Command palette" }),
	).toHaveCount(0);
	await dialog.getByRole("button", { name: "Shortcuts" }).click();
	const row = dialog.getByText("Open command palette").locator("..");
	await row.getByRole("button").first().click();
	await page.keyboard.press("Control+Shift+y");
	await page.keyboard.press("Enter");
	await expect(row.getByRole("button").first()).toContainText("Y");
	await page.reload();
	await expect(
		page.getByRole("button", { name: "Settings", exact: true }),
	).toBeVisible();
	await page.keyboard.press("Control+Shift+y");
	await expect(
		page.getByRole("dialog", { name: "Command palette" }),
	).toBeVisible();
});

test("opens settings with the default shortcut and lists it for customization", async ({
	page,
}) => {
	await page.goto("/#/");
	await expect(
		page.getByRole("button", { name: "Settings", exact: true }),
	).toBeVisible();
	await page.keyboard.press("Control+Comma");
	const dialog = page.getByRole("dialog", { name: "Settings" });
	await expect(dialog).toBeVisible();
	await dialog.getByRole("button", { name: "Shortcuts" }).click();
	await expect(
		dialog.getByText("Open settings", { exact: true }),
	).toBeVisible();
});

test("does not scroll the whole app from the desktop title bar", async ({
	page,
}) => {
	await page.addInitScript(() => {
		Object.defineProperty(window, "__TAURI_INTERNALS__", {
			value: { invoke: async () => [] },
		});
	});
	await page.setViewportSize({ width: 1200, height: 800 });
	await page.goto("/#/accounts/claude");
	const titleBar = page.getByTestId("desktop-title-bar");
	await expect(titleBar).toBeVisible();
	const titleBarBox = await titleBar.boundingBox();
	if (!titleBarBox) throw new Error("Desktop title bar must be visible");
	const metrics = await page.evaluate(() => {
		const root = document.documentElement;
		const body = document.body;
		return {
			shellClass: root.classList.contains("desktop-app-shell"),
			htmlOverflow: getComputedStyle(root).overflowY,
			bodyOverflow: getComputedStyle(body).overflowY,
			docScrollHeight: root.scrollHeight,
			innerHeight: window.innerHeight,
		};
	});
	expect(metrics.shellClass).toBe(true);
	expect(metrics.htmlOverflow).toBe("hidden");
	expect(metrics.bodyOverflow).toBe("hidden");
	expect(metrics.docScrollHeight).toBeLessThanOrEqual(metrics.innerHeight);
	await page.mouse.move(
		titleBarBox.x + titleBarBox.width / 2,
		titleBarBox.y + titleBarBox.height / 2,
	);
	await page.mouse.wheel(0, 1200);
	await page.mouse.wheel(0, -1200);
	expect(await page.evaluate(() => window.scrollY)).toBe(0);
	expect(
		await titleBar.evaluate((node) => node.getBoundingClientRect().top),
	).toBe(0);
});

test("opens settings directly from the sidebar", async ({ page }) => {
	await page.goto("/#/");
	await page.getByRole("button", { name: "Settings", exact: true }).click();
	await expect(page.getByRole("dialog", { name: "Settings" })).toBeVisible();
});

test("shows one settings section at a time", async ({ page }) => {
	await page.goto("/#/");
	await page.getByRole("button", { name: "Settings", exact: true }).click();
	const dialog = page.getByRole("dialog", { name: "Settings" });
	await expect(dialog.getByRole("button", { name: /Theme:/ })).toBeVisible();
	await expect(dialog.getByText("Show quota as")).toBeHidden();
	await dialog.getByRole("button", { name: "Quota display" }).click();
	await expect(dialog.getByText("Show quota as")).toBeVisible();
	await expect(dialog.getByRole("button", { name: /Theme:/ })).toBeHidden();
});
