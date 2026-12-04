import type { ReactNode } from "react";
import { CardHeader } from "@/components/ui/card";
import { Progress } from "@/components/ui/progress";

export function AccountQuotaHeader({
	identity,
	quotas,
	actions,
}: {
	identity: ReactNode;
	quotas: ReactNode;
	actions: ReactNode;
}) {
	return (
		<CardHeader className="grid grid-cols-[minmax(0,1fr)_minmax(0,auto)] items-center gap-2 space-y-0 p-2.5 md:grid-cols-[minmax(0,1fr)_minmax(0,2fr)_auto] md:gap-4">
			<div className="min-w-0 space-y-1">{identity}</div>
			<div className="col-span-2 col-start-1 row-start-2 min-w-0 md:col-span-1 md:col-start-2 md:row-start-1">
				{quotas}
			</div>
			<div className="col-start-2 row-start-1 flex flex-wrap items-center justify-end gap-2 md:col-start-3">
				{actions}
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
}: {
	label: string;
	shortLabel: string;
	percent: number | null;
	meaning: string;
	reset: string | null;
}) {
	return (
		// biome-ignore lint/a11y/useSemanticElements: non-form quota summary group.
		<div
			role="group"
			aria-label={label}
			className="grid grid-cols-[2rem_minmax(0,1fr)_2.5rem_5rem] items-center gap-2 text-xs tabular-nums"
		>
			<span className="text-muted-foreground" title={label}>
				{shortLabel}
			</span>
			<Progress aria-hidden="true" value={percent ?? 0} className="h-1" />
			<span
				className="text-right font-semibold"
				title={percent === null ? "Unavailable" : meaning}
			>
				<span>{percent === null ? "N/A" : `${percent}%`}</span>
				{percent !== null && <span className="sr-only"> {meaning}</span>}
			</span>
			<span className="text-right text-muted-foreground" title="Reset">
				<span className="sr-only">Reset: </span>
				{reset ?? "—"}
			</span>
		</div>
	);
}
