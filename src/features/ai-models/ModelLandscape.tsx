// biome-ignore-all lint/a11y/useSemanticElements: SVG chart points support keyboard button interaction.
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { SectionCard } from "@/components/patterns";
import { Button } from "@/components/ui/button";
import type { AiModel } from "@/lib/ipc/ai-models";
import { modelFamilyKey } from "./model-families";
import { cost, quality, speed } from "./model-metrics";

export function ModelLandscape({
	models: filtered,
	selected,
	toggle,
	num,
	usd,
}: {
	models: AiModel[];
	selected: string[];
	toggle: (id: string) => void;
	num: (n: number | null | undefined) => string;
	usd: (n: number | null | undefined) => string;
}) {
	const { t } = useTranslation();
	const [axis, setAxis] = useState<"cost" | "speed">("cost");
	const points = filtered.filter(
		(m) => quality(m) != null && (axis === "cost" ? cost(m) : speed(m)) != null,
	);
	const xValue = (m: AiModel) => (axis === "cost" ? cost(m) : speed(m)) ?? 0;
	const maxX = Math.max(1, ...points.map(xValue));
	const maxY = Math.max(100, ...points.map((m) => quality(m) ?? 0));
	const pos = (m: AiModel) => ({
		x: 55 + (xValue(m) / maxX) * 650,
		y: 250 - ((quality(m) ?? 0) / maxY) * 220,
	});
	const groups = new Map<string, AiModel[]>();
	for (const m of points) {
		const key = modelFamilyKey(m);
		if (key !== null) groups.set(key, [...(groups.get(key) ?? []), m]);
	}
	return (
		<SectionCard title={t("aiModels.chart")} meta={t("aiModels.chartHint")}>
			<div className="mb-3 flex gap-2">
				<Button
					size="sm"
					variant={axis === "cost" ? "secondary" : "outline"}
					onClick={() => setAxis("cost")}
				>
					{t("aiModels.cost")}
				</Button>
				<Button
					size="sm"
					variant={axis === "speed" ? "secondary" : "outline"}
					onClick={() => setAxis("speed")}
				>
					{t("aiModels.speed")}
				</Button>
			</div>
			{points.length ? (
				<svg
					viewBox="0 0 760 300"
					className="w-full text-muted-foreground"
					aria-label={t("aiModels.chart")}
				>
					<title>{t("aiModels.chart")}</title>
					{[0, 0.25, 0.5, 0.75, 1].map((v) => (
						<g key={v}>
							<line
								x1="55"
								x2="705"
								y1={250 - v * 220}
								y2={250 - v * 220}
								stroke="currentColor"
								opacity=".18"
							/>
							<text
								x="45"
								y={254 - v * 220}
								textAnchor="end"
								fontSize="11"
								fill="currentColor"
							>
								{num(v * maxY)}
							</text>
							<text
								x={55 + v * 650}
								y="269"
								textAnchor="middle"
								fontSize="11"
								fill="currentColor"
							>
								{num(v * maxX)}
							</text>
						</g>
					))}
					{[...groups.entries()]
						.filter(([, g]) => g.length > 1)
						.map(([name, g]) => (
							<polyline
								key={name}
								points={[...g]
									.sort((a, b) => xValue(a) - xValue(b))
									.map((m) => {
										const p = pos(m);
										return `${p.x},${p.y}`;
									})
									.join(" ")}
								fill="none"
								stroke="currentColor"
								opacity=".45"
								strokeWidth="1.5"
							/>
						))}
					{points.map((m) => {
						const p = pos(m);
						return (
							<circle
								key={m.id}
								cx={p.x}
								cy={p.y}
								r={selected.includes(m.id) ? 6 : 3.5}
								fill="currentColor"
								className="cursor-pointer text-primary"
								role="button"
								tabIndex={0}
								aria-label={m.name}
								aria-pressed={selected.includes(m.id)}
								onClick={() => toggle(m.id)}
								onKeyDown={(e) => {
									if (e.key === "Enter" || e.key === " ") {
										e.preventDefault();
										toggle(m.id);
									}
								}}
							>
								<title>
									{m.name} · {num(quality(m))} ·{" "}
									{axis === "cost" ? usd(cost(m)) : num(speed(m))}
								</title>
							</circle>
						);
					})}
					<text
						x="380"
						y="294"
						textAnchor="middle"
						fill="currentColor"
						fontSize="12"
					>
						{axis === "cost" ? t("aiModels.cost") : t("aiModels.speed")}
					</text>
					<text x="12" y="18" fill="currentColor" fontSize="11">
						{t("aiModels.quality")}
					</text>
				</svg>
			) : (
				<p className="text-sm text-muted-foreground">
					{t("aiModels.noMetrics")}
				</p>
			)}
		</SectionCard>
	);
}
