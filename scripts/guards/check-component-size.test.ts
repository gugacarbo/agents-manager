import { describe, expect, it } from "vitest";
import {
	checkComponentFileSize,
	isSizeCheckedFile,
	MAX_COMPONENT_LINES,
} from "./check-component-size";

describe("check-component-size", () => {
	it("accepts components/features within limit and excludes ui/test/story", () => {
		expect(isSizeCheckedFile("src/features/x/Page.tsx")).toBe(true);
		// Composition root is wiring, not a component under the size cap.
		expect(isSizeCheckedFile("src/router.tsx")).toBe(false);
		expect(isSizeCheckedFile("src/components/ui/button.tsx")).toBe(false);
		expect(isSizeCheckedFile("src/features/x/Page.test.tsx")).toBe(false);
		expect(
			checkComponentFileSize("src/features/x/Page.tsx", "a\n".repeat(3)),
		).toBeNull();
	});
	it("rejects files over the limit", () => {
		const big = "a\n".repeat(MAX_COMPONENT_LINES + 1);
		expect(checkComponentFileSize("src/features/x/Page.tsx", big)).toMatch(
			/exceeds/,
		);
		expect(
			checkComponentFileSize("src/components/ui/button.tsx", big),
		).toBeNull();
		expect(checkComponentFileSize("src/router.tsx", big)).toBeNull();
	});
});
