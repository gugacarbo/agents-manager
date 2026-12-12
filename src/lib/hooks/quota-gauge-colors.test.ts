import { afterEach, describe, expect, it } from "vitest";
import {
	DEFAULT_GAUGE_COLORS,
	normalizeHexColor,
	parseQuotaGaugeColors,
	resetProviderGaugeColors,
	setProviderGaugeColors,
} from "./quota-gauge-colors";

const key = "agents-manager-quota-gauge-colors";

afterEach(() => {
	localStorage.removeItem(key);
});

describe("quota gauge colors", () => {
	it("returns defaults when nothing is stored", () => {
		expect(parseQuotaGaugeColors(null)).toEqual(DEFAULT_GAUGE_COLORS);
	});

	it("returns defaults for malformed JSON", () => {
		expect(parseQuotaGaugeColors("not-json")).toEqual(DEFAULT_GAUGE_COLORS);
	});

	it("normalizes valid hex values to lowercase and fills missing fields from defaults", () => {
		const parsed = parseQuotaGaugeColors(
			JSON.stringify({
				claude: { normal: "#AABBCC", warning: "nope", critical: "#112233" },
				codex: "garbage",
			}),
		);
		expect(parsed.claude.normal).toBe("#aabbcc");
		expect(parsed.claude.warning).toBe(DEFAULT_GAUGE_COLORS.claude.warning);
		expect(parsed.claude.critical).toBe("#112233");
		expect(parsed.claude.offline).toBe(DEFAULT_GAUGE_COLORS.claude.offline);
		expect(parsed.codex).toEqual(DEFAULT_GAUGE_COLORS.codex);
	});

	it("normalizeHexColor accepts only six-digit hex strings", () => {
		expect(normalizeHexColor("#ABCDEF", "#000000")).toBe("#abcdef");
		expect(normalizeHexColor("#abc", "#000000")).toBe("#000000");
		expect(normalizeHexColor("#abcdef00", "#000000")).toBe("#000000");
		expect(normalizeHexColor(42, "#000000")).toBe("#000000");
		expect(normalizeHexColor(null, "#000000")).toBe("#000000");
	});

	it("setProviderGaugeColors persists and normalizes one provider", () => {
		setProviderGaugeColors("platon", {
			normal: "#FFAA00",
			warning: "invalid",
		});
		const stored = JSON.parse(localStorage.getItem(key) ?? "{}");
		expect(stored.platon.normal).toBe("#ffaa00");
		expect(stored.platon.warning).toBe(DEFAULT_GAUGE_COLORS.platon.warning);
		expect(stored.claude).toEqual(DEFAULT_GAUGE_COLORS.claude);
	});

	it("setProviderGaugeColors merges partial updates over the current palette", () => {
		setProviderGaugeColors("platon", { normal: "#FFAA00" });
		setProviderGaugeColors("platon", { warning: "#00FFAA" });
		const stored = JSON.parse(localStorage.getItem(key) ?? "{}");
		expect(stored.platon.normal).toBe("#ffaa00");
		expect(stored.platon.warning).toBe("#00ffaa");
		expect(stored.platon.critical).toBe(DEFAULT_GAUGE_COLORS.platon.critical);
	});

	it("resetProviderGaugeColors restores defaults for one provider only", () => {
		setProviderGaugeColors("meta", { normal: "#123456" });
		resetProviderGaugeColors("meta");
		const stored = JSON.parse(localStorage.getItem(key) ?? "{}");
		expect(stored.meta).toEqual(DEFAULT_GAUGE_COLORS.meta);
	});
});
