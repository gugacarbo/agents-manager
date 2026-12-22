import { ArrowDown } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { SectionCard } from "@/components/patterns";
import { Button } from "@/components/ui/button";
import type { AiModel } from "@/lib/ipc/ai-models";
import type { MetricFormat } from "./ModelComparison";
import { modelFamilyKey } from "./model-families";
import { cost, quality, speed } from "./model-metrics";

export function ModelCatalog({
	models,
	allModels,
	selected,
	toggle,
	num,
	usd,
	groupEfforts,
	toggleMany,
}: {
	models: AiModel[];
	allModels: AiModel[];
	selected: string[];
	toggle: (id: string) => void;
	num: MetricFormat;
	usd: MetricFormat;
	groupEfforts: boolean;
	toggleMany: (ids: string[]) => void;
}) {
	const { t, i18n } = useTranslation();
	const [limit, setLimit] = useState(40);
	const dateFormat = new Intl.DateTimeFormat(i18n.resolvedLanguage, {
		dateStyle: "medium",
		timeZone: "UTC",
	});
	const sortedModels = [...models].sort((a, b) => {
		const dateA = a.release_date ?? "";
		const dateB = b.release_date ?? "";
		if (!dateA || !dateB) {
			if (dateA !== dateB) return dateA ? -1 : 1;
			return a.name.localeCompare(b.name, i18n.resolvedLanguage);
		}
		return (
			dateB.localeCompare(dateA, i18n.resolvedLanguage) ||
			a.name.localeCompare(b.name, i18n.resolvedLanguage)
		);
	});
	const selectionButton = (model: AiModel) => (
		<Button
			size="sm"
			variant={selected.includes(model.id) ? "secondary" : "outline"}
			aria-pressed={selected.includes(model.id)}
			aria-label={t(
				selected.includes(model.id)
					? "aiModels.removeModel"
					: "aiModels.selectModel",
				{ name: model.name },
			)}
			onClick={() => toggle(model.id)}
		>
			{t(selected.includes(model.id) ? "aiModels.remove" : "aiModels.select")}
		</Button>
	);
	const rows = (() => {
		if (!groupEfforts) return sortedModels.map((model) => [model]);
		const groups = new Map<string, AiModel[]>();
		for (const model of sortedModels) {
			const key = modelFamilyKey(model) ?? `model:${model.id}`;
			groups.set(key, [...(groups.get(key) ?? []), model]);
		}
		return [...groups.entries()].map(([key, filteredMembers]) => {
			if (key.startsWith("model:")) return filteredMembers;
			return allModels.filter((model) => modelFamilyKey(model) === key);
		});
	})();
	const formatRange = (
		values: Array<number | null | undefined>,
		format: MetricFormat,
	) => {
		const present = values.filter((value): value is number => value != null);
		if (!present.length) return format(null);
		const low = Math.min(...present);
		const high = Math.max(...present);
		return low === high ? format(low) : `${format(low)}–${format(high)}`;
	};
	const familyLabel = (model: AiModel) =>
		model.name.replace(/\s*\([^()]*\)\s*$/, "");
	const effortLabel = (model: AiModel) =>
		/\(([^(),]+)/.exec(model.name)?.[1]?.trim() ?? model.name;
	return (
		<SectionCard
			title={t("aiModels.catalog")}
			meta={t("aiModels.resultCount", { count: models.length })}
			flush
			className="min-w-0 overflow-x-clip"
		>
			{models.length === 0 ? (
				<p className="p-4 text-sm text-muted-foreground">
					{t("aiModels.noMetrics")}
				</p>
			) : (
				<div className="overflow-x-auto">
					<table className="w-full min-w-max table-fixed text-left text-sm">
						<thead>
							<tr className="border-y border-border bg-muted text-xs leading-4">
								<th scope="col" className="w-48 p-2.5">
									{t("aiModels.model")}
								</th>
								<th scope="col" className="w-24 p-2.5">
									{t("aiModels.provider")}
								</th>
								<th scope="col" aria-sort="descending" className="w-28 p-2.5">
									<span className="inline-flex items-center gap-1">
										{t("aiModels.releaseDate")}
										<ArrowDown className="size-3.5" aria-hidden="true" />
									</span>
								</th>
								<th scope="col" className="w-20 p-2.5">
									{t("aiModels.quality")}
								</th>
								<th scope="col" className="w-32 p-2.5">
									{t("aiModels.cost")}
								</th>
								<th scope="col" className="w-36 p-2.5">
									{t("aiModels.speed")}
								</th>
								<th scope="col" className="w-24 p-2.5">
									<span className="sr-only">{t("aiModels.select")}</span>
								</th>
							</tr>
						</thead>
						<tbody>
							{rows.slice(0, limit).map((members) => {
								const model = members[0];
								if (!model) return null;
								const grouped = members.length > 1;
								const familyKey = modelFamilyKey(model);
								const ids = (
									grouped && familyKey
										? allModels.filter(
												(member) => modelFamilyKey(member) === familyKey,
											)
										: members
								).map((member) => member.id);
								const isSelected = ids.every((id) => selected.includes(id));
								const isPartiallySelected = ids.some((id) =>
									selected.includes(id),
								);
								return (
									<tr
										key={ids.join(":")}
										className={`border-b border-border ${isPartiallySelected ? "bg-accent/25" : ""}`}
									>
										<th
											scope="row"
											className="max-w-64 truncate p-3 font-medium"
											title={model.name}
										>
											{grouped ? familyLabel(model) : model.name}
											{grouped && (
												<div className="mt-1 flex flex-wrap gap-1">
													{members.map((member) => (
														<span
															key={member.id}
															className="rounded-sm bg-muted px-1.5 py-0.5 text-xs font-normal text-muted-foreground"
														>
															{effortLabel(member)}
														</span>
													))}
												</div>
											)}
										</th>
										<td className="truncate p-3 text-muted-foreground">
											{model.model_creator?.name ?? "—"}
										</td>
										<td className="whitespace-nowrap p-3 tabular-nums">
											{model.release_date
												? dateFormat.format(
														new Date(`${model.release_date}T00:00:00Z`),
													)
												: "—"}
										</td>
										<td className="p-3 tabular-nums">
											{grouped
												? formatRange(members.map(quality), num)
												: num(quality(model))}
										</td>
										<td className="whitespace-nowrap p-3 tabular-nums">
											{grouped
												? formatRange(members.map(cost), usd)
												: usd(cost(model))}
										</td>
										<td className="p-3 tabular-nums">
											{grouped
												? formatRange(members.map(speed), num)
												: num(speed(model))}
										</td>
										<td className="p-3 text-right">
											{grouped ? (
												<Button
													size="sm"
													variant={isSelected ? "secondary" : "outline"}
													aria-pressed={isSelected}
													aria-label={t(
														isSelected
															? "aiModels.removeModelGroup"
															: "aiModels.selectModelGroup",
														{ name: familyLabel(model) },
													)}
													onClick={() => toggleMany(ids)}
												>
													{t(
														isSelected
															? "aiModels.removeAll"
															: "aiModels.selectAll",
													)}
												</Button>
											) : (
												selectionButton(model)
											)}
										</td>
									</tr>
								);
							})}
						</tbody>
					</table>
				</div>
			)}
			{rows.length > limit && (
				<div className="border-t border-border p-3 text-center">
					<Button
						variant="outline"
						size="sm"
						onClick={() => setLimit((n) => n + 40)}
					>
						{t("aiModels.showMore")}
					</Button>
				</div>
			)}
		</SectionCard>
	);
}
