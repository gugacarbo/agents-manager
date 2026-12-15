import { act, renderHook } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import {
	DEFAULT_SYSTEM_MONITOR_PREFERENCES,
	hasAnyEnabledMetric,
	SYSTEM_MONITOR_METRICS,
	type SystemMonitorIntervalMs,
	setSystemMonitorCollapsed,
	setSystemMonitorEnabled,
	setSystemMonitorInterval,
	setSystemMonitorMetric,
	useSystemMonitorPreferences,
} from "./system-monitor-preferences";

const STORAGE_KEY = "agents-manager-system-monitor-preferences";

describe("system-monitor-preferences", () => {
	beforeEach(() => {
		localStorage.clear();
		vi.restoreAllMocks();
	});

	it("returns defaults when storage is empty and keeps referential stability", () => {
		const { result, rerender } = renderHook(() =>
			useSystemMonitorPreferences(),
		);
		const firstSnapshot = result.current;

		expect(firstSnapshot).toEqual(DEFAULT_SYSTEM_MONITOR_PREFERENCES);
		expect(firstSnapshot.enabled).toBe(true);
		expect(firstSnapshot.intervalMs).toBe(2000);
		expect(SYSTEM_MONITOR_METRICS).toHaveLength(7);
		expect(hasAnyEnabledMetric(firstSnapshot)).toBe(true);

		rerender();
		expect(result.current).toBe(firstSnapshot);
	});

	it("falls back to defaults for corrupt or non-object localStorage payloads", () => {
		localStorage.setItem(STORAGE_KEY, "{not-valid-json");
		const corrupt = renderHook(() => useSystemMonitorPreferences());
		expect(corrupt.result.current).toEqual(DEFAULT_SYSTEM_MONITOR_PREFERENCES);
		corrupt.unmount();

		localStorage.setItem(STORAGE_KEY, JSON.stringify(["array"]));
		const arrayPayload = renderHook(() => useSystemMonitorPreferences());
		expect(arrayPayload.result.current).toEqual(
			DEFAULT_SYSTEM_MONITOR_PREFERENCES,
		);
		arrayPayload.unmount();

		localStorage.setItem(STORAGE_KEY, JSON.stringify("string-payload"));
		const stringPayload = renderHook(() => useSystemMonitorPreferences());
		expect(stringPayload.result.current).toEqual(
			DEFAULT_SYSTEM_MONITOR_PREFERENCES,
		);
		stringPayload.unmount();
	});

	it("validates and normalizes invalid stored field values", () => {
		localStorage.setItem(
			STORAGE_KEY,
			JSON.stringify({
				enabled: "yes",
				intervalMs: 3000,
				metrics: {
					cpu: false,
					ram: "invalid",
					gpu: false,
					unknown: true,
				},
			}),
		);

		const { result } = renderHook(() => useSystemMonitorPreferences());
		expect(result.current).toEqual({
			enabled: true,
			collapsed: false,
			intervalMs: 2000,
			metrics: {
				cpu: false,
				ram: true,
				swap: true,
				gpu: false,
				network: true,
				storage: true,
				power: true,
			},
		});
	});

	it("toggles enabled state and preserves existing metrics and interval", () => {
		const { result } = renderHook(() => useSystemMonitorPreferences());

		act(() => {
			setSystemMonitorInterval(5000);
			setSystemMonitorMetric("gpu", false);
			setSystemMonitorEnabled(false);
		});

		expect(result.current.enabled).toBe(false);
		expect(result.current.intervalMs).toBe(5000);
		expect(result.current.metrics.gpu).toBe(false);

		act(() => {
			setSystemMonitorEnabled(true);
		});

		expect(result.current.enabled).toBe(true);
		expect(result.current.intervalMs).toBe(5000);
		expect(result.current.metrics.gpu).toBe(false);
	});

	it("persists collapsed state and falls back to expanded for invalid values", () => {
		localStorage.setItem(
			STORAGE_KEY,
			JSON.stringify({
				...DEFAULT_SYSTEM_MONITOR_PREFERENCES,
				collapsed: "yes",
			}),
		);
		const invalid = renderHook(() => useSystemMonitorPreferences());
		expect(invalid.result.current.collapsed).toBe(false);
		invalid.unmount();

		const { result } = renderHook(() => useSystemMonitorPreferences());
		act(() => {
			setSystemMonitorCollapsed(true);
		});
		expect(result.current.collapsed).toBe(true);
		expect(result.current.enabled).toBe(true);

		act(() => {
			setSystemMonitorCollapsed(false);
		});
		expect(result.current.collapsed).toBe(false);
	});

	it("toggles individual metrics and detects when all metrics are disabled", () => {
		const { result } = renderHook(() => useSystemMonitorPreferences());

		for (const metric of SYSTEM_MONITOR_METRICS) {
			expect(hasAnyEnabledMetric(result.current)).toBe(true);
			act(() => {
				setSystemMonitorMetric(metric, false);
			});
		}

		expect(hasAnyEnabledMetric(result.current)).toBe(false);
		expect(
			SYSTEM_MONITOR_METRICS.every((metric) => !result.current.metrics[metric]),
		).toBe(true);

		act(() => {
			setSystemMonitorMetric("ram", true);
		});

		expect(hasAnyEnabledMetric(result.current)).toBe(true);
		expect(result.current.metrics.ram).toBe(true);
		expect(result.current.metrics.cpu).toBe(false);
	});

	it("updates and validates refresh intervals", () => {
		const { result } = renderHook(() => useSystemMonitorPreferences());

		for (const interval of [1000, 2000, 5000, 10000] as const) {
			act(() => {
				setSystemMonitorInterval(interval);
			});
			expect(result.current.intervalMs).toBe(interval);
		}

		act(() => {
			setSystemMonitorInterval(750 as SystemMonitorIntervalMs);
		});
		expect(result.current.intervalMs).toBe(2000);
	});

	it("notifies multiple subscribers and reacts to storage events", () => {
		const first = renderHook(() => useSystemMonitorPreferences());
		const second = renderHook(() => useSystemMonitorPreferences());

		act(() => {
			setSystemMonitorMetric("power", false);
			setSystemMonitorInterval(1000);
		});

		expect(first.result.current.metrics.power).toBe(false);
		expect(first.result.current.intervalMs).toBe(1000);
		expect(second.result.current).toEqual(first.result.current);

		act(() => {
			localStorage.setItem(
				STORAGE_KEY,
				JSON.stringify({
					...DEFAULT_SYSTEM_MONITOR_PREFERENCES,
					intervalMs: 10000,
				}),
			);
			window.dispatchEvent(new StorageEvent("storage", { key: STORAGE_KEY }));
		});

		expect(first.result.current.intervalMs).toBe(10000);
		expect(second.result.current.intervalMs).toBe(10000);
	});

	it("handles localStorage errors gracefully", () => {
		vi.spyOn(Storage.prototype, "getItem").mockImplementation(() => {
			throw new Error("storage disabled");
		});
		const { result } = renderHook(() => useSystemMonitorPreferences());
		expect(result.current).toEqual(DEFAULT_SYSTEM_MONITOR_PREFERENCES);

		vi.spyOn(Storage.prototype, "setItem").mockImplementation(() => {
			throw new Error("quota exceeded");
		});
		expect(() => setSystemMonitorEnabled(false)).not.toThrow();
	});
});
