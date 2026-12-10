import { AccountQuotaRow } from "@/components/patterns/AccountQuotaLayout";
import { displayQuota, useQuotaDisplay } from "@/lib/hooks/quota-display";
import type { AccountUsage_Serialize } from "@/lib/ipc/claude-accounts";
import { formatResetClock } from "@/lib/utils/quota-reset";
import { toUsedPercent } from "./quota-usage";

export function formatClaudeQuotaTimestamp(value: string | null): string {
	if (!value) return "Unavailable";
	const date = new Date(value);
	return Number.isNaN(date.getTime()) ? "Unavailable" : date.toLocaleString();
}

function QuotaWindow({
	label,
	shortLabel,
	used,
	resetAt,
	includeDate = false,
}: {
	label: string;
	shortLabel: string;
	used: number | null;
	resetAt: string | null;
	includeDate?: boolean;
}) {
	const preference = useQuotaDisplay();
	const shown = displayQuota(toUsedPercent(used), preference, "claude");
	return (
		<AccountQuotaRow
			label={label}
			shortLabel={shortLabel}
			percent={shown.value}
			meaning={shown.label}
			reset={formatResetClock(resetAt, includeDate)}
		/>
	);
}

export function ClaudeAccountQuotas({
	usage,
}: {
	usage: AccountUsage_Serialize;
}) {
	return (
		<div className="grid gap-2">
			<QuotaWindow
				label="5-hour quota"
				shortLabel="5h"
				used={usage.session}
				resetAt={usage.sessionReset}
			/>
			<QuotaWindow
				label="7-day quota"
				shortLabel="7d"
				used={usage.weekly}
				resetAt={usage.weeklyReset}
				includeDate
			/>
		</div>
	);
}
