import { AlertCircle, RefreshCw, RotateCcw } from "lucide-react";
import {
	AccountQuotaHeader,
	AccountQuotaRow,
} from "@/components/patterns/AccountQuotaLayout";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardTitle } from "@/components/ui/card";
import { Spinner } from "@/components/ui/spinner";
import { AccountPlanBadge } from "@/components/widgets/AccountPlanBadge";
import { FavoriteAccountButton } from "@/components/widgets/FavoriteAccountButton";
import { displayQuota, useQuotaDisplay } from "@/lib/hooks/quota-display";
import type {
	CodexAccountView,
	CodexQuotaGroup,
	CodexQuotaWindow,
} from "@/lib/ipc/codex-accounts";
import { formatResetClock } from "@/lib/utils/quota-reset";

function formatDuration(minutes: number | null | undefined, fallback: string) {
	if (minutes == null || minutes < 1) return fallback;
	if (minutes % 1440 === 0) return `${minutes / 1440}d`;
	if (minutes % 60 === 0) return `${minutes / 60}h`;
	return `${minutes}m`;
}

function QuotaWindow({
	label,
	window,
}: {
	label: string;
	window: CodexQuotaWindow | null;
}) {
	const preference = useQuotaDisplay();
	const shown = displayQuota(window?.usedPercent ?? null, preference, "codex");
	const resetAt = window?.resetsAt;
	const resetClock = formatResetClock(
		resetAt == null ? null : new Date(resetAt * 1000),
		(window?.windowDurationMins ?? 0) >= 24 * 60,
	);
	return (
		<AccountQuotaRow
			label={label}
			shortLabel={formatDuration(
				window?.windowDurationMins,
				label === "Primary quota" ? "1st" : "2nd",
			)}
			percent={shown.value}
			meaning={shown.label}
			reset={resetClock}
		/>
	);
}

function QuotaGroup({
	group,
	showTitle,
}: {
	group: CodexQuotaGroup;
	showTitle: boolean;
}) {
	const title = group.name?.trim() || group.id;
	return (
		<section aria-label={title} className="space-y-1">
			{showTitle && <h3 className="text-sm font-medium">{title}</h3>}
			<div className="grid gap-2">
				{group.primary && (
					<QuotaWindow label="Primary quota" window={group.primary} />
				)}
				{group.secondary && (
					<QuotaWindow label="Secondary quota" window={group.secondary} />
				)}
			</div>
		</section>
	);
}

interface CodexAccountCardProps {
	overview?: boolean;
	account: CodexAccountView;
	fallbackTitle: string;
	isBusy: boolean;
	isRefreshing: boolean;
	isReconnecting: boolean;
	onRefresh: (id: string) => void;
	onReconnect: (id: string) => void;
}

/** Presents one isolated Codex login and the quota windows returned for it. */
export function CodexAccountCard({
	account,
	overview = false,
	fallbackTitle,
	isBusy,
	isRefreshing,
	isReconnecting,
	onRefresh,
	onReconnect,
}: CodexAccountCardProps) {
	const title = account.email?.trim() || fallbackTitle;
	const statusLabel =
		account.status === "ready"
			? "Ready"
			: account.status === "loginRequired"
				? "Login required"
				: "Unavailable";
	const plan = account.plan?.trim();
	const groups = account.quota?.groups ?? [];
	const quotas =
		account.quota && groups.length > 0 ? (
			<div className="space-y-2">
				{groups.map((group) => (
					<QuotaGroup
						key={group.id}
						group={group}
						showTitle={group.id !== "codex" || groups.length > 1}
					/>
				))}
			</div>
		) : account.quota ? (
			<p className="text-xs text-muted-foreground">
				No quota windows are available.
			</p>
		) : (
			<p className="text-xs text-muted-foreground">
				Quota has not been checked yet.
			</p>
		);
	return (
		<Card aria-label={title}>
			<AccountQuotaHeader
				aligned={overview}
				quotas={quotas}
				identity={
					<div className="flex flex-wrap items-center gap-2">
						<AccountPlanBadge plan={plan} status={statusLabel} />
						<CardTitle className="wrap-anywhere text-sm">{title}</CardTitle>
						<FavoriteAccountButton id={`codex:${account.id}`} name={title} />
						{account.stale ? (
							<Badge variant="default">Out of date</Badge>
						) : null}
					</div>
				}
				actions={
					<>
						<Button
							size="sm"
							variant="outline"
							aria-label={`Refresh quota for ${title}`}
							disabled={isBusy}
							onClick={() => onRefresh(account.id)}
						>
							{isRefreshing ? (
								<Spinner aria-hidden="true" />
							) : (
								<RefreshCw aria-hidden="true" />
							)}
							<span>Refresh</span>
						</Button>
						{!overview && account.status === "loginRequired" ? (
							<Button
								size="sm"
								variant="outline"
								aria-label={`Reconnect ${title}`}
								disabled={isBusy}
								onClick={() => onReconnect(account.id)}
							>
								{isReconnecting ? (
									<Spinner aria-hidden="true" />
								) : (
									<RotateCcw aria-hidden="true" />
								)}
								<span>Reconnect</span>
							</Button>
						) : null}
					</>
				}
			/>
			<CardContent
				className={
					!account.error && (overview || !account.quota || groups.length === 0)
						? "p-0"
						: "space-y-2 px-3 pb-3"
				}
			>
				{account.error ? (
					<Alert variant="destructive">
						<AlertCircle className="size-4" aria-hidden="true" />
						<AlertTitle>Account needs attention</AlertTitle>
						<AlertDescription>{account.error}</AlertDescription>
					</Alert>
				) : null}
				{!overview && account.quota && groups.length > 0 && (
					<p className="text-xs text-muted-foreground">
						Last checked: {new Date(account.quota.fetchedAt).toLocaleString()}
					</p>
				)}
			</CardContent>
		</Card>
	);
}
