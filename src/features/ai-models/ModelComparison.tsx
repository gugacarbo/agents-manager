import { X } from "lucide-react";
import { useTranslation } from "react-i18next";
import { SectionCard } from "@/components/patterns";
import { Button } from "@/components/ui/button";
import type { AiModel } from "@/lib/ipc/ai-models";
import { cost, quality, speed } from "./model-metrics";

export type MetricFormat = (n: number | null | undefined) => string;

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
	const metrics = [
		{ label: "aiModels.quality", value: quality, format: num, higher: true },
		{ label: "aiModels.cost", value: cost, format: usd, higher: false },
		{ label: "aiModels.speed", value: speed, format: num, higher: true },
		{
			label: "aiModels.input",
			value: (m: AiModel) => m.pricing?.price_1m_input_tokens ?? null,
			format: usd,
			higher: false,
		},
		{
			label: "aiModels.output",
			value: (m: AiModel) => m.pricing?.price_1m_output_tokens ?? null,
			format: usd,
			higher: false,
		},
	] as const;
	return (
		<SectionCard
			title={t("aiModels.compare")}
			meta={t("aiModels.limit", { count: models.length })}
			flush
			className="h-full"
		>
			{models.length === 4 && (
				<p
					role="status"
					className="px-4 pb-3 text-sm text-muted-foreground sm:px-6"
				>
					{t("aiModels.limitReached")}
				</p>
			)}
			{models.length ? (
				<div className="divide-y divide-border">
					{models.map((model) => (
						<article key={model.id} className="px-4 py-3 sm:px-5">
							<header className="mb-3 flex items-start justify-between gap-2">
								<div className="min-w-0">
									<h3
										className="truncate text-sm font-semibold"
										title={model.name}
									>
										{model.name}
									</h3>
									<p className="text-xs text-muted-foreground">
										{model.model_creator?.name ?? "—"}
									</p>
								</div>
								<Button
									size="sm"
									variant="ghost"
									className="size-8 shrink-0 p-0"
									aria-label={t("aiModels.removeModel", { name: model.name })}
									onClick={() => toggle(model.id)}
								>
									<X className="size-4" />
								</Button>
							</header>
							<dl className="grid grid-cols-2 gap-x-3 gap-y-2">
								{metrics.map((metric) => {
									const values = models
										.map(metric.value)
										.filter((value): value is number => value != null);
									const best =
										values.length > 1
											? metric.higher
												? Math.max(...values)
												: Math.min(...values)
											: null;
									const value = metric.value(model);
									return (
										<div key={metric.label} className="min-w-0">
											<dt className="truncate text-xs leading-4 text-muted-foreground">
												{t(metric.label)}
											</dt>
											<dd className="truncate text-sm font-medium tabular-nums">
												{value != null && value === best ? (
													<span
														className="rounded bg-success px-1 py-0.5 text-success-foreground"
														title={t("aiModels.best")}
													>
														{metric.format(value)}
														<span className="sr-only">
															{" "}
															{t("aiModels.best")}
														</span>
													</span>
												) : (
													metric.format(value)
												)}
											</dd>
										</div>
									);
								})}
							</dl>
						</article>
					))}
				</div>
			) : (
				<p className="px-4 pb-5 text-sm text-muted-foreground sm:px-6">
					{t("aiModels.selectHint")}
				</p>
			)}
		</SectionCard>
	);
}
