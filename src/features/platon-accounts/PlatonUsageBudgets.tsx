import { AccountQuotaRow } from "@/components/patterns/AccountQuotaLayout";
import { Badge } from "@/components/ui/badge";
import { displayQuota, useQuotaDisplay } from "@/lib/hooks/quota-display";
import type { PlatonAccount, PlatonPoolEntry } from "@/lib/ipc/platon-accounts";
import { formatResetClock } from "@/lib/utils/quota-reset";

function formatPlatonMoney(value: number | null) {
	if (value === null || !Number.isFinite(value)) return "Unavailable";
	return new Intl.NumberFormat(undefined, {
		style: "currency",
		currency: "USD",
	}).format(value);
}

function formatPlatonCredits(
	value: number | null,
	factor: number | null | undefined,
) {
	if (value === null || !Number.isFinite(value) || !factor || factor <= 0)
		return "Unavailable";
	return `${new Intl.NumberFormat(undefined, { maximumFractionDigits: 2 }).format(value * factor)} credits`;
}

function includeDateForDuration(duration: string) {
	return (
		duration.endsWith("d") ||
		(duration.endsWith("h") && Number.parseInt(duration, 10) >= 24)
	);
}

function BudgetRow({
	entry,
	label,
	shortLabel,
	spentLabel,
}: {
	entry: PlatonPoolEntry;
	label: string;
	shortLabel: string;
	spentLabel: string;
}) {
	const { pct, resetAt, esgotado: exhausted } = entry;
	const preference = useQuotaDisplay();
	const shown = displayQuota(pct, preference, "platon");
	return (
		<AccountQuotaRow
			label={label}
			shortLabel={shortLabel}
			percent={shown.value}
			meaning={shown.label}
			reset={formatResetClock(resetAt, includeDateForDuration(shortLabel))}
			detail={
				<div className="flex flex-wrap items-center gap-x-2 gap-y-0.5 text-xs text-muted-foreground">
					<span>{spentLabel}</span>
					{exhausted && (
						<Badge variant="muted" className="text-destructive">
							Exhausted
						</Badge>
					)}
				</div>
			}
		/>
	);
}

/** Full Platon usage budgets (spend + pool/window rows + pay-as-you-go), Claude-style rows. */
export function PlatonUsageBudgets({ account }: { account: PlatonAccount }) {
	const usage = account.usage;
	if (!usage) {
		return (
			<p className="text-sm text-muted-foreground">
				Usage has not been checked yet.
			</p>
		);
	}
	return (
		<div className="space-y-2">
			<div className="flex flex-wrap justify-between gap-2 text-sm">
				<span className="font-medium">Total spend</span>
				<span>
					{usage.payg
						? formatPlatonMoney(usage.totalSpend)
						: formatPlatonCredits(usage.totalSpend, usage.creditsPerUsd)}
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
							{(entries as typeof usage.pools.auto).length > 0 ? (
								<div className="grid gap-2">
									{(entries as typeof usage.pools.auto).map((entry) => {
										const duration =
											entry.duration === "saldo"
												? "Balance"
												: entry.duration || "Quota";
										return (
											<BudgetRow
												key={`${label}-${entry.duration}-${entry.resetAt}`}
												entry={entry}
												label={`${label}, ${duration}`}
												shortLabel={duration}
												spentLabel={`${formatPlatonCredits(entry.spent, usage.creditsPerUsd)} / ${formatPlatonCredits(entry.maxBudget, usage.creditsPerUsd)}`}
											/>
										);
									})}
								</div>
							) : (
								<p className="text-xs text-muted-foreground">
									No budgets available.
								</p>
							)}
						</section>
					))}
				</div>
			) : usage.windows.length > 0 ? (
				<div className="grid gap-2 md:grid-cols-2">
					{usage.windows
						.filter((entry) => !(entry.duration === "saldo" && usage.payg))
						.map((entry) => {
							const duration =
								entry.duration === "saldo"
									? "Balance"
									: entry.duration || "Quota";
							return (
								<BudgetRow
									key={`${entry.duration}-${entry.resetAt}`}
									entry={{ ...entry, esgotado: null }}
									label={`${duration} quota`}
									shortLabel={duration}
									spentLabel={`${formatPlatonCredits(entry.spent, usage.creditsPerUsd)} / ${formatPlatonCredits(entry.maxBudget, usage.creditsPerUsd)}`}
								/>
							);
						})}
				</div>
			) : (
				<p className="text-sm text-muted-foreground">
					No usage budgets are available.
				</p>
			)}
			{usage.payg && (
				<div className="space-y-1 text-sm">
					<p>
						Pay as you go budget: {formatPlatonMoney(usage.payg.spent)} /{" "}
						{formatPlatonMoney(usage.payg.maxBudget)}
					</p>
					<p>
						Pay as you go balance: {formatPlatonMoney(usage.payg.restante)}
						{usage.payg.esgotado && " · Exhausted"}
					</p>
				</div>
			)}
		</div>
	);
}
