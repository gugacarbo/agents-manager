import { useTranslation } from "react-i18next";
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
	const { t } = useTranslation();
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
	const visibleAccounts = accounts.filter(
		(account) => !favoritesOnly || favorites.includes(`meta:${account.id}`),
	);
	const handleOpenChange = (nextOpen: boolean) => {
		if (!nextOpen && activeAttempt) {
			clearActiveAttempt();
		}
		onAddDialogOpenChange(nextOpen);
	};
	return (
		<SectionCard
			title={t("accounts.meta.title")}
			className="border-0 bg-transparent shadow-none"
			headerClassName="px-0 pb-2 pt-0 sm:px-0"
			contentClassName="px-0 pb-0 sm:px-0"
		>
			{errorMessage && (
				<ErrorState
					title={
						loadingFailure
							? t("accounts.meta.error.load")
							: t("accounts.meta.error.action")
					}
					message={errorMessage}
					action={
						loadingFailure ? (
							<Button variant="outline" size="sm" onClick={() => void retry()}>
								{t("accounts.common.retry")}
							</Button>
						) : undefined
					}
				/>
			)}
			{actionError && !addDialogOpen && (
				<ErrorState
					title={t("accounts.meta.error.action")}
					message={actionError}
				/>
			)}
			{isLoading ? (
				<LoadingState message={t("accounts.meta.loading")} />
			) : loadingFailure ? null : visibleAccounts.length === 0 ? (
				<EmptyState
					title={t("accounts.common.noAccounts")}
					description={
						overview ? undefined : t("accounts.meta.emptyDescription")
					}
				/>
			) : (
				<div className="grid gap-2">
					{!overview &&
						visibleAccounts.some(
							(account) => account.credentialSource === "oAuth",
						) && (
							<p className="text-xs text-muted-foreground">
								{t("accounts.meta.unofficialquota")}
							</p>
						)}
					{visibleAccounts.map((account) =>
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
								onSignInAgain={() => {
									onAddDialogOpenChange(true);
									void beginLogin();
								}}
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
