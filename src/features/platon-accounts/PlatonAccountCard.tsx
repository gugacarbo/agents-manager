import { AlertCircle, RefreshCw, Trash2 } from "lucide-react";
import { useState } from "react";
import { ConfirmDialog } from "@/components/patterns/ConfirmDialog";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { Spinner } from "@/components/ui/spinner";
import { FavoriteAccountButton } from "@/components/widgets/FavoriteAccountButton";
import { displayQuota, useQuotaDisplay } from "@/lib/hooks/quota-display";
import type { PlatonAccount, PlatonPoolEntry } from "@/lib/ipc/platon-accounts";
import { PlatonRateLimitsPanel } from "./PlatonRateLimitsPanel";

function money(value: number | null) {
	if (value === null || !Number.isFinite(value)) return "Unavailable";
	return new Intl.NumberFormat(undefined, {
		style: "currency",
		currency: "USD",
	}).format(value);
}

function credits(value: number | null, factor: number | null | undefined) {
	if (value === null || !Number.isFinite(value) || !factor || factor <= 0)
		return "Unavailable";
	return `${new Intl.NumberFormat(undefined, { maximumFractionDigits: 2 }).format(value * factor)} credits`;
}

function formatReset(value: string | null) {
	if (!value) return null;
	const date = new Date(value);
	return Number.isNaN(date.getTime()) ? null : date.toLocaleString();
}

function budgetKey(entry: PlatonPoolEntry) {
	return [entry.duration, entry.resetAt, entry.maxBudget, entry.spent]
		.map((part) => part ?? "unknown")
		.join("-");
}

function BudgetRow({
	entry,
	account,
}: {
	entry: PlatonPoolEntry;
	account: PlatonAccount;
}) {
	const preference = useQuotaDisplay();
	const shown = displayQuota(entry.pct, preference, "platon");
	const title = entry.duration || "Budget";
	const reset = formatReset(entry.resetAt);
	return (
		<div className="flex flex-wrap items-baseline justify-between gap-x-4 gap-y-1 rounded-md border border-border px-3 py-2">
			<div>
				<p className="text-sm font-medium">{title}</p>
				<p className="text-xs text-muted-foreground">
					{credits(entry.spent, account.usage?.creditsPerUsd)}
					{" / "}
					{credits(entry.maxBudget, account.usage?.creditsPerUsd)}
				</p>
			</div>
			<div className="text-right text-sm">
				<p>
					{shown.value === null
						? "Unavailable"
						: `${shown.value}% ${shown.label}`}
				</p>
				{reset && (
					<p className="text-xs text-muted-foreground">Resets {reset}</p>
				)}
				{entry.esgotado && (
					<Badge variant="muted" className="text-destructive">
						Exhausted
					</Badge>
				)}
			</div>
		</div>
	);
}

export function PlatonAccountCard({
	account,
	isBusy,
	isRateTestBusy,
	rateTestError,
	onRefresh,
	onRemove,
	onTestRateLimits,
}: {
	account: PlatonAccount;
	isBusy: boolean;
	isRateTestBusy: boolean;
	rateTestError: string | null;
	onRefresh: (id: string) => void;
	onRemove: (id: string) => void;
	onTestRateLimits: (id: string) => void;
}) {
	const [removeDialogOpen, setRemoveDialogOpen] = useState(false);
	const title =
		account.keyAlias?.trim() || account.name?.trim() || "Platon account";
	const usage = account.usage;
	const budgetEntries =
		usage?.windows.filter(
			(entry) => !(entry.duration === "saldo" && usage.payg),
		) ?? [];
	return (
		<Card aria-label={title}>
			<CardHeader className="flex flex-row flex-wrap items-start justify-between gap-3 space-y-0">
				<div className="flex min-w-0 flex-wrap items-center gap-2">
					<Badge variant={account.status === "ready" ? "success" : "muted"}>
						{account.status === "ready" ? "Ready" : "Unavailable"}
					</Badge>
					{usage?.blocked && (
						<Badge variant="muted" className="text-destructive">
							Blocked
						</Badge>
					)}
					<CardTitle className="wrap-anywhere text-sm">{title}</CardTitle>
					<FavoriteAccountButton id={`platon:${account.id}`} name={title} />
					{account.stale && <Badge variant="muted">Out of date</Badge>}
				</div>
				<div className="flex flex-wrap gap-2">
					<Button
						size="sm"
						variant="outline"
						aria-label={`Refresh quota for ${title}`}
						disabled={isBusy}
						onClick={() => onRefresh(account.id)}
					>
						{isBusy ? (
							<Spinner aria-hidden="true" />
						) : (
							<RefreshCw aria-hidden="true" />
						)}
						<span>Refresh</span>
					</Button>
					<Button
						size="sm"
						variant="outline"
						aria-label={`Remove ${title}`}
						disabled={isBusy}
						onClick={() => setRemoveDialogOpen(true)}
					>
						<Trash2 aria-hidden="true" />
						<span>Remove</span>
					</Button>
				</div>
			</CardHeader>
			<CardContent className="space-y-3">
				{account.error && (
					<Alert variant="destructive">
						<AlertCircle className="size-4" aria-hidden="true" />
						<AlertTitle>Platon account needs attention</AlertTitle>
						<AlertDescription>{account.error}</AlertDescription>
					</Alert>
				)}
				{usage ? (
					<div className="space-y-2">
						<div className="flex flex-wrap justify-between gap-2 text-sm">
							<span className="font-medium">Total spend</span>
							<span>
								{usage.payg
									? money(usage.totalSpend)
									: credits(usage.totalSpend, usage.creditsPerUsd)}
							</span>
						</div>
						{usage.pools ? (
							<div className="grid gap-3 md:grid-cols-2">
								{[
									["Automatic models", usage.pools.auto],
									["Named models", usage.pools.nomeados],
								].map(([label, entries]) => (
									<section key={label as string} className="space-y-2">
										<h3 className="text-sm font-medium">{label as string}</h3>
										{(entries as PlatonPoolEntry[]).length > 0 ? (
											(entries as PlatonPoolEntry[]).map((entry) => (
												<BudgetRow
													key={budgetKey(entry)}
													entry={entry}
													account={account}
												/>
											))
										) : (
											<p className="text-xs text-muted-foreground">
												No budgets available.
											</p>
										)}
									</section>
								))}
							</div>
						) : budgetEntries.length > 0 ? (
							<div className="grid gap-2 md:grid-cols-2">
								{budgetEntries.map((entry) => (
									<BudgetRow
										key={budgetKey({ ...entry, esgotado: null })}
										entry={{ ...entry, esgotado: null }}
										account={account}
									/>
								))}
							</div>
						) : (
							<p className="text-sm text-muted-foreground">
								No usage budgets are available.
							</p>
						)}
						{usage.payg && (
							<div className="space-y-1 text-sm">
								<p>
									Pay as you go budget: {money(usage.payg.spent)} /{" "}
									{money(usage.payg.maxBudget)}
								</p>
								<p>
									Pay as you go balance: {money(usage.payg.restante)}
									{usage.payg.esgotado && " · Exhausted"}
								</p>
							</div>
						)}
					</div>
				) : (
					<p className="text-sm text-muted-foreground">
						Usage has not been checked yet.
					</p>
				)}
				<PlatonRateLimitsPanel
					account={account}
					isBusy={isRateTestBusy}
					error={rateTestError}
					onTest={onTestRateLimits}
				/>
				{usage && (
					<p className="text-xs text-muted-foreground">
						Last checked: {new Date(usage.fetchedAt).toLocaleString()}
					</p>
				)}
			</CardContent>
			<ConfirmDialog
				open={removeDialogOpen}
				onOpenChange={setRemoveDialogOpen}
				title="Remove Platon account?"
				description={`Remove ${title} from this app? This does not revoke the key at Platon.`}
				confirmLabel="Remove account"
				variant="destructive"
				pending={isBusy}
				onConfirm={() => {
					setRemoveDialogOpen(false);
					onRemove(account.id);
				}}
			/>
		</Card>
	);
}
