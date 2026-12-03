import { RefreshCw, UserPlus } from "lucide-react";
import {
	ActionToolbar,
	ConfirmDialog,
	EmptyState,
	ErrorState,
	LoadingState,
	PageShell,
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
import { Spinner } from "@/components/ui/spinner";
import { CodexAccountCard } from "./CodexAccountCard";
import { useCodexAccounts } from "./use-codex-accounts";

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
export function CodexAccountsPage() {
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
		refreshAll,
		refreshOne,
		cancelLogin,
		confirmLoginIdentity,
	} = useCodexAccounts();
	const adding = pendingAction?.kind === "add";
	const refreshingAll = pendingAction?.kind === "refresh-all";
	const identityCandidate = loginConfirmation?.candidate ?? null;

	return (
		<PageShell
			width="wide"
			title="Codex accounts"
			description="Track usage across your ChatGPT accounts connected to Codex."
			toolbar={
				<ActionToolbar
					surface="card"
					start={
						<>
							<Button
								disabled={isBusy || isLoading}
								onClick={() => void beginLogin()}
							>
								{adding ? (
									<Spinner aria-hidden="true" />
								) : (
									<UserPlus aria-hidden="true" />
								)}
								<span>Add account</span>
							</Button>
							<Button
								variant="outline"
								disabled={isBusy || isLoading || accounts.length === 0}
								onClick={refreshAll}
							>
								{refreshingAll ? (
									<Spinner aria-hidden="true" />
								) : (
									<RefreshCw aria-hidden="true" />
								)}
								<span>Refresh all</span>
							</Button>
						</>
					}
				/>
			}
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
						isError && accounts.length === 0 ? (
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
					description="Add a ChatGPT account to track its Codex usage."
				/>
			) : (
				<SectionCard title="Saved accounts" flush>
					<div className="grid gap-4 p-4 sm:p-6">
						{accounts.map((account, index) => (
							<CodexAccountCard
								key={account.id}
								account={account}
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
				</SectionCard>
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
		</PageShell>
	);
}
