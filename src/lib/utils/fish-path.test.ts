import { describe, expect, it } from "vitest";
import { fishPath, homeRelativePath } from "./fish-path";

describe("fishPath", () => {
	it("replaces only the home prefix in full paths", () => {
		expect(homeRelativePath("/home/dev/apps/project", "/home/dev")).toBe(
			"~/apps/project",
		);
		expect(homeRelativePath("/home/developer/apps", "/home/dev")).toBe(
			"/home/developer/apps",
		);
		expect(homeRelativePath("/home/dev", "/home/dev")).toBe("~");
	});

	it("shortens parent directories and preserves the final name", () => {
		expect(fishPath("/home/dev/apps/agents-manager")).toBe(
			"/h/d/a/agents-manager",
		);
		expect(fishPath("/home/dev/apps/agents-manager", "/home/dev")).toBe(
			"~/a/agents-manager",
		);
		expect(fishPath("/home/dev", "/home/dev")).toBe("~");
	});

	it("respects path boundaries and hidden directories", () => {
		expect(fishPath("/home/developer/.config/tool", "/home/dev")).toBe(
			"/h/d/.c/tool",
		);
		expect(fishPath("/")).toBe("/");
		expect(fishPath("/srv/équipe/project/")).toBe("/s/é/project");
		expect(fishPath("C:\\Users\\dev\\apps\\project", "C:\\Users\\dev")).toBe(
			"~\\a\\project",
		);
	});
});
