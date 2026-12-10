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

function describeCandidate(candidate: {
	email: string | null;
	plan: string | null;
	workspaceId: string | null;
}) {
	const details = [
		candidate.email,
		candidate.plan,
		candidate.workspaceId ? `Workspace ${candidate.workspaceId}` : null,
	].filter((value): value is string => Boolean(value?.trim()));
	return details.length
		? details.join(" · ")
		: "No account details were returned.";
}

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
		cancelLogin,
		confirmLoginIdentity,
	} = accountState;
	const identityCandidate = loginConfirmation?.candidate ?? null;

	return (
		<SectionCard
			title="Codex"
			className="border-0 bg-transparent shadow-none"
			headerClassName="px-0 pt-0 pb-2 sm:px-0"
			contentClassName="px-0 pb-0 sm:px-0"
		>
			{errorMessage ? (
				<ErrorState
					title={
						isError && accounts.length === 0
							? "Could not load Codex accounts"
							: "Codex account action failed"
					}
					message={errorMessage}
					action={
						!overview && isError && accounts.length === 0 ? (
							<Button
								variant="outline"
								size="sm"
								disabled={isBusy}
								onClick={retry}
							>
								Retry
							</Button>
						) : undefined
					}
				/>
			) : null}

			{isLoading ? (
				<LoadingState message="Loading Codex accounts…" />
			) : isError && accounts.length === 0 ? null : accounts.length === 0 ? (
				<EmptyState
					title="No accounts yet"
					description={
						overview
							? undefined
							: "Add a ChatGPT account to track its Codex usage."
					}
				/>
			) : (
				<div className="grid gap-2">
					{accounts
						.filter(
							(account) =>
								!favoritesOnly || favorites.includes(`codex:${account.id}`),
						)
						.map((account, index) => (
							<CodexAccountCard
								key={account.id}
								account={account}
								overview={overview}
								fallbackTitle={`Codex account ${index + 1}`}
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
							Finish signing in in your browser
						</AlertDialogTitle>
						<AlertDialogDescription>
							Complete the official Codex sign-in to connect this account. The
							page will update when sign-in finishes.
						</AlertDialogDescription>
					</AlertDialogHeader>
					<AlertDialogFooter>
						<AlertDialogCancel disabled={!loginAttempt}>
							Cancel login
						</AlertDialogCancel>
					</AlertDialogFooter>
				</AlertDialogContent>
			</AlertDialog>

			<ConfirmDialog
				open={identityCandidate !== null}
				onOpenChange={(open) => {
					if (!open && !isConfirmingIdentity) void cancelLogin();
				}}
				title="Confirm account identity"
				description={`Codex could not confirm this account automatically. Replace the saved session with ${identityCandidate ? describeCandidate(identityCandidate) : "this account"}?`}
				confirmLabel="Replace session"
				pending={isConfirmingIdentity}
				onConfirm={() => {
					void confirmLoginIdentity();
				}}
			/>
		</SectionCard>
	);
}
