import { describe, expect, it } from "vitest";
import {
	findRawColorViolations,
	isRawColorsCheckedFile,
} from "./check-raw-colors";

describe("check-raw-colors", () => {
	it("accepts semantic tokens", () => {
		expect(isRawColorsCheckedFile("src/features/x/Page.tsx")).toBe(true);
		expect(
			findRawColorViolations(
				"src/features/x/Page.tsx",
				'<div className="bg-card text-muted-foreground" />',
			),
		).toEqual([]);
	});
	it("rejects palette classes, black/white and hex literals", () => {
		expect(
			findRawColorViolations("src/features/x/Page.tsx", '"bg-red-500"').length,
		).toBeGreaterThan(0);
		expect(
			findRawColorViolations("src/features/x/Page.tsx", '"text-white"').length,
		).toBeGreaterThan(0);
		expect(
			findRawColorViolations("src/features/x/Page.tsx", 'fill="#fff"').length,
		).toBeGreaterThan(0);
	});
});
