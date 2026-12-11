import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import { QuotaHexGauge } from "@/components/widgets/QuotaHexGauge";
import { displayQuota, useQuotaDisplay } from "@/lib/hooks/quota-display";
import {
	GAUGE_TONES,
	getCustomGaugeColors,
	resetProviderGaugeColors,
	setProviderGaugeColors,
	useQuotaGaugeColors,
} from "@/lib/hooks/quota-gauge-colors";
import {
	primaryWindow,
	quotaIconPlanFromUsage,
	quotaIconPlanFromWindows,
	secondaryWindow,
} from "@/lib/ipc/quota-icon-plan-from-usage";
import { cn } from "@/lib/utils/utils";
import {
	LEGEND,
	PROVIDER_PREVIEWS,
	type ProviderPreview,
	TIER_TEXT_CLASS,
	tierOf,
} from "./quota-preview-data";

function SectionHeader({ provider }: { provider: ProviderPreview }) {
	const { t } = useTranslation();
	return (
		<div className="flex flex-wrap items-center gap-x-2 gap-y-1">
			<h3 className="text-sm font-semibold">{provider.title}</h3>
			<ul className="flex flex-wrap gap-1.5" aria-label={provider.title}>
				{provider.windows.map((window) => (
					<li
						key={window.name}
						className="flex items-center gap-1 rounded-md border border-border bg-muted/40 px-1.5 py-px"
					>
						<span className="text-2xs font-semibold">{window.name}</span>
						<span className="text-2xs text-muted-foreground">
							{t(`settings.quota.preview.roles.${window.role}`)}
						</span>
					</li>
				))}
			</ul>
		</div>
	);
}

function WindowLimits({
	provider,
	primary,
	secondary,
}: {
	provider: ProviderPreview;
	primary: number | null;
	secondary: number | null;
}) {
	const preference = useQuotaDisplay();
	return (
		<ul className="w-full space-y-px">
			{provider.windows.map((window, index) => {
				const raw = index === 0 ? primary : secondary;
				const shown = displayQuota(raw, preference, provider.id);
				const tier = tierOf(raw);
				return (
					<li
						key={window.name}
						className="flex items-baseline justify-between gap-2"
					>
						<span className="text-2xs text-muted-foreground">
							{window.name}
						</span>
						<span
							className={cn(
								"text-2xs font-semibold tabular-nums",
								tier ? TIER_TEXT_CLASS[tier] : "text-muted-foreground",
							)}
						>
							{shown.value === null ? "—" : `${shown.value}%`}
							<span className="ml-1 text-2xs font-normal text-muted-foreground">
								{shown.label}
							</span>
						</span>
					</li>
				);
			})}
		</ul>
	);
}

function ProviderColorEditor({ provider }: { provider: ProviderPreview }) {
	const { t } = useTranslation();
	const gaugeColors = useQuotaGaugeColors();
	const current = gaugeColors[provider.id];
	const custom = getCustomGaugeColors(provider.id, gaugeColors);
	return (
		<div className="flex flex-wrap items-center gap-x-3 gap-y-1.5">
			{GAUGE_TONES.map((tone) => (
				<label
					key={tone}
					className="flex items-center gap-1.5 text-2xs font-medium text-muted-foreground"
				>
					<input
						type="color"
						aria-label={`${provider.title} ${t(`settings.quota.preview.colors.tones.${tone}`)}`}
						value={current[tone]}
						className="size-6 shrink-0 cursor-pointer rounded border border-border bg-transparent p-0"
						onChange={(event) =>
							setProviderGaugeColors(provider.id, {
								[tone]: event.target.value,
							})
						}
					/>
					<span>{t(`settings.quota.preview.colors.tones.${tone}`)}</span>
					<span className="font-mono tabular-nums">{current[tone]}</span>
				</label>
			))}
			{custom ? (
				<Button
					type="button"
					variant="link"
					size="sm"
					className="h-auto p-0 text-2xs font-medium text-muted-foreground"
					onClick={() => resetProviderGaugeColors(provider.id)}
				>
					{t("settings.quota.preview.colors.reset")}
				</Button>
			) : null}
		</div>
	);
}

function ProviderSection({ provider }: { provider: ProviderPreview }) {
	const { t } = useTranslation();
	const preference = useQuotaDisplay();
	const gaugeColors = useQuotaGaugeColors();
	const stageLabel = (stageId: string) =>
		t(`settings.quota.preview.stages.${stageId}`, { defaultValue: stageId });
	const windowName = (index: number) => provider.windows[index]?.name ?? "";
	return (
		<section aria-label={provider.title} className="space-y-1.5">
			<SectionHeader provider={provider} />
			<ProviderColorEditor provider={provider} />
			<div className="flex flex-wrap gap-1.5">
				{provider.variants.map((variant) => {
					const plan =
						provider.id === "claude"
							? quotaIconPlanFromUsage(
									variant.primary,
									variant.secondary,
									variant.bottleneck.kind === "secondaryCeiling",
								)
							: quotaIconPlanFromWindows(
									[
										primaryWindow(variant.primary),
										secondaryWindow(variant.secondary),
									],
									variant.bottleneck,
								);
					const shownPrimary = displayQuota(
						variant.primary,
						preference,
						provider.id,
					);
					const shownSecondary = displayQuota(
						variant.secondary,
						preference,
						provider.id,
					);
					const pct = (value: number | null) =>
						value === null ? "—" : `${value}%`;
					const label = `${provider.title} ${stageLabel(variant.id)}: ${windowName(0)} ${pct(shownPrimary.value)} ${shownPrimary.label}, ${windowName(1)} ${pct(shownSecondary.value)} ${shownSecondary.label}`;
					return (
						<div
							key={variant.id}
							className="flex w-28 flex-col items-center gap-1 rounded-lg border border-border bg-card px-2 py-2 text-center"
						>
							<QuotaHexGauge
								plan={plan}
								label={label}
								className="size-9"
								colors={getCustomGaugeColors(provider.id, gaugeColors)}
							/>
							<p className="text-2xs font-medium">{stageLabel(variant.id)}</p>
							<WindowLimits
								provider={provider}
								primary={variant.primary}
								secondary={variant.secondary}
							/>
						</div>
					);
				})}
			</div>
		</section>
	);
}

function ThresholdLegend() {
	const { t } = useTranslation();
	return (
		<div className="flex flex-wrap items-center gap-x-3 gap-y-1">
			<p className="text-2xs font-medium text-muted-foreground">
				{t("settings.quota.preview.thresholds.heading")}
			</p>
			<ul className="flex flex-wrap gap-x-3 gap-y-0.5">
				{LEGEND.map((tier) => (
					<li key={tier.id} className="flex items-center gap-1">
						<span className={cn("size-2 rounded-full", tier.dotClass)} />
						<span className="text-2xs text-muted-foreground">
							{t(`settings.quota.preview.thresholds.${tier.id}`)}
						</span>
					</li>
				))}
			</ul>
		</div>
	);
}

/** Consumption preview of the hexagonal gauge for every provider. */
export function QuotaGaugePreview({ className }: { className?: string }) {
	const { t } = useTranslation();
	return (
		<div className={cn("space-y-3.5", className)}>
			<div>
				<p className="text-sm font-medium">
					{t("settings.quota.preview.heading")}
				</p>
				<p className="mt-0.5 text-xs text-muted-foreground">
					{t("settings.quota.preview.description")}
				</p>
				<p className="mt-0.5 text-xs text-muted-foreground">
					{t("settings.quota.preview.colors.description")}
				</p>
			</div>
			<ThresholdLegend />
			{PROVIDER_PREVIEWS.map((provider) => (
				<ProviderSection key={provider.id} provider={provider} />
			))}
		</div>
	);
}
