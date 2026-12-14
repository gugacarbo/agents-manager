import { describe, expect, it } from "vitest";
import {
	canonicalizeShortcut,
	captureShortcutFromKeyEvent,
	formatShortcutParts,
	matchesShortcut,
	shortcutsConflict,
	shouldIgnoreTrayShortcut,
} from "./shortcut";

describe("shortcut utilities", () => {
	it("ignores modifier-only keydown events", () => {
		expect(
			captureShortcutFromKeyEvent({
				key: "Control",
				ctrlKey: true,
				altKey: false,
				shiftKey: false,
				metaKey: false,
			}),
		).toBeNull();
	});

	it("normalizes modifiers and primary keys into canonical order", () => {
		expect(
			captureShortcutFromKeyEvent({
				key: "a",
				code: "KeyA",
				ctrlKey: true,
				altKey: false,
				shiftKey: true,
				metaKey: false,
			}),
		).toEqual({ shortcut: "Ctrl+Shift+A" });

		expect(
			captureShortcutFromKeyEvent({
				key: " ",
				code: "Space",
				ctrlKey: false,
				altKey: true,
				shiftKey: false,
				metaKey: true,
			}),
		).toEqual({ shortcut: "Alt+Super+Space" });

		expect(
			captureShortcutFromKeyEvent({
				key: "F9",
				code: "F9",
				ctrlKey: false,
				altKey: false,
				shiftKey: false,
				metaKey: false,
			}),
		).toEqual({ shortcut: "F9" });
	});

	it("rejects bare keys and reserved keys", () => {
		expect(
			captureShortcutFromKeyEvent({
				key: "k",
				code: "KeyK",
				ctrlKey: false,
				altKey: false,
				shiftKey: false,
				metaKey: false,
			}),
		).toEqual({
			error: "Include a modifier key like Ctrl, Alt, Shift, or Super.",
		});

		expect(
			captureShortcutFromKeyEvent({
				key: "Escape",
				ctrlKey: true,
				altKey: false,
				shiftKey: false,
				metaKey: false,
			}),
		).toEqual({
			error: "Escape cannot be used in a global tray shortcut.",
		});
	});

	it("rejects Tab combos and browser-reserved function keys", () => {
		expect(
			captureShortcutFromKeyEvent({
				key: "Tab",
				code: "Tab",
				ctrlKey: true,
				altKey: false,
				shiftKey: false,
				metaKey: false,
			}),
		).toEqual({ error: "Tab cannot be used in a global tray shortcut." });
		for (const key of ["F5", "F12"]) {
			expect(
				captureShortcutFromKeyEvent({
					key,
					code: key,
					ctrlKey: false,
					altKey: false,
					shiftKey: false,
					metaKey: false,
				}),
			).toMatchObject({ error: expect.stringContaining(key) });
		}
	});

	it("detects cross-dialect conflicts between Mod and Super spellings", () => {
		expect(canonicalizeShortcut("Mod+K")).toBe("Super+K");
		expect(canonicalizeShortcut("shift+ctrl+a")).toBe("Ctrl+Shift+A");
		expect(shortcutsConflict("Mod+K", "Super+K")).toBe(true);
		expect(shortcutsConflict("Ctrl+Shift+A", "Shift+Ctrl+A")).toBe(true);
		expect(shortcutsConflict("Mod+K", "Ctrl+K")).toBe(false);
		expect(shortcutsConflict(null, "Super+K")).toBe(false);
	});

	it("ignores tray shortcuts inside editable fields and open dialogs", () => {
		const textarea = document.createElement("textarea");
		expect(shouldIgnoreTrayShortcut(textarea)).toBe(true);
		const input = document.createElement("input");
		expect(shouldIgnoreTrayShortcut(input)).toBe(true);
		const button = document.createElement("button");
		expect(shouldIgnoreTrayShortcut(button)).toBe(false);

		const dialog = document.createElement("div");
		dialog.setAttribute("role", "dialog");
		document.body.append(dialog);
		try {
			expect(shouldIgnoreTrayShortcut(button)).toBe(true);
		} finally {
			dialog.remove();
		}
	});

	it("splits shortcut labels and matches keydown events", () => {
		expect(formatShortcutParts("Ctrl+Shift+A")).toEqual(["Ctrl", "Shift", "A"]);
		expect(
			matchesShortcut(
				{
					key: "A",
					code: "KeyA",
					ctrlKey: true,
					altKey: false,
					shiftKey: true,
					metaKey: false,
				},
				"Ctrl+Shift+A",
			),
		).toBe(true);
		expect(
			matchesShortcut(
				{
					key: "A",
					code: "KeyA",
					ctrlKey: true,
					altKey: false,
					shiftKey: false,
					metaKey: false,
				},
				"Ctrl+Shift+A",
			),
		).toBe(false);
	});
});
