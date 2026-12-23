import { Download } from "lucide-react";
import { useId, useState } from "react";
import { useTranslation } from "react-i18next";
import {
	ActionToolbar,
	ConfirmDialog,
	EmptyState,
	ErrorState,
	LoadingState,
	SectionCard,
} from "@/components/patterns";
import { Button } from "@/components/ui/button";
import { Field, FieldLabel } from "@/components/ui/field";
import { Switch } from "@/components/ui/switch";
import { useFavoriteAccounts } from "@/lib/hooks/favorite-accounts";
import { ClaudeAccountCard } from "./ClaudeAccountCard";
import { ClaudeActionNotice } from "./ClaudeActionNotice";
import type { useClaudeAccounts } from "./use-claude-accounts";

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
	const { t, i18n } = useTranslation();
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
		actionNotice,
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
	const visibleAccounts = accounts.filter(
		(account) => !favoritesOnly || favorites.includes(`claude:${account.uuid}`),
	);
	const importingChats = pendingAction?.kind === "import-chats";

	const formatLastSwitch = (value: string | null): string => {
		if (!value) return t("accounts.claude.never");
		const date = new Date(value);
		return Number.isNaN(date.getTime())
			? t("accounts.claude.never")
			: date.toLocaleString(i18n.language);
	};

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

	const accountTitle = (accountId: string | null) => {
		const account = accounts.find((item) => item.uuid === accountId);
		return account
			? account.displayName.trim() || account.email || account.uuid
			: "";
	};

	const confirmingSwitchAccount =
		confirmingSwitchId === null
			? null
			: (accounts.find((account) => account.uuid === confirmingSwitchId) ??
				null);
	return (
		<SectionCard
			className="border-0 bg-transparent shadow-none"
			headerClassName="px-0 pt-0 pb-2 sm:px-0"
			contentClassName="px-0 pb-0 sm:px-0"
			title={t("accounts.claude.title")}
			meta={
				!overview && state ? (
					<span role="status">
						{state.desktopRunning
							? t("accounts.claude.section.desktopRunning")
							: t("accounts.claude.section.desktopClosed")}{" "}
						·{" "}
						{t("accounts.claude.section.lastSwitch", {
							date: formatLastSwitch(state.lastSwitchAt),
						})}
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
								{importingChats
									? t("accounts.claude.section.importing")
									: t("accounts.claude.section.importChats")}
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
									{t("accounts.claude.section.sshImport")}
								</FieldLabel>
							</Field>
						}
					/>
				)
			}
		>
			{errorMessage ? (
				<ErrorState
					title={t("accounts.claude.errorTitle")}
					message={errorMessage}
					action={
						isError && !state ? (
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

			<ClaudeActionNotice notice={actionNotice} />

			{isLoading ? (
				<LoadingState message={t("accounts.claude.loading")} />
			) : state && visibleAccounts.length === 0 ? (
				<EmptyState
					title={t("accounts.common.noAccounts")}
					description={
						overview ? undefined : t("accounts.claude.emptyDescription")
					}
				/>
			) : state ? (
				<section
					aria-label={t("accounts.claude.savedAccounts")}
					className="grid gap-2"
				>
					{visibleAccounts.map((account) => (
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
				title={t("accounts.claude.remove.title")}
				description={t("accounts.claude.remove.description", {
					account: accountTitle(removingId),
				})}
				confirmLabel={t("accounts.common.remove")}
				variant="destructive"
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
				title={t("accounts.claude.switch.title")}
				description={t("accounts.claude.switch.description", {
					account: accountTitle(confirmingSwitchId),
				})}
				confirmLabel={t("accounts.claude.switch.confirm")}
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
