import { useIsFetching, useQueryClient } from "@tanstack/react-query";
import { RefreshCw, TriangleAlert } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { ThemeProvider } from "@/components/shell/ThemeProvider";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { TooltipProvider } from "@/components/ui/tooltip";
import { useFavoriteAccounts } from "@/lib/hooks/favorite-accounts";
import { systemMetricsQueryKey } from "@/lib/ipc/system-monitor-schema";
import { openMainWindow } from "@/lib/ipc/tray";
import { ClaudeActionNotice } from "./ClaudeActionNotice";
import { TrayMenuBody } from "./TrayMenuBody";
import { TrayMenuFooter } from "./TrayMenuFooter";
import { TrayMenuHeader } from "./TrayMenuHeader";
import { TraySwitchNotice } from "./TraySwitchNotice";
import { useClaudeAccounts } from "./use-claude-accounts";
import { useTrayIconState } from "./use-tray-icon-state";
import { useTrayWindowLifecycle } from "./use-tray-window";

interface SwitchNoticeState {
	/** Display label of the account now active. */
	accountLabel: string;
	/** Account to switch back to when the notice action is used. */
	previousAccountId: string;
}

/** Compact React popover view rendered inside the system tray menu window. */
export function TrayMenuView() {
	const { t } = useTranslation();
	const favorites = useFavoriteAccounts();
	const queryClient = useQueryClient();
	const {
		trayIconState,
		selectPrimaryAccount,
		toggleExtras,
		toggleMonitorIcons,
	} = useTrayIconState(favorites);
	const [refreshKey, setRefreshKey] = useState(0);
	const [isFavoritesRefreshing, setIsFavoritesRefreshing] = useState(false);
	const monitorFetching = useIsFetching({ queryKey: systemMetricsQueryKey });
	const {
		state,
		isLoading,
		isBusy,
		pendingAction,
		errorMessage,
		actionNotice,
		switchAccount,
		refreshQuotas,
		retry,
	} = useClaudeAccounts();
	const [isConfirmingQuit, setIsConfirmingQuit] = useState(false);
	const [confirmingSwitchId, setConfirmingSwitchId] = useState<string | null>(
		null,
	);
	const [switchNotice, setSwitchNotice] = useState<SwitchNoticeState | null>(
		null,
	);
	const containerRef = useRef<HTMLDivElement>(null);
	const mainRef = useRef<HTMLElement>(null);
	const mainContentRef = useRef<HTMLDivElement>(null);

	const [nowMs, setNowMs] = useState(() => Date.now());
	useEffect(() => {
		const updateClock = () => setNowMs(Date.now());
		const timer = window.setInterval(updateClock, 60_000);
		window.addEventListener("focus", updateClock);
		return () => {
			window.clearInterval(timer);
			window.removeEventListener("focus", updateClock);
		};
	}, []);

	const dismissConfirmation = useCallback(() => {
		setIsConfirmingQuit(false);
		setConfirmingSwitchId(null);
	}, []);
	useTrayWindowLifecycle({
		containerRef,
		mainRef,
		mainContentRef,
		hasPendingConfirmation: isConfirmingQuit || confirmingSwitchId !== null,
		onDismissConfirmation: dismissConfirmation,
	});

	const accounts = (state?.accounts ?? [])
		.filter((account) => favorites.includes(`claude:${account.uuid}`))
		.sort((a, b) => Number(b.active) - Number(a.active));
	const isRefreshing =
		pendingAction?.kind === "refresh-all" ||
		isFavoritesRefreshing ||
		monitorFetching > 0;

	const handleSwitchRequest = (accountId: string) => {
		setIsConfirmingQuit(false);
		setSwitchNotice(null);
		setConfirmingSwitchId(accountId);
	};
	const handleConfirmSwitch = (accountId: string) => {
		const previous = accounts.find((account) => account.active);
		const target = accounts.find((account) => account.uuid === accountId);
		setConfirmingSwitchId(null);
		switchAccount(accountId, () => {
			const label =
				target?.displayName.trim() ||
				target?.email.trim() ||
				target?.uuid ||
				accountId;
			if (previous && previous.uuid !== accountId) {
				setSwitchNotice({
					accountLabel: label,
					previousAccountId: previous.uuid,
				});
			}
		});
	};
	const handleRefresh = () => {
		refreshQuotas(null);
		setRefreshKey((key) => key + 1);
		void queryClient.invalidateQueries({ queryKey: systemMetricsQueryKey });
	};
	const hasAnyFavorite = accounts.length > 0 || favorites.length > 0;

	return (
		<ThemeProvider>
			<TooltipProvider>
				<div
					ref={containerRef}
					className="flex max-h-screen w-screen flex-col overflow-hidden rounded-lg border border-border bg-popover text-popover-foreground"
				>
					<TrayMenuHeader
						isBusy={isBusy}
						isRefreshing={isRefreshing}
						extrasExpanded={trayIconState.extrasExpanded}
						monitorIconsExpanded={trayIconState.monitorIconsExpanded}
						onOpenMainWindow={() => void openMainWindow()}
						onToggleExtras={toggleExtras}
						onToggleMonitorIcons={toggleMonitorIcons}
						onRefresh={handleRefresh}
					/>
					{switchNotice ? (
						<TraySwitchNotice
							accountLabel={switchNotice.accountLabel}
							onSwitchBack={() =>
								handleSwitchRequest(switchNotice.previousAccountId)
							}
							onDismiss={() => setSwitchNotice(null)}
						/>
					) : null}
					{errorMessage ? (
						<Alert
							variant="destructive"
							className="flex items-center gap-2 rounded-none border-x-0 border-t-0 bg-destructive/10 px-2.5 py-1.5 text-xs"
						>
							<AlertDescription className="flex min-w-0 flex-1 items-center gap-2 text-xs text-destructive">
								<TriangleAlert
									className="size-3.5 shrink-0"
									aria-hidden="true"
								/>
								<span className="min-w-0 flex-1 wrap-anywhere">
									{errorMessage}
								</span>
							</AlertDescription>
							<Button
								type="button"
								variant="outline"
								size="sm"
								disabled={isBusy}
								onClick={retry}
								className="shrink-0 gap-1.5 px-2"
							>
								<RefreshCw className="size-3.5" aria-hidden="true" />
								{t("accounts.common.retry")}
							</Button>
						</Alert>
					) : null}

					<ClaudeActionNotice notice={actionNotice} compact />

					<TrayMenuBody
						isLoading={isLoading}
						hasAnyFavorite={hasAnyFavorite}
						accounts={accounts}
						favorites={favorites}
						nowMs={nowMs}
						isBusy={isBusy}
						desktopRunning={state?.desktopRunning ?? false}
						confirmingSwitchId={confirmingSwitchId}
						pendingAction={pendingAction}
						primaryAccountKey={trayIconState.primaryAccountKey}
						effectivePrimaryAccountKey={
							trayIconState.effectivePrimaryAccountKey
						}
						refreshKey={refreshKey}
						isMonitorExpanded={trayIconState.monitorIconsExpanded}
						mainRef={mainRef}
						mainContentRef={mainContentRef}
						onSelectPrimaryAccount={selectPrimaryAccount}
						onSwitch={handleSwitchRequest}
						onConfirmSwitch={handleConfirmSwitch}
						onCancelSwitch={() => setConfirmingSwitchId(null)}
						onFavoritesRefreshingChange={setIsFavoritesRefreshing}
					/>

					<TrayMenuFooter
						isConfirmingQuit={isConfirmingQuit}
						onRequestQuit={() => {
							setConfirmingSwitchId(null);
							setIsConfirmingQuit(true);
						}}
						onCancelQuit={() => setIsConfirmingQuit(false)}
					/>
				</div>
			</TooltipProvider>
		</ThemeProvider>
	);
}
