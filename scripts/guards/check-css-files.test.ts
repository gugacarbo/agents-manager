import { describe, expect, it } from "vitest";
import {
	findInlineStyleTagViolations,
	isAllowedCssFile,
} from "./check-css-files";

describe("check-css-files", () => {
	it("allows only src/index.css and clean tsx", () => {
		expect(isAllowedCssFile("src/index.css")).toBe(true);
		expect(isAllowedCssFile("src/features/x.css")).toBe(false);
		expect(findInlineStyleTagViolations("src/App.tsx", "const a = 1;")).toEqual(
			[],
		);
	});
	it("rejects inline <style> tags", () => {
		const v = findInlineStyleTagViolations(
			"src/App.tsx",
			"x\n<style>.a{}</style>",
		);
		expect(v).toHaveLength(1);
		expect(v[0]).toContain("inline <style>");
	});
});
