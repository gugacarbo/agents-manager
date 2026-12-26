import { describe, expect, it } from "vitest";
import { isNearLimit, MOCK_CONNECTIONS } from "./mock-data";

const withUsed = (used: number) => {
	const [sample] = MOCK_CONNECTIONS;
	if (!sample) throw new Error("mock data is empty");
	return { ...sample, limit: 150, used };
};

describe("isNearLimit", () => {
	it.each([
		["exactly 10% remaining", 135, true],
		["just over 10% remaining", 134, false],
		["usage over the limit", 160, true],
	])("handles %s", (_case, used, expected) => {
		expect(isNearLimit(withUsed(used))).toBe(expected);
	});
});
