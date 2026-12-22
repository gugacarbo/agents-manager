import { useTranslation } from "react-i18next";
import { SectionCard } from "@/components/patterns";
import { Button } from "@/components/ui/button";
import type { AiModel } from "@/lib/ipc/ai-models";
import { quality } from "./model-metrics";

export function ModelCatalog({
	models: filtered,
	selected,
	toggle,
	num,
}: {
	models: AiModel[];
	selected: string[];
	toggle: (id: string) => void;
	num: (n: number | null | undefined) => string;
}) {
	const { t } = useTranslation();
	return (
		<SectionCard title={t("aiModels.catalog")} flush>
			<div className="max-h-96 overflow-auto">
				{filtered.length ? (
					filtered.map((m) => (
						<div
							key={m.id}
							className="flex items-center justify-between gap-3 border-b border-border px-4 py-2"
						>
							<div>
								<div className="font-medium">{m.name}</div>
								<div className="text-xs text-muted-foreground">
									{m.model_creator?.name ?? "—"} · {num(quality(m))}
								</div>
							</div>
							<Button
								size="sm"
								variant="outline"
								disabled={selected.length >= 4 && !selected.includes(m.id)}
								onClick={() => toggle(m.id)}
							>
								{selected.includes(m.id)
									? t("aiModels.remove")
									: t("aiModels.select")}
							</Button>
						</div>
					))
				) : (
					<p className="p-4">{t("aiModels.noMetrics")}</p>
				)}
			</div>
		</SectionCard>
	);
}
