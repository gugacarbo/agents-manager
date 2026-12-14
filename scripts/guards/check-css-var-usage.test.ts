import { describe, expect, it } from "vitest";
import {
	findCssVarUsageViolations,
	isCssVarUsageCheckedFile,
} from "./check-css-var-usage";

describe("check-css-var-usage", () => {
	it("accepts semantic classes and unchecked files", () => {
		expect(isCssVarUsageCheckedFile("src/features/x/Page.tsx")).toBe(true);
		expect(
			findCssVarUsageViolations(
				"src/features/x/Page.tsx",
				'<div className="bg-card" />',
			),
		).toEqual([]);
	});
	it("rejects direct var(), shorthand and inline custom properties", () => {
		expect(
			findCssVarUsageViolations(
				"src/features/x/Page.tsx",
				'style={{ color: "var(--x)" }}',
			).length,
		).toBeGreaterThan(0);
		expect(
			findCssVarUsageViolations("src/features/x/Page.tsx", '"bg-(--card)"')
				.length,
		).toBeGreaterThan(0);
		expect(
			findCssVarUsageViolations("src/features/x/Page.tsx", "'--x': \"1\"")
				.length,
		).toBeGreaterThan(0);
	});
});
