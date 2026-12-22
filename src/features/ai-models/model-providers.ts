import type { AiModel } from "@/lib/ipc/ai-models";

export const providerName = (model: AiModel) => model.model_creator?.name ?? "";

export function providerSeries(models: AiModel[]) {
	const counts = new Map<string, number>();
	for (const model of models) {
		const name = providerName(model);
		if (name) counts.set(name, (counts.get(name) ?? 0) + 1);
	}
	return [...counts.entries()]
		.sort((a, b) => b[1] - a[1] || (a[0] < b[0] ? -1 : a[0] > b[0] ? 1 : 0))
		.slice(0, 5)
		.map(([name]) => name);
}

const seriesClasses = [
	"chart-1",
	"chart-2",
	"chart-3",
	"chart-4",
	"chart-5",
] as const;

export function seriesClass(
	name: string,
	series: string[],
	kind: "fill" | "stroke" | "bg",
) {
	const index = series.indexOf(name);
	const color = seriesClasses[index] ?? "chart-other";
	const classes = {
		fill: {
			"chart-1": "fill-chart-1",
			"chart-2": "fill-chart-2",
			"chart-3": "fill-chart-3",
			"chart-4": "fill-chart-4",
			"chart-5": "fill-chart-5",
			"chart-other": "fill-chart-other",
		},
		stroke: {
			"chart-1": "stroke-chart-1",
			"chart-2": "stroke-chart-2",
			"chart-3": "stroke-chart-3",
			"chart-4": "stroke-chart-4",
			"chart-5": "stroke-chart-5",
			"chart-other": "stroke-chart-other",
		},
		bg: {
			"chart-1": "bg-chart-1",
			"chart-2": "bg-chart-2",
			"chart-3": "bg-chart-3",
			"chart-4": "bg-chart-4",
			"chart-5": "bg-chart-5",
			"chart-other": "bg-chart-other",
		},
	};
	return classes[kind][color];
}
