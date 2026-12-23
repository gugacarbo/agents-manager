import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { Area, AreaChart, CartesianGrid, XAxis, YAxis } from "recharts";
import { SectionCard } from "@/components/patterns";
import {
	type ChartConfig,
	ChartContainer,
	ChartTooltip,
	ChartTooltipContent,
} from "@/components/ui/chart";
import type { SystemMetricsHistoryPoint } from "@/lib/ipc/system-monitor-schema";
import { cn } from "@/lib/utils/utils";
import {
	formatAxisTimestamp,
	formatTooltipTimestamp,
	PEAK_SUFFIX,
	withPeaks,
} from "./system-monitor-chart-data";

export interface ChartSeriesConfig {
	dataKey: keyof SystemMetricsHistoryPoint;
	label: string;
	strokeClassName: string;
	dotClassName?: string;
	strokeDasharray?: string;
}

export interface SystemMonitorChartCardProps {
	title: string;
	points: readonly SystemMetricsHistoryPoint[];
	series: readonly ChartSeriesConfig[];
	valueFormatter: (value: number) => string;
	yDomain?: [number, number | "auto"];
	locale: string;
	rangeSecs: number;
	meta?: ReactNode;
	compact?: boolean;
}

/** Reusable time-series area chart card for a single system monitor domain. */
export function SystemMonitorChartCard({
	title,
	points,
	series,
	valueFormatter,
	yDomain,
	locale,
	rangeSecs,
	meta,
	compact = false,
}: SystemMonitorChartCardProps) {
	const { t } = useTranslation();

	const hasData = points.some((point) =>
		series.some((entry) => {
			const value = point[entry.dataKey];
			return typeof value === "number" && Number.isFinite(value);
		}),
	);

	const chartConfig: ChartConfig = Object.fromEntries(
		series.map((entry) => [String(entry.dataKey), { label: entry.label }]),
	);

	const { peakSeries, chartData } = withPeaks(points, series);

	const latestSummary = series
		.map((entry) => {
			for (let i = points.length - 1; i >= 0; i--) {
				const value = points[i]?.[entry.dataKey];
				if (typeof value === "number" && Number.isFinite(value)) {
					return `${entry.label}: ${valueFormatter(value)}`;
				}
			}
			return null;
		})
		.filter((entry): entry is string => entry !== null)
		.join(", ");
	const accessibleLabel = latestSummary ? `${title}: ${latestSummary}` : title;

	return (
		<SectionCard title={title} meta={meta}>
			{!hasData ? (
				<div
					className={cn(
						"flex items-center justify-center text-center text-sm text-muted-foreground",
						compact ? "h-36" : "aspect-video",
					)}
				>
					{t("systemMonitor.page.sensorUnavailable")}
				</div>
			) : (
				<div>
					<ChartContainer
						config={chartConfig}
						role="img"
						aria-label={accessibleLabel}
						className={cn("w-full", compact && "aspect-auto h-36")}
					>
						<AreaChart data={chartData} margin={{ left: 4, right: 8, top: 8 }}>
							<CartesianGrid vertical={false} />
							<XAxis
								dataKey="timestampMs"
								type="number"
								domain={["dataMin", "dataMax"]}
								tickLine={false}
								axisLine={false}
								tickMargin={8}
								minTickGap={32}
								tickFormatter={(value) =>
									formatAxisTimestamp(Number(value), locale, rangeSecs)
								}
							/>
							<YAxis
								domain={yDomain ?? [0, "auto"]}
								tickLine={false}
								axisLine={false}
								width={64}
								tickFormatter={(value) =>
									valueFormatter(Number(value)).replace(/ /g, " ")
								}
							/>
							<ChartTooltip
								content={
									<ChartTooltipContent
										labelFormatter={(_label, payload) => {
											const rawTimestamp = (
												payload?.[0] as
													| { payload?: SystemMetricsHistoryPoint }
													| undefined
											)?.payload?.timestampMs;
											return typeof rawTimestamp === "number"
												? formatTooltipTimestamp(rawTimestamp, locale)
												: "";
										}}
										formatter={(value, name) => {
											const key = String(name);
											const isPeak = key.endsWith(PEAK_SUFFIX);
											const entry = series.find(
												(item) =>
													String(item.dataKey) ===
													(isPeak ? key.slice(0, -PEAK_SUFFIX.length) : key),
											);
											const label = entry?.label ?? key;
											return (
												<div className="flex flex-1 items-center justify-between gap-3">
													<span className="flex items-center gap-1.5 text-muted-foreground">
														<span
															className={cn(
																"size-2 shrink-0 rounded-full",
																entry?.dotClassName ?? "bg-primary",
															)}
															aria-hidden="true"
														/>
														{isPeak
															? t("systemMonitor.charts.peakOf", { label })
															: label}
													</span>
													<span className="font-mono font-medium text-foreground tabular-nums">
														{valueFormatter(Number(value))}
													</span>
												</div>
											);
										}}
									/>
								}
							/>
							{series.map((entry) => (
								<Area
									key={String(entry.dataKey)}
									type="monotone"
									dataKey={String(entry.dataKey)}
									stroke="currentColor"
									fill="currentColor"
									strokeWidth={2}
									strokeDasharray={entry.strokeDasharray}
									dot={false}
									connectNulls={false}
									isAnimationActive={false}
									className={entry.strokeClassName}
								/>
							))}
							{peakSeries.map((entry) => (
								<Area
									key={`${entry.dataKey}${PEAK_SUFFIX}`}
									type="monotone"
									dataKey={`${entry.dataKey}${PEAK_SUFFIX}`}
									stroke="currentColor"
									fill="none"
									strokeWidth={1}
									strokeDasharray="2 3"
									dot={false}
									connectNulls={false}
									isAnimationActive={false}
									className={entry.strokeClassName}
								/>
							))}
						</AreaChart>
					</ChartContainer>
					{series.length > 1 ? (
						<div className="mt-2 flex flex-wrap items-center gap-4 text-xs text-muted-foreground">
							{series.map((entry) => (
								<span
									key={String(entry.dataKey)}
									className="inline-flex items-center gap-1.5"
								>
									<span
										className={cn(
											"size-2 rounded-full",
											entry.dotClassName ?? "bg-primary",
										)}
										aria-hidden="true"
									/>
									{entry.label}
								</span>
							))}
						</div>
					) : null}
					{peakSeries.length > 0 ? (
						<p className="mt-2 text-xs text-muted-foreground">
							{t("systemMonitor.charts.peakHint")}
						</p>
					) : null}
				</div>
			)}
		</SectionCard>
	);
}
