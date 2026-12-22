// biome-ignore-all lint/a11y/useSemanticElements: SVG chart points support keyboard button interaction.
import { useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { SectionCard } from "@/components/patterns";
import type { AiModel } from "@/lib/ipc/ai-models";
import { ModelChartControls } from "./ModelChartControls";
import { ModelChartPlot } from "./ModelChartPlot";
import { cost, quality, speed } from "./model-metrics";
import { providerName } from "./model-providers";

export function ModelLandscape({
	models: filtered,
	series,
	selected,
	toggle,
	num,
	usd,
}: {
	models: AiModel[];
	series: string[];
	selected: string[];
	toggle: (id: string) => void;
	num: (n: number | null | undefined) => string;
	usd: (n: number | null | undefined) => string;
}) {
	const { t } = useTranslation();
	const [axis, setAxis] = useState<"cost" | "speed">("cost");
	const [mapProvider, setMapProvider] = useState("");
	const [activeId, setActiveId] = useState<string | null>(null);
	const activeProvider = series.includes(mapProvider) ? mapProvider : "";
	const points = useMemo(
		() =>
			filtered.filter(
				(m) =>
					(!activeProvider || providerName(m) === activeProvider) &&
					quality(m) != null &&
					(axis === "cost" ? cost(m) : speed(m)) != null,
			),
		[filtered, axis, activeProvider],
	);
	const active = points.find((m) => m.id === activeId);

	return (
		<SectionCard
			title={t("aiModels.chart")}
			meta={t("aiModels.chartHint")}
			className={selected.length ? "flex h-full flex-col" : undefined}
			contentClassName={
				selected.length && !points.length ? "flex flex-1 flex-col" : undefined
			}
		>
			<ModelChartControls
				axis={axis}
				setAxis={(value) => {
					setAxis(value);
					setActiveId(null);
				}}
				series={series}
				provider={activeProvider}
				setProvider={setMapProvider}
			/>
			{points.length ? (
				<>
					<ModelChartPlot
						points={points}
						axis={axis}
						series={series}
						selected={selected}
						toggle={toggle}
						num={num}
						usd={usd}
						setActiveId={setActiveId}
					/>
					<div className="min-h-12 rounded-md border border-border bg-muted px-3 py-2 text-xs text-muted-foreground">
						{active ? (
							<div className="flex flex-wrap items-center gap-x-4 gap-y-1">
								<strong className="text-sm text-foreground">
									{active.name}
								</strong>
								<span>{providerName(active) || "—"}</span>
								<span>
									{t("aiModels.quality")}: {num(quality(active))}
								</span>
								<span>
									{t("aiModels.cost")}: {usd(cost(active))}
								</span>
								<span>
									{t("aiModels.speed")}: {num(speed(active))}
								</span>
							</div>
						) : (
							t("aiModels.chartExploreHint")
						)}
					</div>
				</>
			) : (
				<div
					className={`flex items-center justify-center ${selected.length ? "min-h-40 flex-1 py-8" : "min-h-16 py-4"}`}
				>
					<p className="max-w-xs text-center text-sm text-muted-foreground">
						{filtered.length
							? t("aiModels.noMetrics")
							: t("aiModels.selectHint")}
					</p>
				</div>
			)}
		</SectionCard>
	);
}
