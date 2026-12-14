import { useState } from "react";
import { useTranslation } from "react-i18next";
import { ConfirmDialog } from "@/components/patterns/ConfirmDialog";
import { Button } from "@/components/ui/button";
import { Spinner } from "@/components/ui/spinner";
import type { PlatonAccount } from "@/lib/ipc/platon-accounts";

function LimitValue({
	limit,
	remaining,
}: {
	limit: number | null;
	remaining: number | null;
}) {
	const { t } = useTranslation();
	return (
		<span className="text-muted-foreground">
			{remaining === null
				? t("accounts.common.unavailable")
				: t("accounts.platon.remainingbalance", { value: remaining })}
			{" · "}
			{limit === null
				? t("accounts.common.unavailable")
				: t("accounts.platon.limitvalue", { value: limit })}
		</span>
	);
}

function RateLimitRow({
	label,
	limit,
	remaining,
}: {
	label: string;
	limit: number | null;
	remaining: number | null;
}) {
	return (
		<div className="flex justify-between gap-3 text-sm">
			<span>{label}</span>
			<LimitValue limit={limit} remaining={remaining} />
		</div>
	);
}

export function PlatonRateLimitsPanel({
	account,
	isBusy,
	error,
	onTest,
}: {
	account: PlatonAccount;
	isBusy: boolean;
	error: string | null;
	onTest: (id: string) => void;
}) {
	const { t, i18n } = useTranslation();
	const [dialogOpen, setDialogOpen] = useState(false);
	const limits = account.rateLimits?.limits;
	const inferenceUnavailable =
		account.rateLimits !== null &&
		(!account.rateLimits.inferenceAttempted ||
			!account.rateLimits.inferenceSucceeded);
	return (
		<section
			aria-label={t("accounts.platon.ratelimits")}
			className="space-y-2 border-t border-border pt-3"
		>
			<div className="flex flex-wrap items-center justify-between gap-2">
				<div>
					<h3 className="text-sm font-medium">
						{t("accounts.platon.ratelimits")}
					</h3>
					{!account.rateLimits && (
						<p className="text-xs text-muted-foreground">
							{t("accounts.platon.unavailableuntilyouruna")}
						</p>
					)}
				</div>
				<Button
					size="sm"
					variant="outline"
					aria-label={t("accounts.platon.testratelimitsfor", {
						account: account.keyAlias?.trim() || account.name,
					})}
					disabled={isBusy}
					onClick={() => setDialogOpen(true)}
				>
					{isBusy && <Spinner aria-hidden="true" />}
					{t("accounts.platon.testratelimits")}
				</Button>
			</div>
			{limits && (
				<div className="space-y-1">
					<RateLimitRow
						label="RPM"
						limit={limits.requestsLimit}
						remaining={limits.requestsRemaining}
					/>
					<RateLimitRow
						label="TPM"
						limit={limits.tokensLimit}
						remaining={limits.tokensRemaining}
					/>
					<RateLimitRow
						label={t("accounts.platon.concurrency")}
						limit={limits.maxParallelRequestsLimit}
						remaining={limits.maxParallelRequestsRemaining}
					/>
				</div>
			)}
			{inferenceUnavailable && (
				<p className="text-xs text-muted-foreground">
					{t("accounts.platon.unavailableuntilyouruna")}
				</p>
			)}
			{error && <p className="text-sm text-destructive">{error}</p>}
			{account.rateLimits && (
				<p className="text-xs text-muted-foreground">
					{t("accounts.platon.sampled", {
						value: new Date(account.rateLimits.sampledAt).toLocaleString(
							i18n.language,
						),
					})}
				</p>
			)}
			<ConfirmDialog
				open={dialogOpen}
				onOpenChange={setDialogOpen}
				title={t("accounts.platon.testratelimits")}
				description={t("accounts.platon.testratelimitsdescription")}
				confirmLabel={t("accounts.platon.testratelimits")}
				pending={isBusy}
				onConfirm={() => {
					setDialogOpen(false);
					onTest(account.id);
				}}
			/>
		</section>
	);
}
