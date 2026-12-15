import { describe, expect, it } from "vitest";
import {
	formatBytes,
	formatDecimal,
	formatPercent,
	formatRate,
	formatTemperature,
	formatWatts,
} from "./system-monitor-format";

describe("system-monitor-format", () => {
	it("formats percentages with locale-specific decimal separators", () => {
		expect(formatPercent(0, "en")).toBe("0%");
		expect(formatPercent(42, "en")).toBe("42%");
		expect(formatPercent(42.5, "en")).toBe("42.5%");
		expect(formatPercent(42.5, "pt-BR")).toBe("42,5%");
		expect(formatPercent(100, "pt-BR")).toBe("100%");
		expect(formatPercent(Number.NaN, "en")).toBe("—");
	});

	it("formats byte sizes across binary units and locales", () => {
		expect(formatBytes(0, "en")).toBe("0 B");
		expect(formatBytes(512, "en")).toBe("512 B");
		expect(formatBytes(1536, "en")).toBe("1.5 KiB");
		expect(formatBytes(1536, "pt-BR")).toBe("1,5 KiB");
		expect(formatBytes(1024 ** 2 * 12.4, "en")).toBe("12.4 MiB");
		expect(formatBytes(1024 ** 3 * 16.5, "pt-BR")).toBe("16,5 GiB");
		expect(formatBytes(1024 ** 4 * 2.5, "en")).toBe("2.5 TiB");
		expect(formatBytes(1024 ** 4 * 2.5, "pt-BR")).toBe("2,5 TiB");
		expect(formatBytes(-50, "en")).toBe("0 B");
		expect(formatBytes(Number.POSITIVE_INFINITY, "en")).toBe("—");
	});

	it("formats throughput rates across units and locales", () => {
		expect(formatRate(0, "en")).toBe("0 B/s");
		expect(formatRate(700, "pt-BR")).toBe("700 B/s");
		expect(formatRate(1536, "en")).toBe("1.5 KB/s");
		expect(formatRate(1536, "pt-BR")).toBe("1,5 KB/s");
		expect(formatRate(1024 ** 2 * 12.4, "en")).toBe("12.4 MB/s");
		expect(formatRate(1024 ** 2 * 12.4, "pt-BR")).toBe("12,4 MB/s");
		expect(formatRate(1024 ** 3 * 1.5, "en")).toBe("1.5 GB/s");
		expect(formatRate(Number.NaN, "pt-BR")).toBe("—");
	});

	it("formats power in watts with locale decimals", () => {
		expect(formatWatts(0, "en")).toBe("0 W");
		expect(formatWatts(24.5, "en")).toBe("24.5 W");
		expect(formatWatts(24.5, "pt-BR")).toBe("24,5 W");
		expect(formatWatts(Number.NaN, "en")).toBe("—");
	});

	it("formats temperatures rounded to whole degrees Celsius", () => {
		expect(formatTemperature(0, "en")).toBe("0 °C");
		expect(formatTemperature(54.4, "en")).toBe("54 °C");
		expect(formatTemperature(54.6, "pt-BR")).toBe("55 °C");
		expect(formatTemperature(Number.NaN, "en")).toBe("—");
	});

	it("formats decimal numbers with configurable precision", () => {
		expect(formatDecimal(0, "en")).toBe("0");
		expect(formatDecimal(1.25, "en")).toBe("1.25");
		expect(formatDecimal(1.25, "pt-BR")).toBe("1,25");
		expect(formatDecimal(1.2345, "pt-BR", 3)).toBe("1,235");
		expect(formatDecimal(Number.NaN, "en")).toBe("—");
	});
});
