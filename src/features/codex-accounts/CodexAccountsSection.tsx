import { useTranslation } from "react-i18next";
import {
	ConfirmDialog,
	EmptyState,
	ErrorState,
	LoadingState,
	SectionCard,
} from "@/components/patterns";
import {
	AlertDialog,
	AlertDialogCancel,
	AlertDialogContent,
	AlertDialogDescription,
	AlertDialogFooter,
	AlertDialogHeader,
	AlertDialogTitle,
} from "@/components/ui/alert-dialog";
import { Button } from "@/components/ui/button";
import { useFavoriteAccounts } from "@/lib/hooks/favorite-accounts";
import { CodexAccountCard } from "./CodexAccountCard";
import type { useCodexAccounts } from "./use-codex-accounts";

/** Lists saved Codex profiles and their latest quota windows. */
export function CodexAccountsSection({
	accountState,
	overview = false,
	favoritesOnly = false,
}: {
	overview?: boolean;
	favoritesOnly?: boolean;
	accountState: ReturnType<typeof useCodexAccounts>;
}) {
	const { t } = useTranslation();
	const favorites = useFavoriteAccounts();
	const {
		accounts,
		isLoading,
		isError,
		errorMessage,
		pendingAction,
		isBusy,
		loginAttempt,
		loginConfirmation,
		isConfirmingIdentity,
		retry,
		beginLogin,
		refreshOne,
		removeAccount,
		cancelLogin,
		confirmLoginIdentity,
	} = accountState;
	const identityCandidate = loginConfirmation?.candidate ?? null;
	const visibleAccounts = accounts.filter(
		(account) => !favoritesOnly || favorites.includes(`codex:${account.id}`),
	);

	const describeCandidate = (candidate: {
		email: string | null;
		plan: string | null;
		workspaceId: string | null;
	}) => {
		const details = [
			candidate.email,
			candidate.plan,
			candidate.workspaceId
				? t("accounts.codex.candidate.workspace", {
						workspace: candidate.workspaceId,
					})
				: null,
		].filter((value): value is string => Boolean(value?.trim()));
		return details.length
			? details.join(" · ")
			: t("accounts.codex.candidate.noDetails");
	};

	return (
		<SectionCard
			title={t("accounts.codex.title")}
			className="border-0 bg-transparent shadow-none"
			headerClassName="px-0 pt-0 pb-2 sm:px-0"
			contentClassName="px-0 pb-0 sm:px-0"
		>
			{errorMessage ? (
				<ErrorState
					title={
						isError && accounts.length === 0
							? t("accounts.codex.error.load")
							: t("accounts.codex.error.action")
					}
					message={errorMessage}
					action={
						isError && accounts.length === 0 ? (
							<Button
								variant="outline"
								size="sm"
								disabled={isBusy}
								onClick={retry}
							>
								{t("accounts.common.retry")}
							</Button>
						) : undefined
					}
				/>
			) : null}

			{isLoading ? (
				<LoadingState message={t("accounts.codex.loading")} />
			) : isError && accounts.length === 0 ? null : visibleAccounts.length ===
				0 ? (
				<EmptyState
					title={t("accounts.common.noAccounts")}
					description={
						overview ? undefined : t("accounts.codex.emptyDescription")
					}
				/>
			) : (
				<div className="grid gap-2">
					{visibleAccounts.map((account, index) => (
						<CodexAccountCard
							key={account.id}
							account={account}
							overview={overview}
							fallbackTitle={t("accounts.codex.fallbackTitle", {
								index: index + 1,
							})}
							isBusy={isBusy}
							isRefreshing={
								pendingAction?.kind === "refresh" &&
								pendingAction.accountId === account.id
							}
							isReconnecting={
								pendingAction?.kind === "reconnect" &&
								pendingAction.accountId === account.id
							}
							onRefresh={refreshOne}
							onReconnect={(accountId) => void beginLogin(accountId)}
							onRemove={removeAccount}
						/>
					))}
				</div>
			)}

			<AlertDialog
				open={loginAttempt !== null && identityCandidate === null}
				onOpenChange={(open) => {
					if (!open) void cancelLogin();
				}}
			>
				<AlertDialogContent>
					<AlertDialogHeader>
						<AlertDialogTitle>
							{t("accounts.codex.login.title")}
						</AlertDialogTitle>
						<AlertDialogDescription>
							{t("accounts.codex.login.description")}
						</AlertDialogDescription>
					</AlertDialogHeader>
					<AlertDialogFooter>
						<AlertDialogCancel disabled={!loginAttempt}>
							{t("accounts.codex.login.cancel")}
						</AlertDialogCancel>
					</AlertDialogFooter>
				</AlertDialogContent>
			</AlertDialog>

			<ConfirmDialog
				open={identityCandidate !== null}
				onOpenChange={(open) => {
					if (!open && !isConfirmingIdentity) void cancelLogin();
				}}
				title={t("accounts.codex.confirm.title")}
				description={t("accounts.codex.confirm.description", {
					candidate: identityCandidate
						? describeCandidate(identityCandidate)
						: t("accounts.codex.confirm.thisAccount"),
				})}
				confirmLabel={t("accounts.codex.confirm.replace")}
				pending={isConfirmingIdentity}
				onConfirm={() => {
					void confirmLoginIdentity();
				}}
			/>
		</SectionCard>
	);
}
