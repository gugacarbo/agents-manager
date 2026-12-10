import {
	EmptyState,
	ErrorState,
	LoadingState,
	SectionCard,
} from "@/components/patterns";
import { Button } from "@/components/ui/button";
import { useFavoriteAccounts } from "@/lib/hooks/favorite-accounts";
import { MetaAccountCard } from "./MetaAccountCard";
import { MetaAccountDialog } from "./MetaAccountDialog";
import { MetaAccountSummary } from "./MetaAccountSummary";
import type { useMetaAccounts } from "./use-meta-accounts";

export function MetaAccountsSection({
	accountState,
	addDialogOpen,
	onAddDialogOpenChange,
	overview = false,
	favoritesOnly = false,
}: {
	accountState: ReturnType<typeof useMetaAccounts>;
	addDialogOpen: boolean;
	onAddDialogOpenChange: (open: boolean) => void;
	overview?: boolean;
	favoritesOnly?: boolean;
}) {
	const favorites = useFavoriteAccounts();
	const {
		accounts,
		isLoading,
		isError,
		errorMessage,
		actionError,
		busyIds,
		retry,
		activeAttempt,
		addAccount,
		refreshOne,
		removeAccount,
		beginLogin,
		pollLogin,
		cancelLogin,
		clearActiveAttempt,
	} = accountState;
	const loadingFailure = isError && accounts.length === 0;
	const handleOpenChange = (nextOpen: boolean) => {
		if (!nextOpen && activeAttempt) {
			clearActiveAttempt();
		}
		onAddDialogOpenChange(nextOpen);
	};
	return (
		<SectionCard
			title="Meta"
			className="border-0 bg-transparent shadow-none"
			headerClassName="px-0 pb-2 pt-0 sm:px-0"
			contentClassName="px-0 pb-0 sm:px-0"
		>
			{errorMessage && (
				<ErrorState
					title={
						loadingFailure
							? "Could not load Meta accounts"
							: "Meta action failed"
					}
					message={errorMessage}
					action={
						loadingFailure ? (
							<Button variant="outline" size="sm" onClick={() => void retry()}>
								Retry
							</Button>
						) : undefined
					}
				/>
			)}
			{actionError && !addDialogOpen && (
				<ErrorState title="Meta action failed" message={actionError} />
			)}
			{isLoading ? (
				<LoadingState message="Loading Meta accounts…" />
			) : loadingFailure ? null : accounts.length === 0 ? (
				<EmptyState
					title="No accounts yet"
					description={
						overview
							? undefined
							: "Sign in with a Muse Code subscription or add an API key to track usage."
					}
				/>
			) : (
				<div className="grid gap-2">
					{accounts
						.filter(
							(account) =>
								!favoritesOnly || favorites.includes(`meta:${account.id}`),
						)
						.map((account) =>
							overview ? (
								<MetaAccountSummary
									key={account.id}
									account={account}
									isBusy={busyIds.has(account.id)}
									onRefresh={refreshOne}
								/>
							) : (
								<MetaAccountCard
									key={account.id}
									account={account}
									isBusy={busyIds.has(account.id)}
									onRefresh={refreshOne}
									onRemove={removeAccount}
								/>
							),
						)}
				</div>
			)}
			<MetaAccountDialog
				open={addDialogOpen}
				onOpenChange={handleOpenChange}
				onSubmit={addAccount}
				isPending={busyIds.has("add")}
				errorMessage={actionError}
				activeAttempt={activeAttempt}
				isLoginPending={busyIds.has("login")}
				onBeginLogin={beginLogin}
				onPollLogin={pollLogin}
				onCancelLogin={cancelLogin}
			/>
		</SectionCard>
	);
}
