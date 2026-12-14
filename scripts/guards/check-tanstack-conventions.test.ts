import { describe, expect, it } from "vitest";
import { checkTanstackContent } from "./check-tanstack-conventions";

describe("check-tanstack-conventions", () => {
	it("accepts useQuery and top-level tableFeatures", () => {
		expect(
			checkTanstackContent("src/features/x.ts", "useQuery({ queryKey: [] });"),
		).toEqual([]);
		expect(
			checkTanstackContent(
				"src/features/x.ts",
				"const features = tableFeatures();",
			),
		).toEqual([]);
	});
	it("rejects deprecated query APIs and inline tableFeatures", () => {
		expect(
			checkTanstackContent("src/features/x.ts", "queryClient.fetchQuery({});")
				.length,
		).toBeGreaterThan(0);
		expect(
			checkTanstackContent("src/features/x.ts", "  tableFeatures()").length,
		).toBeGreaterThan(0);
	});
});
