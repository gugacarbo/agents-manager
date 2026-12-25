import { describe, expect, it } from "vitest";
import {
	isForbiddenFeatureImport,
	isForbiddenTauriImport,
	isTrayEntryDeepImport,
} from "./check-feature-boundaries";

describe("isForbiddenTauriImport", () => {
	it.each([
		"@tauri-apps/api",
		"@tauri-apps/api/core",
		"@tauri-apps/api/window",
		"@tauri-apps/api/event",
		"@tauri-apps/api/app",
		"@tauri-apps/plugin-process",
		"@tauri-apps/plugin-updater",
		"@tauri-apps/plugin-autostart",
	])("forbids %s in feature code", (specifier) => {
		expect(
			isForbiddenTauriImport(specifier, "src/features/library/LibraryPage.tsx"),
		).toBe(true);
	});

	it("allows the closed legacy window-import allowlist", () => {
		expect(
			isForbiddenTauriImport("@tauri-apps/api/window", "src/App.tsx"),
		).toBe(false);
		expect(
			isForbiddenTauriImport(
				"@tauri-apps/api/window",
				"src/components/shell/DesktopTitleBar.tsx",
			),
		).toBe(false);
		// Non-window specifiers are not covered by the legacy allowance.
		expect(isForbiddenTauriImport("@tauri-apps/api/event", "src/App.tsx")).toBe(
			true,
		);
	});

	it("allows tauri mocks in test and story files", () => {
		expect(
			isForbiddenTauriImport(
				"@tauri-apps/api/mocks",
				"src/features/library/LibraryPage.test.tsx",
			),
		).toBe(false);
		expect(
			isForbiddenTauriImport(
				"@tauri-apps/api/window",
				"src/components/shell/DesktopTitleBar.stories.tsx",
			),
		).toBe(false);
	});

	it("ignores non-tauri specifiers", () => {
		expect(isForbiddenTauriImport("react", "src/features/x/X.tsx")).toBe(false);
		expect(isForbiddenTauriImport("@/lib/ipc/tray", "src/App.tsx")).toBe(false);
	});
});

describe("isForbiddenFeatureImport", () => {
	it.each([
		["@/features/environments", "src/components/shell/Menu.tsx"],
		["../../features/environments", "src/components/shell/Menu.tsx"],
		["@/features/mcps", "src/lib/hooks/use-thing.ts"],
	])("forbids %s in %s", (specifier, file) => {
		expect(isForbiddenFeatureImport(specifier, file)).toBe(true);
	});

	it.each([
		["@/features/environments", "src/router.tsx"],
		["@/features/mcps", "src/features/configs/Page.tsx"],
		["@/components/ui/button", "src/components/shell/Menu.tsx"],
	])("allows %s in %s", (specifier, file) => {
		expect(isForbiddenFeatureImport(specifier, file)).toBe(false);
	});
});

describe("isTrayEntryDeepImport", () => {
	it("allows only the tray window entry deep import from the app shell", () => {
		expect(
			isTrayEntryDeepImport(
				"@/features/claude-accounts/TrayMenuView",
				"src/App.tsx",
			),
		).toBe(true);
		expect(
			isTrayEntryDeepImport(
				"@/features/claude-accounts/TrayMenuView",
				"src/router.tsx",
			),
		).toBe(false);
		expect(
			isTrayEntryDeepImport(
				"@/features/claude-accounts/use-claude-accounts",
				"src/App.tsx",
			),
		).toBe(false);
	});
});
