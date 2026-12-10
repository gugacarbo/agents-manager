import { AlertCircle, Download } from "lucide-react";
import { useId, useState } from "react";
import {
	ActionToolbar,
	ConfirmDialog,
	EmptyState,
	LoadingState,
	SectionCard,
} from "@/components/patterns";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Field, FieldLabel } from "@/components/ui/field";
import { Switch } from "@/components/ui/switch";
import { useFavoriteAccounts } from "@/lib/hooks/favorite-accounts";
import { ClaudeAccountCard } from "./ClaudeAccountCard";
import type { useClaudeAccounts } from "./use-claude-accounts";

function formatLastSwitch(value: string | null): string {
	if (!value) return "Never";
	const date = new Date(value);
	return Number.isNaN(date.getTime()) ? "Never" : date.toLocaleString();
}

/** Unified Claude Desktop account switcher and live quota view. */
export function ClaudeAccountsSection({
	accountState,
	overview = false,
	favoritesOnly = false,
}: {
	overview?: boolean;
	favoritesOnly?: boolean;
	accountState: ReturnType<typeof useClaudeAccounts>;
}) {
	const favorites = useFavoriteAccounts();
	const sshImportId = useId();
	const [removingId, setRemovingId] = useState<string | null>(null);
	const [confirmingSwitchId, setConfirmingSwitchId] = useState<string | null>(
		null,
	);
	const {
		state,
		isLoading,
		isError,
		errorMessage,
		pendingAction,
		isBusy,
		retry,
		switchAccount,
		refreshQuotas,
		importChats,
		setSshImport,
		removeAccount,
	} = accountState;

	const accounts = state?.accounts ?? [];
	const importingChats = pendingAction?.kind === "import-chats";

	const handleSwitchRequest = (accountId: string) => {
		if (state?.desktopRunning) {
			setConfirmingSwitchId(accountId);
			return;
		}
		switchAccount(accountId);
	};

	const handleConfirmSwitch = (accountId: string) => {
		setConfirmingSwitchId(null);
		switchAccount(accountId);
	};

	const confirmingSwitchAccount =
		confirmingSwitchId === null
			? null
			: (accounts.find((account) => account.uuid === confirmingSwitchId) ??
				null);
	const confirmingAccountTitle = confirmingSwitchAccount
		? confirmingSwitchAccount.displayName.trim() ||
			confirmingSwitchAccount.email ||
			confirmingSwitchAccount.uuid
		: "";

	return (
		<SectionCard
			className="border-0 bg-transparent shadow-none"
			headerClassName="px-0 pt-0 pb-2 sm:px-0"
			contentClassName="px-0 pb-0 sm:px-0"
			title="Claude"
			meta={
				!overview && state ? (
					<span role="status">
						{state.desktopRunning ? "Desktop running" : "Desktop closed"} · Last
						switch: {formatLastSwitch(state.lastSwitchAt)}
					</span>
				) : undefined
			}
			toolbar={
				overview ? undefined : (
					<ActionToolbar
						start={
							<Button
								variant="outline"
								disabled={isBusy || !state?.activeAccountId}
								onClick={importChats}
							>
								<Download aria-hidden="true" />
								{importingChats ? "Importing…" : "Import chats"}
							</Button>
						}
						end={
							<Field orientation="horizontal" className="w-auto gap-2">
								<Switch
									id={sshImportId}
									checked={state?.sshImport ?? false}
									disabled={isBusy || !state}
									onCheckedChange={setSshImport}
								/>
								<FieldLabel htmlFor={sshImportId}>
									Import SSH chats on switch
								</FieldLabel>
							</Field>
						}
					/>
				)
			}
		>
			{errorMessage ? (
				<Alert variant="destructive">
					<AlertCircle className="size-4" aria-hidden="true" />
					<AlertTitle>Claude Desktop account error</AlertTitle>
					<AlertDescription className="gap-2">
						<span>{errorMessage}</span>
						{!overview && isError && !state ? (
							<Button
								variant="outline"
								size="sm"
								disabled={isBusy}
								onClick={retry}
							>
								Retry
							</Button>
						) : null}
					</AlertDescription>
				</Alert>
			) : null}

			{isLoading ? (
				<LoadingState message="Loading Claude accounts…" />
			) : state && accounts.length === 0 ? (
				<EmptyState
					title="No accounts yet"
					description={
						overview
							? undefined
							: "Sign in to Claude Desktop or click Add account to save your first account snapshot."
					}
				/>
			) : state ? (
				<section aria-label="Saved accounts" className="grid gap-2">
					{accounts
						.filter(
							(account) =>
								!favoritesOnly || favorites.includes(`claude:${account.uuid}`),
						)
						.map((account) => (
							<ClaudeAccountCard
								key={account.uuid}
								account={account}
								overview={overview}
								isBusy={isBusy}
								pendingAction={pendingAction}
								onSwitch={handleSwitchRequest}
								onRefresh={(accountId) => refreshQuotas(accountId)}
								onRemove={setRemovingId}
							/>
						))}
				</section>
			) : null}

			<ConfirmDialog
				open={removingId !== null}
				onOpenChange={(open) => {
					if (!open) setRemovingId(null);
				}}
				title="Remove account?"
				description="Remove this saved Claude account?"
				confirmLabel="Remove"
				pending={isBusy}
				onConfirm={() => {
					if (removingId) removeAccount(removingId);
					setRemovingId(null);
				}}
			/>
			<ConfirmDialog
				open={confirmingSwitchAccount !== null}
				onOpenChange={(open) => {
					if (!open) setConfirmingSwitchId(null);
				}}
				title="Switch Claude Desktop account?"
				description={`Claude Desktop is open. Close it and switch to ${confirmingAccountTitle}?`}
				confirmLabel="Close & switch"
				pending={isBusy}
				onConfirm={() => {
					if (confirmingSwitchAccount) {
						handleConfirmSwitch(confirmingSwitchAccount.uuid);
					}
				}}
			/>
		</SectionCard>
	);
}
