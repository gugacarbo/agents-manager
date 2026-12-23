import { describe, expect, it } from "vitest";
import { formatPercentText } from "@/lib/utils/quota-reset";
import { displayQuota } from "./quota-display";

describe("quota display", () => {
	it("uses each service convention by default", () => {
		expect(displayQuota(42, "service", "claude")).toEqual({
			value: 42,
			meaning: "used",
			label: "used",
		});
		expect(displayQuota(42, "service", "codex")).toEqual({
			value: 58,
			meaning: "remaining",
			label: "remaining",
		});
		expect(displayQuota(37.5, "service", "platon")).toEqual({
			value: 37.5,
			meaning: "used",
			label: "used",
		});
	});
	it("keeps the meaning typed when the label is translated", async () => {
		const { i18n } = await import("@/lib/i18n");
		await i18n.changeLanguage("pt-BR");
		try {
			expect(displayQuota(95, "remaining", "claude")).toEqual({
				value: 5,
				meaning: "remaining",
				label: "restante",
			});
		} finally {
			await i18n.changeLanguage("en");
		}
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
