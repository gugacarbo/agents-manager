import { describe, expect, it } from "vitest";
import {
	findStyleDriftViolations,
	isStyleDriftCheckedFile,
} from "./check-style-drift";

describe("check-style-drift", () => {
	it("accepts Button and semantic classes", () => {
		expect(isStyleDriftCheckedFile("src/features/x/Page.tsx")).toBe(true);
		expect(
			findStyleDriftViolations(
				"src/features/x/Page.tsx",
				'<Button className="h-9" />',
			),
		).toEqual([]);
	});
	it("rejects inline style, arbitrary values and raw button", () => {
		expect(
			findStyleDriftViolations(
				"src/features/x/Page.tsx",
				"<div style={{ margin: 1 }} />",
			).length,
		).toBeGreaterThan(0);
		expect(
			findStyleDriftViolations(
				"src/features/x/Page.tsx",
				'<div className="w-[37px]" />',
			).length,
		).toBeGreaterThan(0);
		expect(
			findStyleDriftViolations("src/features/x/Page.tsx", "<button>x</button>")
				.length,
		).toBeGreaterThan(0);
	});
});
