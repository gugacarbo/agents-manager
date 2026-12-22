import { X } from "lucide-react";
import { useTranslation } from "react-i18next";
import { SectionCard } from "@/components/patterns";
import { Button } from "@/components/ui/button";
import type { AiModel } from "@/lib/ipc/ai-models";
import { modelFamilyKey } from "./model-families";
import { cost, quality, speed } from "./model-metrics";

export type MetricFormat = (n: number | null | undefined) => string;

function familyTitle(model: AiModel) {
	const match = /^(.*?)\s*\(([^()]*)\)\s*$/.exec(model.name);
	if (!match?.[1] || !match[2]) return model.name;
	const [, name, settings] = match;
	const [, ...sharedSettings] = settings.split(",").map((part) => part.trim());
	return sharedSettings.length
		? `${name} (${sharedSettings.join(", ")})`
		: name;
}

function effortLabel(model: AiModel) {
	return /\(([^(),]+)/.exec(model.name)?.[1]?.trim() ?? model.name;
}

export function ModelComparison({
	models,
	toggle,
	num,
	usd,
}: {
	models: AiModel[];
	toggle: (id: string) => void;
	num: MetricFormat;
	usd: MetricFormat;
}) {
	const { t } = useTranslation();
	const metricColumns = [
		{
			key: "quality",
			label: "aiModels.quality",
			value: quality,
			format: num,
			higher: true,
		},
		{
			key: "cost",
			label: "aiModels.cost",
			value: cost,
			format: usd,
			higher: false,
		},
		{
			key: "speed",
			label: "aiModels.speed",
			value: speed,
			format: num,
			higher: true,
		},
		{
			key: "input",
			label: "aiModels.input",
			value: (model: AiModel) => model.pricing?.price_1m_input_tokens ?? null,
			format: usd,
			higher: false,
		},
		{
			key: "output",
			label: "aiModels.output",
			value: (model: AiModel) => model.pricing?.price_1m_output_tokens ?? null,
			format: usd,
			higher: false,
		},
	] as const;
	const bestValues = new Map(
		metricColumns.map((metric) => {
			const values = models
				.map(metric.value)
				.filter((value): value is number => value != null);
			const best = values.length
				? metric.higher
					? Math.max(...values)
					: Math.min(...values)
				: null;
			return [metric.key, best] as const;
		}),
	);
	const groups = new Map<string, AiModel[]>();
	for (const model of models) {
		const key = modelFamilyKey(model) ?? `model:${model.id}`;
		groups.set(key, [...(groups.get(key) ?? []), model]);
	}

	return (
		<SectionCard
			title={t("aiModels.compare")}
			meta={t("aiModels.limit", { count: models.length })}
			flush
			className="h-full"
		>
			{models.length ? (
				<div className="divide-y divide-border/60">
					{[...groups.entries()].map(([key, variants]) => {
						const first = variants[0];
						if (!first) return null;
						const grouped = variants.length > 1;
						return (
							<section key={key} className="min-w-0 px-3 py-3 sm:px-4">
								<header className="mb-2 flex items-start justify-between gap-3">
									<div className="min-w-0">
										<h3 className="wrap-break-word text-sm font-medium">
											{grouped ? familyTitle(first) : first.name}
										</h3>
										<p className="text-xs text-muted-foreground">
											{first.model_creator?.name ?? "—"}
										</p>
									</div>
									{grouped ? (
										<span className="shrink-0 text-xs text-muted-foreground">
											{t("aiModels.effortCount", { count: variants.length })}
										</span>
									) : (
										<Button
											size="sm"
											variant="ghost"
											className="size-8 shrink-0 p-0"
											aria-label={t("aiModels.removeModel", {
												name: first.name,
											})}
											onClick={() => toggle(first.id)}
										>
											<X className="size-4" />
										</Button>
									)}
								</header>
								{!grouped && (
									<dl className="grid grid-cols-2 gap-x-4 gap-y-2">
										{metricColumns.map((metric) => {
											const value = metric.value(first);
											const isBest =
												value != null && value === bestValues.get(metric.key);
											return (
												<div key={metric.key} className="min-w-0">
													<dt className="text-xs leading-4 text-muted-foreground">
														{t(metric.label)}
													</dt>
													<dd
														className={`text-sm tabular-nums ${isBest ? "font-semibold text-foreground" : "text-muted-foreground"}`}
													>
														{metric.format(value)}
														{isBest && (
															<span className="sr-only">
																{" "}
																{t("aiModels.best")}
															</span>
														)}
													</dd>
												</div>
											);
										})}
									</dl>
								)}
								{grouped && (
									<div className="overflow-x-auto">
										<table className="w-full min-w-80 table-fixed text-left text-xs">
											<thead>
												<tr className="border-b border-border text-muted-foreground">
													<th
														scope="col"
														className="w-16 px-1 py-2 font-normal"
													>
														{t("aiModels.effort")}
													</th>
													{metricColumns.slice(0, 3).map((metric) => (
														<th
															key={metric.key}
															className="px-1 py-2 font-normal"
															scope="col"
														>
															{t(metric.label)}
														</th>
													))}
													<th scope="col" className="px-1 py-2 font-normal">
														{t("aiModels.inputOutput")}
													</th>
												</tr>
											</thead>
											<tbody className="divide-y divide-border/50">
												{variants.map((model) => (
													<tr key={model.id}>
														<th
															scope="row"
															className="px-1 py-2 text-left font-medium"
														>
															<span>{effortLabel(model)}</span>
															<Button
																size="sm"
																variant="ghost"
																className="size-7 shrink-0 p-0"
																aria-label={t("aiModels.removeModel", {
																	name: model.name,
																})}
																onClick={() => toggle(model.id)}
															>
																<X className="size-3.5" />
															</Button>
														</th>
														{metricColumns.slice(0, 3).map((metric) => {
															const value = metric.value(model);
															const isBest =
																value != null &&
																value === bestValues.get(metric.key);
															return (
																<td
																	key={metric.key}
																	className={`whitespace-nowrap px-1 py-2 tabular-nums ${isBest ? "font-semibold text-foreground" : "text-muted-foreground"}`}
																>
																	{metric.format(value)}
																	{isBest && (
																		<span className="sr-only">
																			{" "}
																			{t("aiModels.best")}
																		</span>
																	)}
																</td>
															);
														})}
														<td className="whitespace-nowrap px-1 py-2 tabular-nums text-muted-foreground">
															{usd(model.pricing?.price_1m_input_tokens)} /{" "}
															{usd(model.pricing?.price_1m_output_tokens)}
														</td>
													</tr>
												))}
											</tbody>
										</table>
									</div>
								)}
							</section>
						);
					})}
				</div>
			) : (
				<p className="px-4 pb-5 text-sm text-muted-foreground sm:px-6">
					{t("aiModels.selectHint")}
				</p>
			)}
		</SectionCard>
	);
}
