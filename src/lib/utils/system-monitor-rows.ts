import type { TFunction } from "i18next";
import type { SystemMonitorMetricKey } from "@/lib/hooks/system-monitor-preferences";
import type {
	MemoryMetrics,
	SystemMetricsSnapshot,
} from "@/lib/ipc/system-monitor-schema";
import {
	formatBytes,
	formatDecimal,
	formatPercent,
	formatRate,
	formatTemperature,
	formatWatts,
} from "@/lib/utils/system-monitor-format";

export interface SystemMonitorRowViewModel {
	metric: SystemMonitorMetricKey;
	percent: number | null;
	valueText: string;
	tooltipLines: readonly string[];
	unavailable?: boolean;
}

function buildMemoryRow(
	metric: "ram" | "swap",
	mem: MemoryMetrics | null | undefined,
	hasSnapshot: boolean,
	locale: string,
	t: TFunction,
): SystemMonitorRowViewModel {
	if (!mem || mem.totalBytes <= 0) {
		const fallback =
			metric === "swap" && hasSnapshot
				? t("systemMonitor.noSwap")
				: t("systemMonitor.unavailable");
		return {
			metric,
			percent: null,
			valueText: "—",
			tooltipLines: [fallback],
			unavailable: true,
		};
	}
	return {
		metric,
		percent: mem.usagePercent,
		valueText: formatPercent(mem.usagePercent, locale),
		tooltipLines: [
			t("systemMonitor.tooltip.usedOfTotal", {
				used: formatBytes(mem.usedBytes, locale),
				total: formatBytes(mem.totalBytes, locale),
			}),
		],
	};
}

function buildCpuRow(
	snapshot: SystemMetricsSnapshot | undefined,
	locale: string,
	t: TFunction,
): SystemMonitorRowViewModel {
	const cpu = snapshot?.cpu ?? null;
	const lines: string[] = [];
	if (cpu?.usagePercent == null) lines.push(t("systemMonitor.unavailable"));
	if (cpu) {
		lines.push(t("systemMonitor.tooltip.cpuCores", { count: cpu.coreCount }));
		if (
			cpu.loadAvg1m !== null &&
			cpu.loadAvg5m !== null &&
			cpu.loadAvg15m !== null
		) {
			const [l1, l5, l15] = [cpu.loadAvg1m, cpu.loadAvg5m, cpu.loadAvg15m].map(
				(val) => formatDecimal(val, locale, 2),
			);
			lines.push(t("systemMonitor.tooltip.loadAvg", { l1, l5, l15 }));
		}
	}
	const usage = cpu?.usagePercent ?? null;
	return {
		metric: "cpu",
		percent: usage,
		valueText: usage !== null ? formatPercent(usage, locale) : "—",
		tooltipLines: lines,
		unavailable: usage === null,
	};
}

function buildGpuRow(
	snapshot: SystemMetricsSnapshot | undefined,
	locale: string,
	t: TFunction,
): SystemMonitorRowViewModel {
	const gpu = snapshot?.gpu ?? null;
	const lines: string[] = [];
	if (gpu?.name) lines.push(gpu.name);
	if (gpu?.vramUsedBytes != null && gpu.vramTotalBytes != null) {
		lines.push(
			t("systemMonitor.tooltip.vram", {
				used: formatBytes(gpu.vramUsedBytes, locale),
				total: formatBytes(gpu.vramTotalBytes, locale),
			}),
		);
	}
	if (gpu?.temperatureCelsius != null) {
		lines.push(
			t("systemMonitor.tooltip.temperature", {
				temp: formatTemperature(gpu.temperatureCelsius, locale),
			}),
		);
	}
	const usage = gpu?.usagePercent ?? null;
	const temp = gpu?.temperatureCelsius ?? null;
	return {
		metric: "gpu",
		percent: usage,
		valueText:
			usage !== null
				? formatPercent(usage, locale)
				: temp !== null
					? formatTemperature(temp, locale)
					: "—",
		tooltipLines: lines.length > 0 ? lines : [t("systemMonitor.unavailable")],
		unavailable: usage === null && temp === null,
	};
}

function buildNetworkRow(
	snapshot: SystemMetricsSnapshot | undefined,
	locale: string,
	t: TFunction,
): SystemMonitorRowViewModel {
	const rx = snapshot?.network?.rxBytesPerSec ?? null;
	const tx = snapshot?.network?.txBytesPerSec ?? null;
	const lines = [
		rx !== null &&
			t("systemMonitor.tooltip.netDownload", { rate: formatRate(rx, locale) }),
		tx !== null &&
			t("systemMonitor.tooltip.netUpload", { rate: formatRate(tx, locale) }),
	].filter((line): line is string => Boolean(line));
	const valueText =
		rx !== null && tx !== null
			? `↓${formatRate(rx, locale)} ↑${formatRate(tx, locale)}`
			: rx !== null
				? `↓${formatRate(rx, locale)}`
				: tx !== null
					? `↑${formatRate(tx, locale)}`
					: "—";
	return {
		metric: "network",
		percent: null,
		valueText,
		tooltipLines: lines.length > 0 ? lines : [t("systemMonitor.unavailable")],
		unavailable: rx === null && tx === null,
	};
}

function buildStorageRow(
	snapshot: SystemMetricsSnapshot | undefined,
	locale: string,
	t: TFunction,
): SystemMonitorRowViewModel {
	const storage = snapshot?.storage ?? null;
	if (!storage) {
		return {
			metric: "storage",
			percent: null,
			valueText: "—",
			tooltipLines: [t("systemMonitor.unavailable")],
			unavailable: true,
		};
	}
	const lines = [
		t("systemMonitor.tooltip.usedOfTotal", {
			used: formatBytes(storage.usedBytes, locale),
			total: formatBytes(storage.totalBytes, locale),
		}),
	];
	if (storage.readBytesPerSec !== null && storage.writeBytesPerSec !== null) {
		lines.push(
			t("systemMonitor.tooltip.diskIo", {
				read: formatRate(storage.readBytesPerSec, locale),
				write: formatRate(storage.writeBytesPerSec, locale),
			}),
		);
	}
	return {
		metric: "storage",
		percent: storage.usagePercent,
		valueText: formatPercent(storage.usagePercent, locale),
		tooltipLines: lines,
	};
}

function buildPowerRow(
	snapshot: SystemMetricsSnapshot | undefined,
	locale: string,
	t: TFunction,
): SystemMonitorRowViewModel {
	const power = snapshot?.power ?? null;
	if (!power || power.sources.length === 0) {
		return {
			metric: "power",
			percent: null,
			valueText: "—",
			tooltipLines: [
				snapshot
					? t("systemMonitor.noPowerSensors")
					: t("systemMonitor.unavailable"),
			],
			unavailable: true,
		};
	}
	const sources = power.sources
		.map((src) => `${src.label} (${formatWatts(src.watts, locale)})`)
		.join(", ");
	return {
		metric: "power",
		percent: null,
		valueText: formatWatts(power.totalWatts, locale),
		tooltipLines: [t("systemMonitor.powerSources", { sources })],
	};
}

/** Formats a single telemetry metric snapshot into a sidebar row view-model. */
export function buildSystemMonitorRow(
	metric: SystemMonitorMetricKey,
	snapshot: SystemMetricsSnapshot | undefined,
	locale: string,
	t: TFunction,
): SystemMonitorRowViewModel {
	switch (metric) {
		case "cpu":
			return buildCpuRow(snapshot, locale, t);
		case "ram":
			return buildMemoryRow("ram", snapshot?.ram, Boolean(snapshot), locale, t);
		case "swap":
			return buildMemoryRow(
				"swap",
				snapshot?.swap,
				Boolean(snapshot),
				locale,
				t,
			);
		case "gpu":
			return buildGpuRow(snapshot, locale, t);
		case "network":
			return buildNetworkRow(snapshot, locale, t);
		case "storage":
			return buildStorageRow(snapshot, locale, t);
		case "power":
			return buildPowerRow(snapshot, locale, t);
	}
}
