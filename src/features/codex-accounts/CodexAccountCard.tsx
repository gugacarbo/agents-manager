import { RefreshCw, RotateCcw, Trash2 } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { AccountQuotaRow } from "@/components/patterns/AccountQuotaLayout";
import { ConfirmDialog } from "@/components/patterns/ConfirmDialog";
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
import { formatCodexTimestamp } from "./codex-format";

// Shallow alias: deriving from `useTranslation`'s overloads triggers TS2589.
type TranslateFn = (key: string, opts?: Record<string, unknown>) => string;

function formatDuration(
	minutes: number | null | undefined,
	fallback: string,
	t: TranslateFn,
) {
	if (minutes == null || minutes < 1) return fallback;
	if (minutes % 1440 === 0)
		return t("accounts.codex.duration.days", { count: minutes / 1440 });
	if (minutes % 60 === 0)
		return t("accounts.codex.duration.hours", { count: minutes / 60 });
	return t("accounts.codex.duration.minutes", { count: minutes });
}

function QuotaGroup({
	group,
	showTitle,
}: {
	group: CodexQuotaGroup;
	showTitle: boolean;
}) {
	const { t } = useTranslation();
	const preference = useQuotaDisplay();
	const title = group.name?.trim() || group.id;
	const windows: Array<{
		kind: "primary" | "secondary";
		window: CodexQuotaWindow;
	}> = (
		[
			{ kind: "primary" as const, window: group.primary },
			{ kind: "secondary" as const, window: group.secondary },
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
					const label =
						kind === "primary"
							? t("accounts.codex.quota.primary")
							: t("accounts.codex.quota.secondary");
					return (
						<AccountQuotaRow
							key={kind}
							label={label}
							shortLabel={formatDuration(
								window.windowDurationMins,
								kind === "primary"
									? t("accounts.codex.quota.first")
									: t("accounts.codex.quota.second"),
								t as unknown as TranslateFn,
							)}
							percent={shown.value}
							meaning={shown.meaning}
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
	onRemove: (id: string) => void;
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
	onRemove,
}: CodexAccountCardProps) {
	const { t, i18n } = useTranslation();
	const [removeDialogOpen, setRemoveDialogOpen] = useState(false);
	const title = account.email?.trim() || fallbackTitle;
	const statusLabel =
		account.status === "ready"
			? t("accounts.status.ready")
			: account.status === "loginRequired"
				? t("accounts.status.loginRequired")
				: t("accounts.status.unavailable");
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
				{t("accounts.codex.quota.noWindows")}
			</p>
		) : (
			<p className="text-xs text-muted-foreground">
				{t("accounts.common.quotaNotChecked")}
			</p>
		);

	const actions: ProviderAccountAction[] = [
		{
			id: "refresh",
			label: t("accounts.common.refresh"),
			ariaLabel: t("accounts.common.refreshQuotaFor", { account: title }),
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
			label: t("accounts.codex.actions.reconnect"),
			ariaLabel: t("accounts.codex.actions.reconnectTo", { account: title }),
			icon: <RotateCcw aria-hidden="true" />,
			pendingIcon: <Spinner aria-hidden="true" />,
			isPending: isReconnecting,
			disabled: isBusy,
			onClick: () => onReconnect(account.id),
		});
	}
	if (!overview) {
		actions.push({
			id: "remove",
			label: t("accounts.common.remove"),
			ariaLabel: t("accounts.common.removeAccountName", { account: title }),
			icon: <Trash2 aria-hidden="true" />,
			disabled: isBusy,
			onClick: () => setRemoveDialogOpen(true),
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
				planStatusReady: account.status === "ready",
				stale: account.stale,
				quotas,
				error: account.error,
				errorTitle: t("accounts.codex.errorTitle"),
				lastCheckedAt:
					!overview && account.quota && groups.length > 0
						? formatCodexTimestamp(account.quota.fetchedAt, i18n.language)
						: null,
				footer: (
					<ConfirmDialog
						open={removeDialogOpen}
						onOpenChange={setRemoveDialogOpen}
						title={t("accounts.codex.remove.title")}
						description={t("accounts.codex.remove.description", {
							name: title,
						})}
						confirmLabel={t("accounts.codex.remove.confirm")}
						variant="destructive"
						pending={isBusy}
						onConfirm={() => {
							setRemoveDialogOpen(false);
							onRemove(account.id);
						}}
					/>
				),
			}}
		/>
	);
}
