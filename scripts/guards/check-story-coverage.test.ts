import { describe, expect, it } from "vitest";
import {
	findMissingStories,
	isExcludedFileName,
	storyPathForComponent,
} from "./check-story-coverage";

describe("check-story-coverage", () => {
	it("excludes index/test/story files and accepts components with stories", () => {
		expect(isExcludedFileName("index.tsx")).toBe(true);
		expect(isExcludedFileName("ThemeProvider.tsx")).toBe(true);
		expect(isExcludedFileName("Button.tsx")).toBe(false);
		expect(storyPathForComponent("/src/components/Button.tsx")).toBe(
			"/src/components/Button.stories.tsx",
		);
		expect(
			findMissingStories(["/src/components/Button.tsx"], () => true),
		).toEqual([]);
	});
	it("rejects components without a sibling story", () => {
		const v = findMissingStories(["/src/components/Button.tsx"], () => false);
		expect(v).toHaveLength(1);
		expect(v[0]).toContain("missing sibling Storybook story");
	});
});
