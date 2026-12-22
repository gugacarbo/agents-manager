import { describe, expect, it } from "vitest";
import { DEFAULT_QUOTA_THRESHOLDS } from "@/lib/ipc/quota-icon-plan-from-usage";
import {
	quotaWindowTone,
	shortWindowLabel,
	summarizeQuotaWindows,
	usageTone,
} from "./usage-tone";

describe("usageTone", () => {
	it.each([
		[null, "normal"],
		[74.9, "normal"],
		[75, "warning"],
		[89.9, "warning"],
		[90, "critical"],
	] as const)("maps %s to %s", (percent, tone) => {
		expect(usageTone(percent)).toBe(tone);
	});
});

describe("quotaWindowTone", () => {
	it("uses ring thresholds for short windows and fill thresholds for long ones", () => {
		const defaults = DEFAULT_QUOTA_THRESHOLDS;
		expect(quotaWindowTone("5h", 75, defaults)).toBe("critical");
		expect(quotaWindowTone("7d", 75, defaults)).toBe("warning");
		expect(quotaWindowTone("7d", 90, defaults)).toBe("critical");
	});

	it("honors customized thresholds", () => {
		const custom = {
			ringWarningPct: 50,
			ringCriticalPct: 95,
			fillWarningPct: 30,
			fillCriticalPct: 40,
		};
		expect(quotaWindowTone("5h", 75, custom)).toBe("warning");
		expect(quotaWindowTone("7d", 45, custom)).toBe("critical");
	});
});

describe("shortWindowLabel", () => {
	it.each([
		["300m", "5h"],
		["10080m", "7d"],
		["45m", "45m"],
		["Auto 5h", "5h"],
		["Limit (monthly)", "Limit"],
	])("shortens %s to %s", (label, short) => {
		expect(shortWindowLabel(label)).toBe(short);
	});
});

describe("summarizeQuotaWindows", () => {
	it("keeps the most used pool per duration and at most two windows", () => {
		expect(
			summarizeQuotaWindows([
				{ label: "Auto 5h", value: 12 },
				{ label: "Auto 7d", value: null },
				{ label: "Named 5h", value: 91 },
				{ label: "Named 7d", value: 40 },
				{ label: "Named 30d", value: 5 },
			]),
		).toEqual([
			{ label: "5h", used: 91 },
			{ label: "7d", used: 40 },
		]);
	});
});
