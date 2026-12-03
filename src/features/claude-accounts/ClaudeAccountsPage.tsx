import { AlertCircle, Download, RefreshCw, UserPlus } from "lucide-react";
import { useId, useState } from "react";
import { EmptyState, LoadingState, PageHeader } from "@/components/patterns";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent } from "@/components/ui/card";
import { Field, FieldLabel } from "@/components/ui/field";
import { Spinner } from "@/components/ui/spinner";
import { Switch } from "@/components/ui/switch";
import { ClaudeAccountCard } from "./ClaudeAccountCard";
import { useClaudeAccounts } from "./use-claude-accounts";

function formatLastSwitch(value: string | null): string {
	if (!value) return "Never";
	const date = new Date(value);
	return Number.isNaN(date.getTime()) ? "Never" : date.toLocaleString();
}

/** Unified Claude Desktop account switcher and live quota view. */
export function ClaudeAccountsPage() {
	const sshImportId = useId();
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
		addAccount,
		switchAccount,
		refreshQuotas,
		importChats,
		setSshImport,
		removeAccount,
	} = useClaudeAccounts();

	const accounts = state?.accounts ?? [];
	const adding = pendingAction?.kind === "add";
	const refreshingAll = pendingAction?.kind === "refresh-all";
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

	return (
		<div className="max-w-4xl space-y-6">
			<PageHeader
				title="Claude accounts"
				description="Switch Claude Desktop accounts while sharing your ~/.config/Claude preferences and MCPs. Live quotas are read without closing Desktop; adding, switching accounts, or importing chats restarts Claude Desktop automatically."
				actions={
					state ? (
						<div className="flex flex-wrap items-center gap-2.5">
							<Badge
								role="status"
								variant={state.desktopRunning ? "success" : "muted"}
							>
								{state.desktopRunning ? "Desktop running" : "Desktop closed"}
							</Badge>
							<span className="text-xs text-muted-foreground">
								Last switch: {formatLastSwitch(state.lastSwitchAt)}
							</span>
						</div>
					) : undefined
				}
			/>

			<Card>
				<CardContent className="flex flex-wrap items-center justify-between gap-4 p-4">
					<div className="flex flex-wrap items-center gap-2">
						<Button disabled={isBusy || !state} onClick={addAccount}>
							{adding ? (
								<Spinner aria-hidden="true" />
							) : (
								<UserPlus className="size-4" aria-hidden="true" />
							)}
							<span>Add account</span>
						</Button>
						<Button
							variant="outline"
							disabled={isBusy || !state}
							onClick={() => refreshQuotas(null)}
						>
							{refreshingAll ? (
								<Spinner aria-hidden="true" />
							) : (
								<RefreshCw className="size-4" aria-hidden="true" />
							)}
							<span>Refresh all</span>
						</Button>
						<Button
							variant="outline"
							disabled={isBusy || !state?.activeAccountId}
							onClick={importChats}
						>
							{importingChats ? (
								<Spinner aria-hidden="true" />
							) : (
								<Download className="size-4" aria-hidden="true" />
							)}
							<span>Import chats</span>
						</Button>
					</div>

					<Field orientation="horizontal" className="w-auto gap-2">
						<Switch
							id={sshImportId}
							checked={state?.sshImport ?? false}
							disabled={isBusy || !state}
							onCheckedChange={(checked) => setSshImport(checked)}
						/>
						<FieldLabel htmlFor={sshImportId}>
							Import SSH chats on switch
						</FieldLabel>
					</Field>
				</CardContent>
			</Card>

			{errorMessage ? (
				<Alert variant="destructive">
					<AlertCircle className="size-4" aria-hidden="true" />
					<AlertTitle>Claude Desktop account error</AlertTitle>
					<AlertDescription className="gap-2">
						<span>{errorMessage}</span>
						{isError && !state ? (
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
					title="No saved Claude Desktop accounts yet."
					description="Sign in to Claude Desktop or click Add account to save your first account snapshot."
				/>
			) : state ? (
				<section aria-label="Saved accounts" className="grid gap-4">
					{accounts.map((account) => (
						<ClaudeAccountCard
							key={account.uuid}
							account={account}
							isBusy={isBusy}
							isConfirmingSwitch={confirmingSwitchId === account.uuid}
							pendingAction={pendingAction}
							onSwitch={handleSwitchRequest}
							onConfirmSwitch={handleConfirmSwitch}
							onCancelSwitch={() => setConfirmingSwitchId(null)}
							onRefresh={(accountId) => refreshQuotas(accountId)}
							onRemove={removeAccount}
						/>
					))}
				</section>
			) : null}
		</div>
	);
}
