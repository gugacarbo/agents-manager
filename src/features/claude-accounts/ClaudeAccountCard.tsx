import {
	AlertCircle,
	ArrowRightLeft,
	Loader2,
	RefreshCw,
	Trash2,
} from "lucide-react";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import type {
	AccountUsage_Serialize,
	SwitcherAccount_Serialize,
} from "@/lib/claude-accounts";
import type { PendingAction } from "./use-claude-accounts";

interface ClaudeAccountCardProps {
	account: SwitcherAccount_Serialize;
	isBusy: boolean;
	isConfirmingSwitch?: boolean;
	pendingAction: PendingAction | null;
	onSwitch: (accountId: string) => void;
	onConfirmSwitch?: (accountId: string) => void;
	onCancelSwitch?: () => void;
	onRefresh: (accountId: string) => void;
	onRemove: (accountId: string) => void;
}

function formatPercent(value: number | null): string {
	if (value === null) return "Unavailable";
	const rounded = Math.round(value * 10) / 10;
	return `${rounded}%`;
}

function formatTimestamp(value: string | null): string {
	if (!value) return "Unavailable";
	const date = new Date(value);
	return Number.isNaN(date.getTime()) ? "Unavailable" : date.toLocaleString();
}

function QuotaWindow({
	label,
	used,
	resetAt,
}: {
	label: string;
	used: number | null;
	resetAt: string | null;
}) {
	return (
		<>
			{/* biome-ignore lint/a11y/useSemanticElements: non-form quota summary group; <fieldset> belongs to forms. */}
			<div
				role="group"
				aria-label={label}
				className="space-y-1 rounded-lg border border-border bg-background/50 p-3"
			>
				<p className="text-xs font-medium text-muted-foreground">{label}</p>
				<p className="text-lg font-semibold tracking-tight text-foreground">
					{formatPercent(used)}
				</p>
				<p className="text-xs text-muted-foreground">
					Resets: {formatTimestamp(resetAt)}
				</p>
			</div>
		</>
	);
}

function QuotaSection({ usage }: { usage: AccountUsage_Serialize }) {
	return (
		<div className="space-y-2">
			<div className="grid gap-3 sm:grid-cols-2">
				<QuotaWindow
					label="5-hour quota"
					used={usage.session}
					resetAt={usage.sessionReset}
				/>
				<QuotaWindow
					label="7-day quota"
					used={usage.weekly}
					resetAt={usage.weeklyReset}
				/>
			</div>
			<p className="text-xs text-muted-foreground">
				Last checked: {formatTimestamp(usage.checkedAt)}
			</p>
		</div>
	);
}

/** Displays a saved Claude Desktop account, its quota windows, and switcher actions. */
export function ClaudeAccountCard({
	account,
	isBusy,
	isConfirmingSwitch = false,
	pendingAction,
	onSwitch,
	onConfirmSwitch,
	onCancelSwitch,
	onRefresh,
	onRemove,
}: ClaudeAccountCardProps) {
	const title = account.displayName.trim() || account.email || account.uuid;
	const showEmailSubtitle =
		account.email.trim().length > 0 && account.email !== title;
	const planLabel = account.plan.trim();
	const isSwitching =
		pendingAction?.kind === "switch" &&
		pendingAction.accountId === account.uuid;
	const isRefreshing =
		pendingAction?.kind === "refresh" &&
		pendingAction.accountId === account.uuid;
	const isRemoving =
		pendingAction?.kind === "remove" &&
		pendingAction.accountId === account.uuid;

	return (
		<Card aria-label={title}>
			<CardHeader className="flex-row flex-wrap items-start justify-between gap-3 space-y-0">
				<div className="min-w-0 space-y-1">
					<div className="flex flex-wrap items-center gap-2">
						<CardTitle className="wrap-anywhere">{title}</CardTitle>
						{account.active ? <Badge variant="success">Active</Badge> : null}
						{planLabel ? <Badge variant="default">{planLabel}</Badge> : null}
					</div>
					{showEmailSubtitle ? (
						<p className="text-sm text-muted-foreground wrap-anywhere">
							{account.email}
						</p>
					) : null}
				</div>
				<div className="flex flex-wrap items-center gap-2">
					<Button
						size="sm"
						aria-label={`Switch to ${title}`}
						disabled={account.active || isBusy}
						onClick={() => onSwitch(account.uuid)}
					>
						{isSwitching ? (
							<Loader2 className="size-3.5 animate-spin" aria-hidden="true" />
						) : (
							<ArrowRightLeft className="size-3.5" aria-hidden="true" />
						)}
						<span>Switch</span>
					</Button>
					<Button
						size="sm"
						variant="outline"
						aria-label={`Refresh quota for ${title}`}
						disabled={isBusy}
						onClick={() => onRefresh(account.uuid)}
					>
						{isRefreshing ? (
							<Loader2 className="size-3.5 animate-spin" aria-hidden="true" />
						) : (
							<RefreshCw className="size-3.5" aria-hidden="true" />
						)}
						<span>Refresh</span>
					</Button>
					<Button
						size="sm"
						variant="outline"
						aria-label={`Remove ${title}`}
						disabled={account.active || isBusy}
						onClick={() => onRemove(account.uuid)}
					>
						{isRemoving ? (
							<Loader2 className="size-3.5 animate-spin" aria-hidden="true" />
						) : (
							<Trash2 className="size-3.5" aria-hidden="true" />
						)}
						<span>Remove</span>
					</Button>
				</div>
			</CardHeader>
			<CardContent className="space-y-4">
				{isConfirmingSwitch ? (
					// biome-ignore lint/a11y/useSemanticElements: non-form confirmation prompt group inside account card.
					<div
						role="group"
						aria-label={`Confirm switch to ${title}`}
						className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-border bg-muted/50 px-3 py-2"
					>
						<p className="text-xs font-medium text-foreground">
							Claude Desktop is open. Close it and switch to {title}?
						</p>
						<div className="flex items-center gap-2">
							<Button
								size="sm"
								variant="outline"
								disabled={isBusy}
								onClick={onCancelSwitch}
							>
								Cancel
							</Button>
							<Button
								size="sm"
								disabled={isBusy}
								onClick={() => (onConfirmSwitch ?? onSwitch)(account.uuid)}
							>
								Close & switch
							</Button>
						</div>
					</div>
				) : null}
				{account.problem ? (
					<Alert variant="destructive">
						<AlertCircle className="size-4" aria-hidden="true" />
						<AlertTitle>Account attention needed</AlertTitle>
						<AlertDescription>{account.problem}</AlertDescription>
					</Alert>
				) : null}
				{account.usage ? (
					<QuotaSection usage={account.usage} />
				) : (
					<p className="text-sm text-muted-foreground">
						Quota has not been checked yet.
					</p>
				)}
			</CardContent>
		</Card>
	);
}
