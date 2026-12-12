import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import { QuotaHexGauge } from "@/components/widgets/QuotaHexGauge";
import {
	getCustomGaugeColors,
	type QuotaGaugeColors,
} from "@/lib/hooks/quota-gauge-colors";
import { cn } from "@/lib/utils/utils";
import {
	PROVIDER_PREVIEWS,
	type PreviewVariant,
	type ProviderPreview,
	variantPlan,
} from "./quota-preview-data";

/** Left rail: one button per provider with a mini “Normal” gauge preview. */
export function QuotaProviderRail({
	selectedId,
	onSelect,
	gaugeColors,
}: {
	selectedId: ProviderPreview["id"];
	onSelect: (id: ProviderPreview["id"]) => void;
	gaugeColors: QuotaGaugeColors;
}) {
	const { t } = useTranslation();
	return (
		<ul className="flex gap-1 overflow-x-auto pb-1 md:flex-col md:overflow-visible md:pb-0">
			{PROVIDER_PREVIEWS.map((provider) => {
				const selected = provider.id === selectedId;
				const custom = getCustomGaugeColors(provider.id, gaugeColors);
				const label = `${provider.title}${custom ? ` — ${t("settings.quota.preview.colors.custom")}` : ""}`;
				const normal = provider.variants[1] as PreviewVariant;
				return (
					<li key={provider.id} className="shrink-0 md:shrink">
						<Button
							type="button"
							variant={selected ? "secondary" : "ghost"}
							aria-pressed={selected}
							aria-label={label}
							title={label}
							onClick={() => onSelect(provider.id)}
							className={cn(
								"h-auto w-full justify-start gap-2 px-2 py-1.5",
								!selected && "text-muted-foreground",
							)}
						>
							<QuotaHexGauge
								plan={variantPlan(provider, normal)}
								label=""
								className="size-6 shrink-0"
								colors={gaugeColors[provider.id]}
							/>
							<span className="min-w-0 flex-1 truncate text-left">
								{provider.title}
							</span>
						</Button>
					</li>
				);
			})}
		</ul>
	);
}
