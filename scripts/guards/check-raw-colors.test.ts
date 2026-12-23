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
	it.each([
		'"divide-red-500"',
		'"shadow-red-500/20"',
		'"border-l-red-500"',
		'"accent-red-500"',
		'"caret-red-500"',
		'"decoration-red-500"',
		'"placeholder-red-500"',
		'"from-black"',
		'"hover:divide-blue-300"',
	])("rejects bypass class %s", (cls) => {
		expect(
			findRawColorViolations("src/features/x/Page.tsx", cls).length,
		).toBeGreaterThan(0);
	});
	it("rejects named CSS colors in color attributes", () => {
		expect(
			findRawColorViolations(
				"src/features/x/Page.tsx",
				'<Icon color="tomato" />',
			).length,
		).toBeGreaterThan(0);
		expect(
			findRawColorViolations(
				"src/features/x/Page.tsx",
				'<Icon color="currentColor" />',
			),
		).toEqual([]);
	});
	it("ignores CSS variable names and plain words that are not color classes", () => {
		expect(
			findRawColorViolations("src/features/x/Page.tsx", "var(--color-red-500)"),
		).toEqual([]);
		expect(
			findRawColorViolations(
				"src/features/x/Page.tsx",
				'<Input variant="white" />',
			),
		).toEqual([]);
	});
});
