import { describe, expect, it } from "vitest";
import { displayQuota } from "./quota-display";

describe("quota display", () => {
	it("uses each service convention by default", () => {
		expect(displayQuota(42, "service", "claude")).toEqual({
			value: 42,
			label: "used",
		});
		expect(displayQuota(42, "service", "codex")).toEqual({
			value: 58,
			label: "remaining",
		});
		expect(displayQuota(37.5, "service", "platon")).toEqual({
			value: 37.5,
			label: "used",
		});
	});
	it("converts fractional and missing readings without inventing values", () => {
		expect(displayQuota(12.3, "remaining", "claude").value).toBe(87.7);
		expect(displayQuota(null, "remaining", "codex").value).toBeNull();
		expect(displayQuota(100, "remaining", "claude").value).toBe(0);
	});
});
