import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { CardHeader } from "@/components/ui/card";
import { Progress } from "@/components/ui/progress";
import {
	type QuotaMeaning,
	quotaMeaningLabel,
} from "@/lib/hooks/quota-display";
import { useQuotaGaugeThresholds } from "@/lib/hooks/quota-gauge-thresholds";
import {
	quotaWindowTone,
	shortWindowLabel,
	type UsageTone,
} from "@/lib/utils/usage-tone";
import { cn } from "@/lib/utils/utils";

const TONE_TEXT_CLASS: Record<UsageTone, string> = {
	normal: "",
	warning: "text-primary",
	critical: "text-destructive",
};

export function AccountQuotaHeader({
	identity,
	quotas,
	actions,
	aligned = false,
}: {
	identity: ReactNode;
	quotas: ReactNode;
	actions: ReactNode;
	aligned?: boolean;
}) {
	return (
		<CardHeader className="@container space-y-0 p-3.5">
			<div
				className={cn(
					"grid grid-cols-[minmax(0,1fr)_minmax(0,auto)] items-start gap-2",
					aligned
						? "@2xl:grid-cols-[minmax(12rem,1fr)_minmax(0,3fr)_minmax(12rem,1fr)] @2xl:gap-4"
						: "md:grid-cols-[minmax(0,1fr)_minmax(0,2fr)_auto] md:gap-4",
				)}
			>
				<div className="min-w-0 space-y-1">{identity}</div>
				<div
					className={cn(
						"col-span-2 col-start-1 row-start-2 min-w-0 self-center",
						aligned
							? "@2xl:col-span-1 @2xl:col-start-2 @2xl:row-start-1"
							: "md:col-span-1 md:col-start-2 md:row-start-1",
					)}
				>
					{quotas}
				</div>
				<div
					className={cn(
						"col-start-2 row-start-1 flex flex-col gap-2",
						aligned
							? "@2xl:col-start-3 @2xl:justify-self-end @2xl:min-w-24"
							: "md:col-start-3",
					)}
				>
					{actions}
				</div>
			</div>
		</CardHeader>
	);
}

export function AccountQuotaRow({
	label,
	shortLabel,
	percent,
	meaning,
	reset,
	detail,
}: {
	label: string;
	shortLabel: string;
	percent: number | null;
	/** Typed so the comparison never depends on the translated label. */
	meaning: QuotaMeaning;
	reset: string | null;
	/** Extra line below the bar (e.g. credit counters); no progress bar when null. */
	detail?: ReactNode;
}) {
	const { t } = useTranslation();
	const thresholds = useQuotaGaugeThresholds();
	const meaningLabel = quotaMeaningLabel(meaning);
	// Thresholds are defined on used quota; `meaning` says which side `percent` is.
	const tone = quotaWindowTone(
		shortWindowLabel(shortLabel),
		percent === null || meaning !== "remaining" ? percent : 100 - percent,
		thresholds,
	);
	const rounded = percent === null ? null : Math.round(percent);
	return (
		// biome-ignore lint/a11y/useSemanticElements: non-form quota summary group.
		<div
			role="group"
			aria-label={label}
			className="grid grid-cols-[minmax(0,1fr)_2.5rem_5rem] items-center gap-x-2 gap-y-px text-xs tabular-nums"
		>
			<span
				className="col-start-1 text-2xs text-muted-foreground"
				title={label}
			>
				{shortLabel}
			</span>
			<span
				className={cn(
					"col-start-2 text-right font-semibold",
					TONE_TEXT_CLASS[tone],
				)}
				title={percent === null ? t("patterns.unavailable") : meaningLabel}
			>
				<span>
					{rounded === null ? t("patterns.notavailable") : `${rounded}%`}
				</span>
				{percent !== null && <span className="sr-only"> {meaningLabel}</span>}
			</span>
			<span
				className="col-start-3 text-right text-muted-foreground"
				title={t("patterns.reset")}
			>
				<span className="sr-only">{t("patterns.reset2")}</span>
				{reset ?? "—"}
			</span>
			{detail == null ? (
				<Progress
					aria-hidden="true"
					value={percent ?? 0}
					data-tone={tone}
					className={cn(
						"col-span-full h-1",
						tone === "critical" &&
							"*:data-[slot=progress-indicator]:bg-destructive",
					)}
				/>
			) : (
				<div className="col-span-full">{detail}</div>
			)}
		</div>
	);
}
