import { useTranslation } from "react-i18next";
import {
	EmptyState,
	ErrorState,
	LoadingState,
	SectionCard,
} from "@/components/patterns";
import { Button } from "@/components/ui/button";
import { useFavoriteAccounts } from "@/lib/hooks/favorite-accounts";
import { PlatonAccountCard } from "./PlatonAccountCard";
import { PlatonAccountDialog } from "./PlatonAccountDialog";
import { PlatonAccountSummary } from "./PlatonAccountSummary";
import type { usePlatonAccounts } from "./use-platon-accounts";

export function PlatonAccountsSection({
	accountState,
	addDialogOpen,
	onAddDialogOpenChange,
	overview = false,
	favoritesOnly = false,
}: {
	accountState: ReturnType<typeof usePlatonAccounts>;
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
		rateTestErrors,
		addAccount,
		refreshOne,
		removeAccount,
		testRateLimits,
	} = accountState;
	const loadingFailure = isError && accounts.length === 0;
	const visibleAccounts = accounts.filter(
		(account) => !favoritesOnly || favorites.includes(`platon:${account.id}`),
	);
	return (
		<SectionCard
			title={t("accounts.platon.platon")}
			className="border-0 bg-transparent shadow-none"
			headerClassName="px-0 pb-2 pt-0 sm:px-0"
			contentClassName="px-0 pb-0 sm:px-0"
		>
			{errorMessage && (
				<ErrorState
					title={
						loadingFailure
							? t("accounts.platon.couldnotloadplatonaccounts")
							: t("accounts.platon.platonactionfailed")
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
					title={t("accounts.platon.platonactionfailed")}
					message={actionError}
				/>
			)}
			{isLoading ? (
				<LoadingState message={t("accounts.platon.loadingplatonaccounts")} />
			) : loadingFailure ? null : visibleAccounts.length === 0 ? (
				<EmptyState
					title={t("accounts.common.noAccounts")}
					description={
						overview
							? undefined
							: t("accounts.platon.addaplatonkeytotrackusage")
					}
				/>
			) : (
				<div className="grid gap-2">
					{visibleAccounts.map((account) =>
						overview ? (
							<PlatonAccountSummary
								key={account.id}
								account={account}
								isBusy={busyIds.has(account.id)}
								onRefresh={refreshOne}
							/>
						) : (
							<PlatonAccountCard
								key={account.id}
								account={account}
								isBusy={busyIds.has(account.id)}
								isRateTestBusy={busyIds.has(`test:${account.id}`)}
								rateTestError={rateTestErrors[account.id] || null}
								onRefresh={refreshOne}
								onRemove={removeAccount}
								onTestRateLimits={testRateLimits}
							/>
						),
					)}
				</div>
			)}
			<PlatonAccountDialog
				open={addDialogOpen}
				onOpenChange={onAddDialogOpenChange}
				onSubmit={addAccount}
				isPending={busyIds.has("add")}
				errorMessage={actionError}
			/>
		</SectionCard>
	);
}
