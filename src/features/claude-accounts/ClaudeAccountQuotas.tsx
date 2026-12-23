import { useTranslation } from "react-i18next";
import { AccountQuotaRow } from "@/components/patterns/AccountQuotaLayout";
import { displayQuota, useQuotaDisplay } from "@/lib/hooks/quota-display";
import type { AccountUsage_Serialize } from "@/lib/ipc/claude-accounts";
import { formatResetClock } from "@/lib/utils/quota-reset";
import { toUsedPercent } from "./quota-usage";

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
			meaning={shown.meaning}
			reset={formatResetClock(resetAt, includeDate)}
		/>
	);
}

export function ClaudeAccountQuotas({
	usage,
}: {
	usage: AccountUsage_Serialize;
}) {
	const { t } = useTranslation();
	return (
		<fieldset className="grid gap-2">
			<legend className="sr-only">{t("accounts.claude.quota.windows")}</legend>
			<QuotaWindow
				label={t("accounts.claude.quota.fiveHour")}
				shortLabel={t("accounts.quota.shortFiveHour")}
				used={usage.session}
				resetAt={usage.sessionReset}
			/>
			<QuotaWindow
				label={t("accounts.claude.quota.sevenDay")}
				shortLabel={t("accounts.quota.shortSevenDay")}
				used={usage.weekly}
				resetAt={usage.weeklyReset}
				includeDate
			/>
		</fieldset>
	);
}
