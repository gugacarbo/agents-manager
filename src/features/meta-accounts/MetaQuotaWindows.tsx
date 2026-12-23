import { useTranslation } from "react-i18next";
import { AccountQuotaRow } from "@/components/patterns/AccountQuotaLayout";
import { displayQuota, useQuotaDisplay } from "@/lib/hooks/quota-display";
import type { MetaAccount, MetaQuotaWindow } from "@/lib/ipc/meta-accounts";
import { formatResetClock } from "@/lib/utils/quota-reset";

function QuotaRow({
	window,
	label,
	shortLabel,
	includeDate,
}: {
	window: MetaQuotaWindow;
	label: string;
	shortLabel: string;
	includeDate: boolean;
}) {
	const preference = useQuotaDisplay();
	const shown = displayQuota(window.usedPercent, preference, "meta");
	return (
		<AccountQuotaRow
			label={label}
			shortLabel={shortLabel}
			percent={shown.value}
			meaning={shown.meaning}
			reset={formatResetClock(window.resetAt, includeDate)}
		/>
	);
}

/** Meta subscription windows (5-hour + weekly), or the pay-as-you-go note. */
export function MetaQuotaWindows({ account }: { account: MetaAccount }) {
	const { t } = useTranslation();
	const usage = account.usage;
	if (!usage) {
		return (
			<p className="text-sm text-muted-foreground">
				{t("accounts.meta.usagehasnotbeenchecked")}
			</p>
		);
	}
	if (!usage.subscriptionActive) {
		return (
			<p className="text-sm text-muted-foreground">
				{t("accounts.meta.payasyougokeynote")}{" "}
				<a
					className="underline underline-offset-2"
					href="https://dev.meta.ai/usage"
					target="_blank"
					rel="noreferrer"
				>
					{t("accounts.meta.viewusageondevmeta")}
				</a>
			</p>
		);
	}
	if (!usage.fiveHour && !usage.weekly) {
		return (
			<p className="text-sm text-muted-foreground">
				{t("accounts.meta.noquotawindowswerereturned")}
			</p>
		);
	}
	return (
		<div className="grid gap-2">
			{usage.fiveHour && (
				<QuotaRow
					window={usage.fiveHour}
					label={t("accounts.claude.quota.fiveHour")}
					shortLabel="5h"
					includeDate={false}
				/>
			)}
			{usage.weekly && (
				<QuotaRow
					window={usage.weekly}
					label={t("accounts.quota.weeklyQuota")}
					shortLabel={t("accounts.quota.weekly")}
					includeDate
				/>
			)}
		</div>
	);
}
