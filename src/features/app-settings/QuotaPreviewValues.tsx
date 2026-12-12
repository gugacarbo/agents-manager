import { GaugeToneText } from "@/components/ui/gauge-tone-swatch";
import { displayQuota, useQuotaDisplay } from "@/lib/hooks/quota-display";
import type { ProviderGaugeColors } from "@/lib/hooks/quota-gauge-colors";
import { cn } from "@/lib/utils/utils";
import {
	type PreviewVariant,
	type ProviderPreview,
	tierOf,
	variantValues,
} from "./quota-preview-data";

/** "5h 50% · 7d 30%" for a preview cell, each value painted with its tier's real gauge tone. */
export function VariantValues({
	provider,
	variant,
	colors,
}: {
	provider: ProviderPreview;
	variant: PreviewVariant;
	colors: ProviderGaugeColors;
}) {
	const preference = useQuotaDisplay();
	return (
		<p className="flex flex-wrap items-center justify-center gap-x-1.5 gap-y-0.5">
			{variantValues(provider, variant).map((value, index) => {
				const shown = displayQuota(value.raw, preference, provider.id);
				const tier = tierOf(value.raw);
				const text = shown.value === null ? "—" : `${shown.value}%`;
				return (
					<span key={value.name} className="flex items-baseline gap-1">
						{index > 0 ? (
							<span aria-hidden="true" className="text-muted-foreground/60">
								·
							</span>
						) : null}
						<span className="text-2xs font-medium text-muted-foreground">
							{value.name}
						</span>
						{tier ? (
							<GaugeToneText
								color={colors[tier]}
								className="text-xs font-semibold tabular-nums"
							>
								{text}
							</GaugeToneText>
						) : (
							<span className={cn("text-xs font-semibold tabular-nums")}>
								{text}
							</span>
						)}
					</span>
				);
			})}
		</p>
	);
}
