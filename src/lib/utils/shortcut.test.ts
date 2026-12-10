import { describe, expect, it } from "vitest";
import {
	captureShortcutFromKeyEvent,
	formatShortcutParts,
	matchesShortcut,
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
