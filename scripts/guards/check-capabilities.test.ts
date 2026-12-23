import { describe, expect, it } from "vitest";
import {
	checkCapabilityPermissions,
	checkCapabilityTrayMenu,
	checkCapabilityWindowSplit,
} from "./check-capabilities";

describe("checkCapabilityPermissions", () => {
	it("accepts the granular allowlisted permissions", () => {
		expect(
			checkCapabilityPermissions("src-tauri/capabilities/main.json", {
				identifier: "main",
				windows: ["main"],
				permissions: [
					"core:app:allow-version",
					"core:event:allow-listen",
					"process:allow-restart",
					"updater:allow-download-and-install",
				],
			}),
		).toEqual([]);
	});

	it("rejects :default bundles (including autostart:default)", () => {
		for (const permission of [
			"core:default",
			"process:default",
			"updater:default",
			"autostart:default",
		]) {
			const violations = checkCapabilityPermissions("cap.json", {
				identifier: "main",
				permissions: [permission],
			});
			expect(violations).toHaveLength(1);
			expect(violations[0]).toContain(permission);
		}
	});

	it("rejects permissions outside the allowlist (fs/shell escape hatches)", () => {
		for (const permission of [
			"fs:allow-read-text-file",
			"shell:allow-execute",
			"opener:allow-open-url",
			"dialog:allow-save",
			"http:default",
			"core:window:allow-set-title",
		]) {
			const violations = checkCapabilityPermissions("cap.json", {
				identifier: "main",
				permissions: [permission],
			});
			expect(violations).toHaveLength(1);
			expect(violations[0]).toContain(permission);
		}
	});
});

describe("remote origins and tray-menu plugin grants", () => {
	it("rejects any remote origin", () => {
		const violations = checkCapabilityPermissions("cap.json", {
			identifier: "main",
			remote: { urls: ["https://example.com"] },
			permissions: ["core:app:allow-version"],
		});
		expect(violations).toHaveLength(1);
		expect(violations[0]).toContain("remote");
	});

	it("accepts the minimal tray-menu and rejects plugin permissions there", () => {
		const minimal = {
			relPath: "tray-menu.json",
			capability: {
				identifier: "tray-menu",
				windows: ["tray-menu"],
				permissions: ["core:event:allow-listen"],
			},
		};
		expect(checkCapabilityTrayMenu([minimal])).toEqual([]);
		const withPlugins = {
			relPath: "tray-menu.json",
			capability: {
				...minimal.capability,
				permissions: ["process:allow-restart", "updater:allow-check"],
			},
		};
		expect(checkCapabilityTrayMenu([withPlugins])).toHaveLength(2);
	});
});

describe("checkCapabilityWindowSplit", () => {
	it("accepts one capability per window", () => {
		expect(
			checkCapabilityWindowSplit([
				{
					relPath: "main.json",
					capability: { identifier: "main", windows: ["main"] },
				},
				{
					relPath: "tray-menu.json",
					capability: { identifier: "tray-menu", windows: ["tray-menu"] },
				},
			]),
		).toEqual([]);
	});

	it("rejects a window granted by two capabilities and missing identifiers", () => {
		const violations = checkCapabilityWindowSplit([
			{ relPath: "a.json", capability: { identifier: "a", windows: ["main"] } },
			{ relPath: "b.json", capability: { windows: ["main", "tray-menu"] } },
		]);
		expect(violations.length).toBeGreaterThanOrEqual(2);
	});
});

describe("wildcard windows", () => {
	it('rejects "windows": ["*"] so the tray gets no main-window permissions', () => {
		const violations = checkCapabilityWindowSplit([
			{
				relPath: "src-tauri/capabilities/main.json",
				capability: { identifier: "main", windows: ["*"] },
			},
		]);
		expect(violations.join("\n")).toMatch(/window pattern "\*" is forbidden/);
	});
});
