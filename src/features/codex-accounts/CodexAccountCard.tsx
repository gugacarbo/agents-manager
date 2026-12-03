import { AlertCircle, RefreshCw, RotateCcw } from "lucide-react";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { Progress } from "@/components/ui/progress";
import { Spinner } from "@/components/ui/spinner";
import type {
	CodexAccountView,
	CodexQuotaGroup,
	CodexQuotaWindow,
} from "@/lib/codex-accounts";
import { displayQuota, useQuotaDisplay } from "@/lib/quota-display";

function formatTimestamp(value: number | null): string {
	if (value === null) return "Unavailable";
	const date = new Date(value * 1000);
	return Number.isNaN(date.getTime()) ? "Unavailable" : date.toLocaleString();
}

function formatDuration(value: number | null): string {
	if (value === null || value < 1) return "Unavailable";
	if (value < 60) return `${value} minutes`;
	const hours = value / 60;
	if (hours < 24)
		return `${Number.isInteger(hours) ? hours : hours.toFixed(1)} hours`;
	const days = hours / 24;
	return `${Number.isInteger(days) ? days : days.toFixed(1)} days`;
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
	return (
		<>
			{/* biome-ignore lint/a11y/useSemanticElements: quota summaries are non-form groups. */}
			<div
				role="group"
				aria-label={label}
				className="space-y-2 rounded-lg border border-border bg-background/50 p-3"
			>
				<div className="flex items-baseline justify-between gap-2">
					<p className="text-xs font-medium text-muted-foreground">{label}</p>
					<p className="text-lg font-semibold tracking-tight text-foreground">
						{shown.value === null
							? "Unavailable"
							: `${shown.value}% ${shown.label}`}
					</p>
				</div>
				{window ? (
					<>
						<Progress
							aria-hidden="true"
							value={shown.value ?? 0}
							className="h-1.5"
						/>
						<div className="flex flex-wrap justify-between gap-x-3 gap-y-1 text-xs text-muted-foreground">
							<span>Window: {formatDuration(window.windowDurationMins)}</span>
							<span>Resets: {formatTimestamp(window.resetsAt)}</span>
						</div>
					</>
				) : null}
			</div>
		</>
	);
}

function QuotaGroup({ group }: { group: CodexQuotaGroup }) {
	const title = group.name?.trim() || group.id;
	return (
		<section aria-label={title} className="space-y-2">
			<h3 className="text-sm font-medium">{title}</h3>
			<div className="grid gap-3 sm:grid-cols-2">
				<QuotaWindow label="Primary quota" window={group.primary} />
				<QuotaWindow label="Secondary quota" window={group.secondary} />
			</div>
		</section>
	);
}

interface CodexAccountCardProps {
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
	return (
		<Card aria-label={title}>
			<CardHeader className="flex-row flex-wrap items-start justify-between gap-3 space-y-0">
				<div className="min-w-0 space-y-1">
					<div className="flex flex-wrap items-center gap-2">
						<CardTitle className="wrap-anywhere">{title}</CardTitle>
						<Badge variant={account.status === "ready" ? "success" : "muted"}>
							{statusLabel}
						</Badge>
						{plan ? <Badge variant="muted">{plan}</Badge> : null}
						{account.stale ? (
							<Badge variant="default">Out of date</Badge>
						) : null}
					</div>
					{account.stale && account.quota ? (
						<p className="text-xs text-muted-foreground">
							Last checked: {new Date(account.quota.fetchedAt).toLocaleString()}
						</p>
					) : null}
				</div>
				<div className="flex flex-wrap items-center gap-2">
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
					{account.status === "loginRequired" ? (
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
				</div>
			</CardHeader>
			<CardContent className="space-y-4">
				{account.error ? (
					<Alert variant="destructive">
						<AlertCircle className="size-4" aria-hidden="true" />
						<AlertTitle>Account needs attention</AlertTitle>
						<AlertDescription>{account.error}</AlertDescription>
					</Alert>
				) : null}
				{account.quota?.groups.length ? (
					<div className="space-y-4">
						{account.quota.groups.map((group) => (
							<QuotaGroup key={group.id} group={group} />
						))}
						<p className="text-xs text-muted-foreground">
							Last checked: {new Date(account.quota.fetchedAt).toLocaleString()}
						</p>
					</div>
				) : account.quota ? (
					<p className="text-sm text-muted-foreground">
						No quota windows are available.
					</p>
				) : (
					<p className="text-sm text-muted-foreground">
						Quota has not been checked yet.
					</p>
				)}
			</CardContent>
		</Card>
	);
}
