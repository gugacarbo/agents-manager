import { useState } from "react";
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
	return (
		<span className="text-muted-foreground">
			{remaining === null ? "Unavailable" : `${remaining} remaining`}
			{" · "}
			{limit === null ? "Unavailable" : `${limit} limit`}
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
	const [dialogOpen, setDialogOpen] = useState(false);
	const limits = account.rateLimits?.limits;
	return (
		<section
			aria-label="Rate limits"
			className="space-y-2 border-t border-border pt-3"
		>
			<div className="flex flex-wrap items-center justify-between gap-2">
				<div>
					<h3 className="text-sm font-medium">Rate limits</h3>
					{!account.rateLimits && (
						<p className="text-xs text-muted-foreground">
							Unavailable until you run a rate test.
						</p>
					)}
				</div>
				<Button
					size="sm"
					variant="outline"
					aria-label={`Test rate limits for ${account.keyAlias?.trim() || account.name}`}
					disabled={isBusy}
					onClick={() => setDialogOpen(true)}
				>
					{isBusy && <Spinner aria-hidden="true" />}
					Test rate limits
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
						label="Concurrency"
						limit={limits.maxParallelRequestsLimit}
						remaining={limits.maxParallelRequestsRemaining}
					/>
				</div>
			)}
			{error && <p className="text-sm text-destructive">{error}</p>}
			{account.rateLimits && (
				<p className="text-xs text-muted-foreground">
					Sampled: {new Date(account.rateLimits.sampledAt).toLocaleString()}
				</p>
			)}
			<ConfirmDialog
				open={dialogOpen}
				onOpenChange={setDialogOpen}
				title="Test rate limits"
				description="The app checks that auto-free is available at no cost, then sends one minimal inference to read the rate limits."
				confirmLabel="Test rate limits"
				pending={isBusy}
				onConfirm={() => {
					setDialogOpen(false);
					onTest(account.id);
				}}
			/>
		</section>
	);
}
