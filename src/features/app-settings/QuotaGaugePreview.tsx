import { RotateCcw } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import { Switch } from "@/components/ui/switch";
import {
	GAUGE_TONES,
	getCustomGaugeColors,
	resetProviderGaugeColors,
	useQuotaGaugeColors,
} from "@/lib/hooks/quota-gauge-colors";
import {
	type GaugeThresholds,
	useQuotaGaugeThresholds,
} from "@/lib/hooks/quota-gauge-thresholds";
import {
	setProviderWeeklyBottleneck,
	useWeeklyBottleneckProviders,
	type WeeklyBottleneckProviderId,
} from "@/lib/hooks/quota-weekly-bottleneck";
import { cn } from "@/lib/utils/utils";
import { InteractivePreview } from "./QuotaPreviewPlayground";
import { GaugeThresholdSettings } from "./QuotaPreviewThresholdField";
import { ToneField } from "./QuotaPreviewToneField";
import { QuotaProviderRail } from "./QuotaProviderRail";
import {
	PROVIDER_PREVIEWS,
	type ProviderPreview,
	supportsWeeklyBottleneck,
} from "./quota-preview-data";

type GaugeColors = ReturnType<typeof useQuotaGaugeColors>;

/** Selected provider's live preview, palette and weekly-bottleneck preference. */
function ProviderDetail({
	provider,
	gaugeColors,
	gaugeThresholds,
}: {
	provider: ProviderPreview;
	gaugeColors: GaugeColors;
	gaugeThresholds: GaugeThresholds;
}) {
	const { t } = useTranslation();
	const bottleneckProviders = useWeeklyBottleneckProviders();
	const current = gaugeColors[provider.id];
	const custom = getCustomGaugeColors(provider.id, gaugeColors);
	const bottleneckSupported = supportsWeeklyBottleneck(provider);
	const bottleneckId = provider.id as WeeklyBottleneckProviderId;
	const bottleneckEnabled = bottleneckProviders[bottleneckId] ?? false;
	const windowRoles = provider.windows
		.map(
			(window) =>
				`${window.name} (${t(`settings.quota.preview.roles.${window.role}`)})`,
		)
		.join(" · ");
	const resetLabel = `${provider.title} — ${t("settings.quota.preview.colors.reset")}`;
	const bottleneckLabel = t("settings.quota.preview.bottleneck.label");
	const bottleneckHintId = `weekly-bottleneck-hint-${provider.id}`;
	return (
		<section
			aria-label={provider.title}
			className="min-w-0 flex-1 overflow-hidden rounded-lg border border-border/70"
		>
			<div className="flex flex-wrap items-center gap-x-3 gap-y-1 border-b border-border/70 px-3 py-2">
				<h3 className="text-sm font-semibold">{provider.title}</h3>
				<p className="text-xs text-muted-foreground">{windowRoles}</p>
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
			<div className="grid lg:grid-cols-[minmax(0,1fr)_17rem]">
				<InteractivePreview
					key={provider.id}
					provider={provider}
					bottleneckEnabled={bottleneckEnabled}
					colors={current}
					thresholds={gaugeThresholds}
				/>
				<div className="space-y-3 border-t border-border/70 bg-muted/20 p-3 lg:border-t-0 lg:border-l">
					<h4 className="text-xs font-medium">
						{t("settings.quota.preview.colors.heading")}
					</h4>
					<div className="grid grid-cols-2 gap-x-2 gap-y-3">
						{GAUGE_TONES.map((tone) => {
							const toneLabel = t(
								`settings.quota.preview.colors.tones.${tone}`,
							);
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
					{bottleneckSupported ? (
						<div className="flex items-start justify-between gap-3 border-t border-border/70 pt-3">
							<div className="min-w-0 space-y-0.5">
								<label
									htmlFor={`weekly-bottleneck-${provider.id}`}
									className="text-xs font-medium"
								>
									{bottleneckLabel}
								</label>
								<p
									id={bottleneckHintId}
									className="text-2xs leading-relaxed text-muted-foreground"
								>
									{t("settings.quota.preview.bottleneck.hint")}
								</p>
							</div>
							<Switch
								id={`weekly-bottleneck-${provider.id}`}
								aria-describedby={bottleneckHintId}
								checked={bottleneckEnabled}
								onCheckedChange={(checked) =>
									setProviderWeeklyBottleneck(bottleneckId, checked)
								}
							/>
						</div>
					) : null}
				</div>
			</div>
		</section>
	);
}

/** Compact provider tabs and one interactive consumption preview. */
export function QuotaGaugePreview({ className }: { className?: string }) {
	const { t } = useTranslation();
	const gaugeColors = useQuotaGaugeColors();
	const gaugeThresholds = useQuotaGaugeThresholds();
	const first = PROVIDER_PREVIEWS[0] as ProviderPreview;
	const [selectedId, setSelectedId] = useState<ProviderPreview["id"]>(first.id);
	const selected = PROVIDER_PREVIEWS.find((p) => p.id === selectedId) ?? first;
	return (
		<div className={cn("space-y-3", className)}>
			<h2 className="text-sm font-medium">
				{t("settings.quota.preview.heading")}
			</h2>
			<nav
				aria-label={t("settings.quota.preview.providers")}
				className="min-w-0"
			>
				<QuotaProviderRail
					selectedId={selected.id}
					onSelect={setSelectedId}
					gaugeColors={gaugeColors}
					gaugeThresholds={gaugeThresholds}
				/>
			</nav>
			<ProviderDetail
				provider={selected}
				gaugeColors={gaugeColors}
				gaugeThresholds={gaugeThresholds}
			/>
			<GaugeThresholdSettings thresholds={gaugeThresholds} />
		</div>
	);
}
