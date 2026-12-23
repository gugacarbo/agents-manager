import type { SystemMetricsHistoryPoint } from "@/lib/ipc/system-monitor-schema";
import type { ChartSeriesConfig } from "./SystemMonitorChartCard";
import { insertGapPoints, peakOf } from "./system-monitor-charts";

const DAY_IN_SECS = 86_400;
const WEEK_IN_SECS = 7 * DAY_IN_SECS;
export const PEAK_SUFFIX = "Peak";

export function formatAxisTimestamp(
	timestampMs: number,
	locale: string,
	rangeSecs: number,
): string {
	let options: Intl.DateTimeFormatOptions = {
		hour: "2-digit",
		minute: "2-digit",
	};
	if (rangeSecs > WEEK_IN_SECS) {
		options = { month: "short", day: "numeric" };
	} else if (rangeSecs > DAY_IN_SECS) {
		options = { month: "short", day: "numeric", ...options };
	}
	return new Intl.DateTimeFormat(locale, options).format(new Date(timestampMs));
}

export function formatTooltipTimestamp(
	timestampMs: number,
	locale: string,
): string {
	return new Intl.DateTimeFormat(locale, {
		month: "short",
		day: "numeric",
		hour: "2-digit",
		minute: "2-digit",
		second: "2-digit",
	}).format(new Date(timestampMs));
}

/** Chart rows with gap markers and, for summarized series, a `<key>Peak` value. */
export function withPeaks(
	points: readonly SystemMetricsHistoryPoint[],
	series: readonly ChartSeriesConfig[],
) {
	const peakSeries = series.filter((entry) =>
		points.some((point) => peakOf(point, entry.dataKey) !== null),
	);
	// A point made of a single sample is its own peak.
	const chartData = insertGapPoints(points).map((point) => ({
		...point,
		...Object.fromEntries(
			peakSeries.map((entry) => [
				`${entry.dataKey}${PEAK_SUFFIX}`,
				peakOf(point, entry.dataKey) ?? point[entry.dataKey],
			]),
		),
	}));
	return { peakSeries, chartData };
}
