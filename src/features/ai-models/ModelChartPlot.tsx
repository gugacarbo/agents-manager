// biome-ignore-all lint/a11y/useSemanticElements: SVG chart points support keyboard button interaction.
import { memo, useRef } from "react";
import { useTranslation } from "react-i18next";
import type { AiModel } from "@/lib/ipc/ai-models";
import type { MetricFormat } from "./ModelComparison";
import { modelFamilyKey } from "./model-families";
import { cost, quality, speed } from "./model-metrics";
import { providerName, seriesClass } from "./model-providers";

export const ModelChartPlot = memo(function ModelChartPlot({
	points,
	axis,
	series,
	selected,
	toggle,
	num,
	usd,
	setActiveId,
}: {
	points: AiModel[];
	axis: "cost" | "speed";
	series: string[];
	selected: string[];
	toggle: (id: string) => void;
	num: MetricFormat;
	usd: MetricFormat;
	setActiveId: (id: string | null) => void;
}) {
	const { t } = useTranslation();
	const pointRefs = useRef(new Map<string, SVGCircleElement>());
	const xValue = (m: AiModel) => (axis === "cost" ? cost(m) : speed(m)) ?? 0;
	const maxX = Math.max(1, ...points.map(xValue));
	const maxY = Math.max(100, ...points.map((m) => quality(m) ?? 0));
	const pos = (m: AiModel) => ({
		x: 64 + (xValue(m) / maxX) * 650,
		y: 260 - ((quality(m) ?? 0) / maxY) * 220,
	});
	const groups = new Map<string, AiModel[]>();
	for (const m of points) {
		const key = modelFamilyKey(m);
		if (key !== null) groups.set(key, [...(groups.get(key) ?? []), m]);
	}
	function movePoint(index: number, direction: number) {
		const next = points[(index + direction + points.length) % points.length];
		if (next) {
			setActiveId(next.id);
			pointRefs.current.get(next.id)?.focus();
		}
	}
	return (
		<svg
			viewBox="0 0 760 310"
			className="mt-3 block w-full text-muted-foreground"
			aria-label={t("aiModels.chart")}
		>
			<title>{t("aiModels.chart")}</title>
			<text x="64" y="20" fill="currentColor" fontSize="12">
				{t("aiModels.quality")}
			</text>
			{[0, 0.25, 0.5, 0.75, 1].map((v) => (
				<g key={v}>
					<line
						x1="64"
						x2="714"
						y1={260 - v * 220}
						y2={260 - v * 220}
						stroke="currentColor"
						opacity=".2"
					/>
					<text
						x="53"
						y={264 - v * 220}
						textAnchor="end"
						fontSize="11"
						fill="currentColor"
					>
						{num(v * maxY)}
					</text>
					<text
						x={64 + v * 650}
						y="279"
						textAnchor="middle"
						fontSize="11"
						fill="currentColor"
					>
						{axis === "cost" ? usd(v * maxX) : num(v * maxX)}
					</text>
				</g>
			))}
			{[...groups.entries()]
				.filter(([, group]) => group.length > 1)
				.map(([name, group]) => (
					<polyline
						key={name}
						points={[...group]
							.sort((a, b) => xValue(a) - xValue(b))
							.map((m) => {
								const p = pos(m);
								return `${p.x},${p.y}`;
							})
							.join(" ")}
						fill="none"
						className={seriesClass(
							group[0]?.model_creator?.name ?? "",
							series,
							"stroke",
						)}
						opacity=".35"
						strokeWidth="1.5"
					/>
				))}
			{points.map((m, index) => {
				const p = pos(m);
				const chosen = selected.includes(m.id);
				return (
					<g key={m.id}>
						<circle
							cx={p.x}
							cy={p.y}
							r={chosen ? 6 : 3.5}
							fill="transparent"
							stroke="transparent"
							strokeWidth="28"
							vectorEffect="non-scaling-stroke"
							pointerEvents="stroke"
							tabIndex={-1}
							aria-hidden="true"
							onMouseEnter={() => setActiveId(m.id)}
							onMouseLeave={() => setActiveId(null)}
							onClick={() => toggle(m.id)}
						/>
						<circle
							ref={(el) => {
								if (el) pointRefs.current.set(m.id, el);
								else pointRefs.current.delete(m.id);
							}}
							cx={p.x}
							cy={p.y}
							r={chosen ? 6 : 3.5}
							strokeWidth="2"
							className={`cursor-pointer hover:stroke-foreground focus-visible:stroke-foreground ${seriesClass(providerName(m), series, "fill")} ${chosen ? "stroke-foreground" : ""}`}
							role="button"
							tabIndex={index === 0 ? 0 : -1}
							aria-label={m.name}
							aria-pressed={chosen}
							onMouseEnter={() => setActiveId(m.id)}
							onMouseLeave={() => setActiveId(null)}
							onFocus={() => setActiveId(m.id)}
							onBlur={() => setActiveId(null)}
							onClick={() => toggle(m.id)}
							onKeyDown={(e) => {
								if (e.key === "Enter" || e.key === " ") {
									e.preventDefault();
									toggle(m.id);
								}
								if (
									e.key === "ArrowRight" ||
									e.key === "ArrowDown" ||
									e.key === "ArrowLeft" ||
									e.key === "ArrowUp"
								) {
									e.preventDefault();
									movePoint(
										index,
										e.key === "ArrowRight" || e.key === "ArrowDown" ? 1 : -1,
									);
								}
							}}
						>
							<title>
								{m.name} · {providerName(m)} · {num(quality(m))} ·{" "}
								{axis === "cost" ? usd(cost(m)) : num(speed(m))}
							</title>
						</circle>
					</g>
				);
			})}
			<text
				x="389"
				y="303"
				textAnchor="middle"
				fill="currentColor"
				fontSize="12"
			>
				{t(`aiModels.${axis}`)}
			</text>
		</svg>
	);
});
