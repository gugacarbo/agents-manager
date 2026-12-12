import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import { Slider } from "@/components/ui/slider";
import { Switch } from "@/components/ui/switch";
import { QuotaHexGauge } from "@/components/widgets/QuotaHexGauge";
import type { ProviderGaugeColors } from "@/lib/hooks/quota-gauge-colors";
import type { GaugeThresholds } from "@/lib/hooks/quota-gauge-thresholds";
import {
	NO_BOTTLENECK,
	shouldShowWeeklyBottleneck,
	WEEKLY_BOTTLENECK,
} from "@/lib/ipc/quota-icon-plan-from-usage";
import {
	type PreviewVariant,
	type ProviderPreview,
	planForValues,
	supportsWeeklyBottleneck,
	tierOf,
	visibleVariants,
} from "./quota-preview-data";

/** One 0–100 slider driving a window's used percent in the playground. */
function UsageSlider({
	id,
	name,
	value,
	disabled,
	onChange,
}: {
	id: string;
	name: string;
	value: number | null;
	disabled: boolean;
	onChange: (next: number) => void;
}) {
	const { t } = useTranslation();
	const shown = value ?? 0;
	const shownText = disabled
		? "—"
		: t("settings.quota.preview.playground.used", { value: shown });
	return (
		<div className="flex items-center gap-2">
			<span id={id} className="w-10 shrink-0 text-xs font-medium">
				{name}
			</span>
			<Slider
				thumbLabelledBy={id}
				className="flex-1"
				value={[shown]}
				disabled={disabled}
				onValueChange={(values) => {
					const next = values[0];
					if (next !== undefined) onChange(next);
				}}
			/>
			<span className="w-16 shrink-0 text-right text-xs tabular-nums text-muted-foreground">
				{shownText}
			</span>
		</div>
	);
}

/** A single live gauge with reusable state presets and direct usage controls. */
export function InteractivePreview({
	provider,
	bottleneckEnabled,
	colors,
	thresholds,
}: {
	provider: ProviderPreview;
	bottleneckEnabled: boolean;
	colors: ProviderGaugeColors;
	thresholds: GaugeThresholds;
}) {
	const { t } = useTranslation();
	const [primary, setPrimary] = useState<number | null>(50);
	const [secondary, setSecondary] = useState<number | null>(
		provider.windows.length > 1 ? 30 : null,
	);
	const [offline, setOffline] = useState(false);
	const variants = visibleVariants(provider, bottleneckEnabled);
	const activeBottleneck =
		!offline &&
		bottleneckEnabled &&
		supportsWeeklyBottleneck(provider) &&
		shouldShowWeeklyBottleneck(primary, secondary);
	const plan = planForValues(
		provider,
		offline ? null : primary,
		offline ? null : secondary,
		activeBottleneck ? WEEKLY_BOTTLENECK : NO_BOTTLENECK,
		thresholds,
	);
	const activeVariant = variants.find((variant) => {
		if (variant.id === "offline") return offline;
		return (
			!offline &&
			primary === variant.primary &&
			secondary === variant.secondary &&
			activeBottleneck === (variant.bottleneck.kind === "secondaryCeiling")
		);
	});
	const stageLabel = (id: string) =>
		t(`settings.quota.preview.stages.${id}`, { defaultValue: id });
	const seg = (name: string, value: number | null) =>
		`${name} ${offline || value === null ? "—" : `${value}%`}`;
	const label = `${provider.title}: ${provider.windows.map((w, i) => seg(w.name, i === 0 ? primary : secondary)).join(", ")}`;
	const primaryTier = tierOf(offline ? null : primary, "ring", thresholds);
	const secondaryTier = tierOf(offline ? null : secondary, "fill", thresholds);
	const tier =
		primaryTier === "critical" || secondaryTier === "critical"
			? "critical"
			: primaryTier === "warning" || secondaryTier === "warning"
				? "warning"
				: "normal";
	const stage = plan.offline
		? stageLabel("offline")
		: plan.showExclamation
			? stageLabel("bottleneck")
			: stageLabel(activeVariant?.id === "empty" ? "empty" : tier);
	const applyVariant = (variant: PreviewVariant) => {
		if (variant.id === "offline") {
			setOffline(true);
			return;
		}
		setOffline(false);
		setPrimary(variant.primary);
		setSecondary(variant.secondary);
	};
	const changeUsage = (index: number, next: number) => {
		if (index === 0) setPrimary(next);
		else setSecondary(next);
	};
	return (
		<div className="p-3">
			<div className="flex flex-col gap-4 sm:flex-row sm:items-center">
				<div className="flex shrink-0 items-center gap-3 sm:w-24 sm:flex-col sm:gap-1.5">
					<QuotaHexGauge
						plan={plan}
						label={label}
						className="size-24"
						colors={colors}
					/>
					<p className="text-center text-xs font-medium">{stage}</p>
				</div>
				<div className="min-w-0 flex-1 space-y-2.5">
					<div className="flex items-center justify-between gap-3">
						<h4 className="text-xs font-medium">
							{t("settings.quota.preview.playground.title")}
						</h4>
						<div className="flex items-center gap-2">
							<Switch
								id={`playground-offline-${provider.id}`}
								checked={offline}
								onCheckedChange={setOffline}
							/>
							<label
								htmlFor={`playground-offline-${provider.id}`}
								className="text-xs font-medium"
							>
								{t("settings.quota.preview.playground.offline")}
							</label>
						</div>
					</div>
					{provider.windows.map((window, index) => (
						<UsageSlider
							key={window.name}
							id={`playground-${provider.id}-${index}`}
							name={window.name}
							value={index === 0 ? primary : secondary}
							disabled={offline}
							onChange={(next) => changeUsage(index, next)}
						/>
					))}
				</div>
			</div>
			<div className="mt-3 border-t border-border/70 pt-3">
				<fieldset className="min-w-0">
					<legend className="mb-1.5 text-2xs font-medium text-muted-foreground">
						{t("settings.quota.preview.playground.presets")}
					</legend>
					<div className="flex flex-wrap gap-1 rounded-md bg-muted/40 p-1">
						{variants.map((variant) => (
							<Button
								key={variant.id}
								type="button"
								variant={
									activeVariant?.id === variant.id ? "secondary" : "ghost"
								}
								size="sm"
								aria-pressed={activeVariant?.id === variant.id}
								onClick={() => applyVariant(variant)}
							>
								{stageLabel(variant.id)}
							</Button>
						))}
					</div>
				</fieldset>
			</div>
		</div>
	);
}
