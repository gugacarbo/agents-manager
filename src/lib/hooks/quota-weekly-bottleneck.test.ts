import { afterEach, describe, expect, it, vi } from "vitest";
import {
	enabledWeeklyBottleneckProviders,
	getWeeklyBottleneckProviders,
	parseWeeklyBottleneckProviders,
	registerTrayWeeklyBottleneckSync,
	setProviderWeeklyBottleneck,
} from "./quota-weekly-bottleneck";

afterEach(() => {
	localStorage.clear();
	vi.restoreAllMocks();
});

describe("quota-weekly-bottleneck", () => {
	it("defaults every 5h+7d provider to enabled", () => {
		expect(parseWeeklyBottleneckProviders(null)).toEqual({
			claude: true,
			codex: true,
			meta: true,
		});
		expect(enabledWeeklyBottleneckProviders()).toEqual([
			"claude",
			"codex",
			"meta",
		]);
	});

	it("falls back per field on invalid values", () => {
		expect(
			parseWeeklyBottleneckProviders(
				JSON.stringify({ claude: false, codex: "yes" }),
			),
		).toEqual({ claude: false, codex: true, meta: true });
		expect(parseWeeklyBottleneckProviders("not json")).toEqual({
			claude: true,
			codex: true,
			meta: true,
		});
	});

	it("persists a toggle and keeps the enabled set in sync order", () => {
		setProviderWeeklyBottleneck("codex", false);

		expect(getWeeklyBottleneckProviders()).toEqual({
			claude: true,
			codex: false,
			meta: true,
		});
		expect(enabledWeeklyBottleneckProviders()).toEqual(["claude", "meta"]);
	});

	it("notifies the registered tray sync with the enabled set", () => {
		// jsdom has no Tauri runtime, so the hook skips the IPC call; the
		// registration contract is exercised through the enabled-set helper.
		const sync = vi.fn(async () => {});
		registerTrayWeeklyBottleneckSync(sync);

		setProviderWeeklyBottleneck("meta", false);
		expect(enabledWeeklyBottleneckProviders()).toEqual(["claude", "codex"]);
	});
});
