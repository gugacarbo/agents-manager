import { useIsFetching, useQueryClient } from "@tanstack/react-query";
import { RefreshCw, TriangleAlert } from "lucide-react";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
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
import { useClaudeAccounts } from "./use-claude-accounts";
import { useTrayIconState } from "./use-tray-icon-state";
import { useTrayWindowLifecycle } from "./use-tray-window";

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
		refreshQuotas,
		retry,
	} = useClaudeAccounts();
	const [isConfirmingQuit, setIsConfirmingQuit] = useState(false);
	const containerRef = useRef<HTMLDivElement>(null);
	const mainRef = useRef<HTMLElement>(null);
	const mainContentRef = useRef<HTMLDivElement>(null);

	const [nowMs, setNowMs] = useState(() => Date.now());
	useEffect(() => {
		// The tray window stays mounted while hidden; skip re-renders until it is shown again.
		const updateClock = () => {
			if (document.visibilityState === "visible") setNowMs(Date.now());
		};
		const timer = window.setInterval(updateClock, 60_000);
		window.addEventListener("focus", updateClock);
		document.addEventListener("visibilitychange", updateClock);
		return () => {
			window.clearInterval(timer);
			window.removeEventListener("focus", updateClock);
			document.removeEventListener("visibilitychange", updateClock);
		};
	}, []);

	const dismissConfirmation = useCallback(() => {
		setIsConfirmingQuit(false);
	}, []);
	const hasMoreBelow = useTrayWindowLifecycle({
		containerRef,
		mainRef,
		mainContentRef,
		hasPendingConfirmation: isConfirmingQuit,
		onDismissConfirmation: dismissConfirmation,
	});

	const accounts = useMemo(
		() =>
			(state?.accounts ?? [])
				.filter((account) => favorites.includes(`claude:${account.uuid}`))
				.sort((a, b) => Number(b.active) - Number(a.active)),
		[state?.accounts, favorites],
	);
	const isRefreshing =
		pendingAction?.kind === "refresh-all" ||
		isFavoritesRefreshing ||
		monitorFetching > 0;

	const handleRefresh = useCallback(() => {
		refreshQuotas(null);
		setRefreshKey((key) => key + 1);
		void queryClient.invalidateQueries({ queryKey: systemMetricsQueryKey });
	}, [refreshQuotas, queryClient]);
	const hasAnyFavorite = accounts.length > 0 || favorites.length > 0;

	return (
		<ThemeProvider>
			<TooltipProvider>
				<div
					ref={containerRef}
					className="flex max-h-screen w-screen flex-col overflow-hidden rounded-lg border border-border bg-popover text-popover-foreground"
				>
					<h1 className="sr-only">{t("app.name")}</h1>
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
						primaryAccountKey={trayIconState.primaryAccountKey}
						effectivePrimaryAccountKey={
							trayIconState.effectivePrimaryAccountKey
						}
						refreshKey={refreshKey}
						isMonitorExpanded={trayIconState.monitorIconsExpanded}
						hasMoreBelow={hasMoreBelow}
						mainRef={mainRef}
						mainContentRef={mainContentRef}
						onSelectPrimaryAccount={selectPrimaryAccount}
						onFavoritesRefreshingChange={setIsFavoritesRefreshing}
					/>

					<TrayMenuFooter
						isConfirmingQuit={isConfirmingQuit}
						onRequestQuit={() => setIsConfirmingQuit(true)}
						onCancelQuit={() => setIsConfirmingQuit(false)}
					/>
				</div>
			</TooltipProvider>
		</ThemeProvider>
	);
}
