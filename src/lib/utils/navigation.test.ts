import { afterEach, describe, expect, it } from "vitest";
import {
	clearDismissedUpdateIfObsolete,
	compareVersions,
	DISMISSED_UPDATE_KEY,
	dismissUpdateVersion,
	getNavigationLinks,
	readDismissedUpdateVersion,
} from "@/lib/utils/navigation";

afterEach(() => {
	localStorage.clear();
});

describe("getNavigationLinks", () => {
	it("adds the accounts link on desktop and the demo link on web", () => {
		expect(getNavigationLinks(true).map((l) => l.to)).toEqual([
			"/",
			"/ai-models",
			"/projects",
			"/library",
			"/mcps",
			"/accounts",
			"/service-usage",
		]);
		expect(getNavigationLinks(false).map((l) => l.to)).toEqual([
			"/",
			"/ai-models",
			"/projects",
			"/library",
			"/mcps",
			"/demo",
		]);
	});
});

describe("compareVersions", () => {
	it("compares dotted numeric versions", () => {
		expect(compareVersions("0.10.0", "0.9.9")).toBeGreaterThan(0);
		expect(compareVersions("0.1.0", "0.1.0")).toBe(0);
		expect(compareVersions("0.1", "0.1.1")).toBeLessThan(0);
		expect(compareVersions("1.0.0", "0.9.9")).toBeGreaterThan(0);
	});
});

describe("dismissed update version", () => {
	it("round-trips dismissal through localStorage", () => {
		dismissUpdateVersion("0.2.0");
		expect(localStorage.getItem(DISMISSED_UPDATE_KEY)).toBe("0.2.0");
		expect(readDismissedUpdateVersion()).toBe("0.2.0");
	});

	it("clears the persisted key once currentVersion reaches the dismissed one", () => {
		dismissUpdateVersion("0.2.0");
		expect(clearDismissedUpdateIfObsolete("0.2.0", "0.2.0")).toBeNull();
		expect(localStorage.getItem(DISMISSED_UPDATE_KEY)).toBeNull();

		dismissUpdateVersion("0.2.0");
		expect(clearDismissedUpdateIfObsolete("0.3.0", "0.2.0")).toBeNull();
		expect(localStorage.getItem(DISMISSED_UPDATE_KEY)).toBeNull();
	});

	it("keeps the dismissal while currentVersion is behind it or unknown", () => {
		dismissUpdateVersion("0.2.0");
		expect(clearDismissedUpdateIfObsolete("0.1.0", "0.2.0")).toBe("0.2.0");
		expect(localStorage.getItem(DISMISSED_UPDATE_KEY)).toBe("0.2.0");
		expect(clearDismissedUpdateIfObsolete(null, "0.2.0")).toBe("0.2.0");
	});
});
