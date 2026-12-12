import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import { QuotaHexGauge } from "@/components/widgets/QuotaHexGauge";
import {
	getCustomGaugeColors,
	type QuotaGaugeColors,
} from "@/lib/hooks/quota-gauge-colors";
import type { GaugeThresholds } from "@/lib/hooks/quota-gauge-thresholds";
import { cn } from "@/lib/utils/utils";
import {
	PROVIDER_PREVIEWS,
	type PreviewVariant,
	type ProviderPreview,
	variantPlan,
} from "./quota-preview-data";

/** Horizontal provider tabs with a compact “Normal” gauge for each service. */
export function QuotaProviderRail({
	selectedId,
	onSelect,
	gaugeColors,
	gaugeThresholds,
}: {
	selectedId: ProviderPreview["id"];
	onSelect: (id: ProviderPreview["id"]) => void;
	gaugeColors: QuotaGaugeColors;
	gaugeThresholds: GaugeThresholds;
}) {
	const { t } = useTranslation();
	return (
		<ul className="flex gap-1 overflow-x-auto rounded-lg bg-muted/40 p-1">
			{PROVIDER_PREVIEWS.map((provider) => {
				const selected = provider.id === selectedId;
				const custom = getCustomGaugeColors(provider.id, gaugeColors);
				const label = `${provider.title}${custom ? ` — ${t("settings.quota.preview.colors.custom")}` : ""}`;
				const normal = provider.variants[1] as PreviewVariant;
				return (
					<li key={provider.id} className="shrink-0">
						<Button
							type="button"
							variant={selected ? "secondary" : "ghost"}
							size="sm"
							aria-pressed={selected}
							aria-label={label}
							title={label}
							onClick={() => onSelect(provider.id)}
							className={cn(
								"w-full justify-start gap-1.5",
								!selected && "text-muted-foreground",
							)}
						>
							<QuotaHexGauge
								plan={variantPlan(provider, normal, gaugeThresholds)}
								label=""
								className="size-5 shrink-0"
								colors={gaugeColors[provider.id]}
							/>
							<span className="min-w-0 truncate text-left">
								{provider.title}
							</span>
							{custom ? (
								<span
									aria-hidden="true"
									className="size-1.5 shrink-0 rounded-full bg-primary"
								/>
							) : null}
						</Button>
					</li>
				);
			})}
		</ul>
	);
}
