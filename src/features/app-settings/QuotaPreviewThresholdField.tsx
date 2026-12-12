import { RotateCcw } from "lucide-react";
import { useId } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import { Slider } from "@/components/ui/slider";
import {
	type GaugeThresholds,
	isCustomGaugeThresholds,
	normalizeGaugeThresholds,
	resetGaugeThresholds,
	setGaugeThresholds,
} from "@/lib/hooks/quota-gauge-thresholds";

type ThresholdField = keyof GaugeThresholds;

/** One shared threshold slider (ring/fill × warning/critical). */
function ThresholdSlider({
	field,
	label,
	value,
	min,
	max,
	thresholds,
}: {
	field: ThresholdField;
	label: string;
	value: number;
	min: number;
	max: number;
	thresholds: GaugeThresholds;
}) {
	const { t } = useTranslation();
	const labelId = useId();
	return (
		<div className="min-w-0 space-y-1">
			<div className="flex items-baseline justify-between gap-2">
				<span
					id={labelId}
					className="text-2xs font-medium text-muted-foreground"
				>
					{label}
				</span>
				<span className="text-2xs tabular-nums text-muted-foreground">
					{t("settings.quota.preview.thresholdSettings.fromPct", {
						value,
					})}
				</span>
			</div>
			<Slider
				thumbLabelledBy={labelId}
				value={[value]}
				min={min}
				max={max}
				step={1}
				aria-label={label}
				onValueChange={(values) => {
					const next = values[0];
					if (next === undefined) return;
					setGaugeThresholds({ ...thresholds, [field]: next });
				}}
			/>
		</div>
	);
}

/**
 * Shared tier thresholds for every provider: the outer ring and the inner
 * fill each get warning/critical sliders that move both the tone switch
 * point and the drain curve of the preview.
 */
export function GaugeThresholdSettings({
	thresholds,
}: {
	thresholds: GaugeThresholds;
}) {
	const { t } = useTranslation();
	const normalized = normalizeGaugeThresholds(thresholds);
	const custom = isCustomGaugeThresholds(normalized);
	const resetLabel = t("settings.quota.preview.thresholdSettings.reset");
	return (
		<section
			aria-label={t("settings.quota.preview.thresholdSettings.heading")}
			className="space-y-2 rounded-lg border border-border/70 bg-muted/20 p-3"
		>
			<div className="flex items-center justify-between gap-2">
				<h3 className="text-xs font-medium">
					{t("settings.quota.preview.thresholdSettings.heading")}
				</h3>
				<Button
					type="button"
					variant="ghost"
					size="sm"
					disabled={!custom}
					aria-label={resetLabel}
					title={resetLabel}
					className="h-6 px-1.5 text-2xs"
					onClick={() => resetGaugeThresholds()}
				>
					<RotateCcw aria-hidden="true" className="size-3" />
					{resetLabel}
				</Button>
			</div>
			<p className="text-2xs leading-relaxed text-muted-foreground">
				{t("settings.quota.preview.thresholdSettings.hint")}
			</p>
			<div className="space-y-2">
				<p className="text-2xs font-medium text-muted-foreground">
					{t("settings.quota.preview.thresholdSettings.ring")}
				</p>
				<div className="grid grid-cols-2 gap-x-3 gap-y-3">
					<ThresholdSlider
						field="ringWarningPct"
						label={t("settings.quota.preview.thresholdSettings.warning")}
						value={normalized.ringWarningPct}
						min={1}
						max={normalized.ringCriticalPct}
						thresholds={normalized}
					/>
					<ThresholdSlider
						field="ringCriticalPct"
						label={t("settings.quota.preview.thresholdSettings.critical")}
						value={normalized.ringCriticalPct}
						min={normalized.ringWarningPct}
						max={99}
						thresholds={normalized}
					/>
				</div>
			</div>
			<div className="space-y-2">
				<p className="text-2xs font-medium text-muted-foreground">
					{t("settings.quota.preview.thresholdSettings.fill")}
				</p>
				<div className="grid grid-cols-2 gap-x-3 gap-y-3">
					<ThresholdSlider
						field="fillWarningPct"
						label={t("settings.quota.preview.thresholdSettings.warning")}
						value={normalized.fillWarningPct}
						min={1}
						max={normalized.fillCriticalPct}
						thresholds={normalized}
					/>
					<ThresholdSlider
						field="fillCriticalPct"
						label={t("settings.quota.preview.thresholdSettings.critical")}
						value={normalized.fillCriticalPct}
						min={normalized.fillWarningPct}
						max={99}
						thresholds={normalized}
					/>
				</div>
			</div>
		</section>
	);
}
