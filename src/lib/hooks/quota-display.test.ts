import { describe, expect, it } from "vitest";
import { formatPercentText } from "@/lib/utils/quota-reset";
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
	it("rounds and clamps readings to 0-100", () => {
		expect(displayQuota(100 / 3, "used", "openrouter").value).toBe(33.3);
		expect(displayQuota(104, "remaining", "claude").value).toBe(0);
		expect(formatPercentText(-4)).toBe("0%");
		expect(formatPercentText(100 / 3)).toBe("33.3%");
	});
});
