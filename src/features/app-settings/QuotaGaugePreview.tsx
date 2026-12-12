import { RotateCcw } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import { Switch } from "@/components/ui/switch";
import { QuotaHexGauge } from "@/components/widgets/QuotaHexGauge";
import { displayQuota, useQuotaDisplay } from "@/lib/hooks/quota-display";
import {
	GAUGE_TONES,
	getCustomGaugeColors,
	resetProviderGaugeColors,
	useQuotaGaugeColors,
} from "@/lib/hooks/quota-gauge-colors";
import {
	setProviderWeeklyBottleneck,
	useWeeklyBottleneckProviders,
	type WeeklyBottleneckProviderId,
} from "@/lib/hooks/quota-weekly-bottleneck";
import { cn } from "@/lib/utils/utils";
import { ToneField } from "./QuotaPreviewToneField";
import { VariantValues } from "./QuotaPreviewValues";
import { QuotaProviderRail } from "./QuotaProviderRail";
import {
	PROVIDER_PREVIEWS,
	type ProviderPreview,
	supportsWeeklyBottleneck,
	variantPlan,
	variantValues,
	visibleVariants,
} from "./quota-preview-data";

type GaugeColors = ReturnType<typeof useQuotaGaugeColors>;

/** Right detail: the selected provider's states, tones and reset. */
function ProviderDetail({
	provider,
	gaugeColors,
}: {
	provider: ProviderPreview;
	gaugeColors: GaugeColors;
}) {
	const { t } = useTranslation();
	const preference = useQuotaDisplay();
	const bottleneckProviders = useWeeklyBottleneckProviders();
	const current = gaugeColors[provider.id];
	const custom = getCustomGaugeColors(provider.id, gaugeColors);
	const bottleneckSupported = supportsWeeklyBottleneck(provider);
	const bottleneckId = provider.id as WeeklyBottleneckProviderId;
	const bottleneckEnabled = bottleneckProviders[bottleneckId] ?? false;
	const variants = visibleVariants(provider, bottleneckEnabled);
	const stageLabel = (id: string) =>
		t(`settings.quota.preview.stages.${id}`, { defaultValue: id });
	const windowName = (i: number) => provider.windows[i]?.name ?? "";
	const rolesHint = t("settings.quota.preview.roles.hint", {
		defaultValue: "",
	});
	const windowRoles = provider.windows
		.map((w) => `${w.name} (${t(`settings.quota.preview.roles.${w.role}`)})`)
		.join(", ");
	const resetLabel = `${provider.title} — ${t("settings.quota.preview.colors.reset")}`;
	const bottleneckLabel = t("settings.quota.preview.bottleneck.label");
	return (
		<section aria-label={provider.title} className="min-w-0 flex-1 space-y-2">
			<div className="flex flex-wrap items-center gap-x-3 gap-y-1.5">
				<h3 className="text-sm font-semibold">
					{provider.title}
					<span className="ml-1.5 text-xs font-normal text-muted-foreground">
						{windowRoles}
						{rolesHint}
					</span>
				</h3>
				<div className="flex flex-wrap items-center gap-x-2.5 gap-y-1.5">
					{GAUGE_TONES.map((tone) => {
						const toneLabel = t(`settings.quota.preview.colors.tones.${tone}`);
						return (
							<ToneField
								key={`${provider.id}:${tone}`}
								provider={provider}
								tone={tone}
								toneLabel={toneLabel}
								value={current[tone]}
							/>
						);
					})}
				</div>
				<Button
					type="button"
					variant="ghost"
					size="sm"
					disabled={!custom}
					aria-label={resetLabel}
					title={resetLabel}
					className="ml-auto"
					onClick={() => resetProviderGaugeColors(provider.id)}
				>
					<RotateCcw aria-hidden="true" />
					{t("settings.quota.preview.colors.reset")}
				</Button>
			</div>
			{bottleneckSupported ? (
				<div className="flex items-center gap-2">
					<Switch
						id={`weekly-bottleneck-${provider.id}`}
						checked={bottleneckEnabled}
						onCheckedChange={(checked) =>
							setProviderWeeklyBottleneck(bottleneckId, checked)
						}
					/>
					<label
						htmlFor={`weekly-bottleneck-${provider.id}`}
						className="text-xs font-medium"
					>
						{bottleneckLabel}
					</label>
					<span className="text-xs text-muted-foreground">
						{t("settings.quota.preview.bottleneck.hint")}
					</span>
				</div>
			) : null}
			<div className="grid grid-cols-3 gap-1 lg:grid-cols-6">
				{variants.map((variant) => {
					const shown = variantValues(provider, variant).map((v) =>
						displayQuota(v.raw, preference, provider.id),
					);
					const seg = (i: number) =>
						`${windowName(i)} ${shown[i]?.value === null || shown[i] === undefined ? "—" : `${shown[i].value}%`} ${shown[i]?.label ?? ""}`;
					const label = `${provider.title} ${stageLabel(variant.id)}: ${seg(0)}, ${seg(1)}`;
					return (
						<div
							key={variant.id}
							className="flex flex-col items-center gap-0.5 rounded-md border border-border bg-card px-1 py-2 text-center"
						>
							<QuotaHexGauge
								plan={variantPlan(provider, variant)}
								label={label}
								className="size-14"
								colors={gaugeColors[provider.id]}
							/>
							<p className="text-xs font-medium">{stageLabel(variant.id)}</p>
							<VariantValues
								provider={provider}
								variant={variant}
								colors={gaugeColors[provider.id]}
							/>
						</div>
					);
				})}
			</div>
		</section>
	);
}

/**
 * Consumption preview of the hexagonal gauge, rebuilt as a provider rail +
 * detail: pick a provider on the left, see its states and edit its tones.
 */
export function QuotaGaugePreview({ className }: { className?: string }) {
	const { t } = useTranslation();
	const gaugeColors = useQuotaGaugeColors();
	const first = PROVIDER_PREVIEWS[0] as ProviderPreview;
	const [selectedId, setSelectedId] = useState<ProviderPreview["id"]>(first.id);
	const selected = PROVIDER_PREVIEWS.find((p) => p.id === selectedId) ?? first;
	return (
		<div className={cn("space-y-3", className)}>
			<h2 className="text-sm font-medium">
				{t("settings.quota.preview.heading")}
			</h2>
			<div className="flex flex-col gap-2.5 md:flex-row md:gap-3">
				<nav
					aria-label={t("settings.quota.preview.providers")}
					className="shrink-0 md:w-40"
				>
					<QuotaProviderRail
						selectedId={selected.id}
						onSelect={setSelectedId}
						gaugeColors={gaugeColors}
					/>
				</nav>
				<ProviderDetail provider={selected} gaugeColors={gaugeColors} />
			</div>
		</div>
	);
}
