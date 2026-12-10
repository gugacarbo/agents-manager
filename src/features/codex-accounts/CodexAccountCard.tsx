import { RefreshCw, RotateCcw } from "lucide-react";
import { AccountQuotaRow } from "@/components/patterns/AccountQuotaLayout";
import { Spinner } from "@/components/ui/spinner";
import {
	type ProviderAccountAction,
	ProviderAccountCard,
} from "@/components/widgets/ProviderAccountCard";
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

function QuotaGroup({
	group,
	showTitle,
}: {
	group: CodexQuotaGroup;
	showTitle: boolean;
}) {
	const preference = useQuotaDisplay();
	const title = group.name?.trim() || group.id;
	const windows: Array<{
		kind: "Primary quota" | "Secondary quota";
		window: CodexQuotaWindow;
	}> = (
		[
			{ kind: "Primary quota" as const, window: group.primary },
			{ kind: "Secondary quota" as const, window: group.secondary },
		] as const
	).filter(
		(
			entry,
		): entry is typeof entry & { window: NonNullable<typeof entry.window> } =>
			entry.window !== null,
	);
	return (
		<section aria-label={title} className="space-y-1">
			{showTitle && <h3 className="text-sm font-medium">{title}</h3>}
			<div className="grid gap-2">
				{windows.map(({ kind, window }) => {
					const shown = displayQuota(window.usedPercent, preference, "codex");
					return (
						<AccountQuotaRow
							key={kind}
							label={kind}
							shortLabel={formatDuration(
								window.windowDurationMins,
								kind === "Primary quota" ? "1st" : "2nd",
							)}
							percent={shown.value}
							meaning={shown.label}
							reset={formatResetClock(
								window.resetsAt == null
									? null
									: new Date(window.resetsAt * 1000),
								(window.windowDurationMins ?? 0) >= 24 * 60,
							)}
						/>
					);
				})}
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

	const actions: ProviderAccountAction[] = [
		{
			id: "refresh",
			label: "Refresh",
			ariaLabel: `Refresh quota for ${title}`,
			icon: <RefreshCw aria-hidden="true" />,
			pendingIcon: <Spinner aria-hidden="true" />,
			isPending: isRefreshing,
			disabled: isBusy,
			onClick: () => onRefresh(account.id),
		},
	];
	if (!overview && account.status === "loginRequired") {
		actions.push({
			id: "reconnect",
			label: "Reconnect",
			ariaLabel: `Reconnect ${title}`,
			icon: <RotateCcw aria-hidden="true" />,
			pendingIcon: <Spinner aria-hidden="true" />,
			isPending: isReconnecting,
			disabled: isBusy,
			onClick: () => onReconnect(account.id),
		});
	}

	return (
		<ProviderAccountCard
			service="codex"
			aligned={overview}
			actions={actions}
			data={{
				favoriteId: `codex:${account.id}`,
				title,
				plan: account.plan?.trim(),
				planStatus: statusLabel,
				stale: account.stale,
				quotas,
				error: account.error,
				errorTitle: "Account needs attention",
				lastCheckedAt:
					!overview && account.quota && groups.length > 0
						? new Date(account.quota.fetchedAt).toLocaleString()
						: null,
			}}
		/>
	);
}
