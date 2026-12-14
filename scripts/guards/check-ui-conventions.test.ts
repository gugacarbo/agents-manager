import { describe, expect, it } from "vitest";
import {
	findUiConventionViolations,
	isUiConventionsCheckedFile,
} from "./check-ui-conventions";

describe("check-ui-conventions", () => {
	it("accepts PageShell pages with compliant props and non-Pages without it", () => {
		expect(isUiConventionsCheckedFile("src/features/x/Page.tsx")).toBe(true);
		expect(
			findUiConventionViolations(
				"src/features/x/Page.tsx",
				'<PageShell title="x" />',
			),
		).toEqual([]);
		expect(
			findUiConventionViolations("src/features/x/Widget.tsx", "<div />"),
		).toEqual([]);
	});
	it("rejects *Page.tsx without PageShell and oversized descriptions", () => {
		expect(
			findUiConventionViolations("src/features/x/Page.tsx", "<div />").length,
		).toBeGreaterThan(0);
		const long = "x".repeat(200);
		expect(
			findUiConventionViolations(
				"src/features/x/Page.tsx",
				`<PageShell description="${long}" />`,
			).length,
		).toBeGreaterThan(0);
	});
});
