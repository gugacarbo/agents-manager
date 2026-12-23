import { Power, X } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { ThemeProvider } from "@/components/shell/ThemeProvider";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Spinner } from "@/components/ui/spinner";
import { TooltipProvider } from "@/components/ui/tooltip";
import { FavoriteTrayAccounts } from "@/features/favorite-accounts";
import { useFavoriteAccounts } from "@/lib/hooks/favorite-accounts";
import { openMainWindow, quitApp } from "@/lib/ipc/tray";
import { ClaudeActionNotice } from "./ClaudeActionNotice";
import { TrayClaudeAccounts } from "./TrayClaudeAccounts";
import { TrayMenuHeader } from "./TrayMenuHeader";
import { ProtectedTraySystemMonitorIcons } from "./TraySystemMonitorIcons";
import { useClaudeAccounts } from "./use-claude-accounts";
import { useTrayIconState } from "./use-tray-icon-state";
import { useTrayWindowLifecycle } from "./use-tray-window";

/** Compact React popover view rendered inside the system tray menu window. */
export function TrayMenuView() {
	const { t } = useTranslation();
	const favorites = useFavoriteAccounts();
	const {
		trayIconState,
		selectPrimaryAccount,
		toggleExtras,
		toggleMonitorIcons,
	} = useTrayIconState(favorites);
	const [refreshKey, setRefreshKey] = useState(0);
	const {
		state,
		isLoading,
		isBusy,
		pendingAction,
		errorMessage,
		actionNotice,
		switchAccount,
		refreshQuotas,
	} = useClaudeAccounts();
	const [isConfirmingQuit, setIsConfirmingQuit] = useState(false);
	const [confirmingSwitchId, setConfirmingSwitchId] = useState<string | null>(
		null,
	);
	const [isPointerInside, setIsPointerInside] = useState(false);
	const [hoveredAccountId, setHoveredAccountId] = useState<string | null>(null);
	const containerRef = useRef<HTMLDivElement>(null);
	const mainRef = useRef<HTMLElement>(null);
	const mainContentRef = useRef<HTMLDivElement>(null);
	const quitRef = useRef<HTMLButtonElement>(null);
	const cancelQuitRef = useRef<HTMLButtonElement>(null);
	const wasConfirmingQuitRef = useRef(false);
	useEffect(() => {
		if (isConfirmingQuit) cancelQuitRef.current?.focus();
		else if (wasConfirmingQuitRef.current) quitRef.current?.focus();
		wasConfirmingQuitRef.current = isConfirmingQuit;
	}, [isConfirmingQuit]);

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
	const clearPointerHover = useCallback(() => {
		setIsPointerInside(false);
		setHoveredAccountId(null);
	}, []);
	const syncHoveredTarget = useCallback((target: EventTarget | null) => {
		setIsPointerInside(true);
		const card =
			target instanceof Element
				? target.closest<HTMLElement>("[data-account-id]")
				: null;
		const nextId = card?.dataset.accountId ?? null;
		setHoveredAccountId((prev) => (prev === nextId ? prev : nextId));
	}, []);

	useTrayWindowLifecycle({
		containerRef,
		mainRef,
		mainContentRef,
		hasPendingConfirmation: isConfirmingQuit || confirmingSwitchId !== null,
		onDismissConfirmation: dismissConfirmation,
		onPointerLeaveMenu: clearPointerHover,
	});

	const accounts = (state?.accounts ?? [])
		.filter((account) => favorites.includes(`claude:${account.uuid}`))
		.sort((a, b) => Number(b.active) - Number(a.active));
	const isRefreshing = pendingAction?.kind === "refresh-all";
	const handleSwitchRequest = (accountId: string) => {
		setIsConfirmingQuit(false);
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
		<ThemeProvider>
			<TooltipProvider>
				{/* biome-ignore lint/a11y/noStaticElementInteractions: tracks active pointer location to clear hover when WebKitGTK drops fast exit crossing events. */}
				<div
					ref={containerRef}
					data-pointer-inside={isPointerInside ? "true" : undefined}
					onMouseMove={(event) => syncHoveredTarget(event.target)}
					onPointerMove={(event) => syncHoveredTarget(event.target)}
					onMouseLeave={clearPointerHover}
					onPointerLeave={clearPointerHover}
					className="group/tray flex max-h-screen w-screen flex-col overflow-hidden rounded-lg border border-border bg-popover text-popover-foreground select-none"
				>
					<TrayMenuHeader
						isBusy={isBusy}
						isRefreshing={isRefreshing}
						extrasExpanded={trayIconState.extrasExpanded}
						monitorIconsExpanded={trayIconState.monitorIconsExpanded}
						onOpenMainWindow={() => void openMainWindow()}
						onToggleExtras={toggleExtras}
						onToggleMonitorIcons={toggleMonitorIcons}
						onRefresh={() => {
							refreshQuotas(null);
							setRefreshKey((key) => key + 1);
						}}
					/>
					{trayIconState.monitorIconsExpanded ? (
						<ProtectedTraySystemMonitorIcons />
					) : null}

					{errorMessage ? (
						<Alert
							variant="destructive"
							className="rounded-none border-x-0 border-t-0 bg-destructive/10 px-3 py-1.5 text-xs"
						>
							<AlertDescription className="text-xs text-destructive">
								{errorMessage}
							</AlertDescription>
						</Alert>
					) : null}

					<ClaudeActionNotice notice={actionNotice} compact />

					<main
						ref={mainRef}
						className="min-h-0 flex-1 overflow-y-auto px-1.5 py-2"
					>
						<div ref={mainContentRef}>
							{isLoading ? (
								<div className="flex items-center justify-center gap-2 py-4 text-xs text-muted-foreground">
									<Spinner className="size-3.5" aria-hidden="true" />
									{t("accounts.claude.tray.loading")}
								</div>
							) : accounts.length === 0 && favorites.length === 0 ? (
								<div className="flex items-center justify-center px-3 py-4 text-center text-xs text-muted-foreground">
									{t("accounts.claude.tray.noFavorites")}
								</div>
							) : (
								<TrayClaudeAccounts
									accounts={accounts}
									nowMs={nowMs}
									isBusy={isBusy}
									isPointerInside={isPointerInside}
									hoveredAccountId={hoveredAccountId}
									confirmingSwitchId={confirmingSwitchId}
									primaryAccountKey={trayIconState.primaryAccountKey}
									effectivePrimaryAccountKey={
										trayIconState.effectivePrimaryAccountKey
									}
									onSelectPrimaryAccount={selectPrimaryAccount}
									isSwitchingAccount={(accountId) =>
										pendingAction?.kind === "switch" &&
										pendingAction.accountId === accountId
									}
									onSwitch={handleSwitchRequest}
									onConfirmSwitch={handleConfirmSwitch}
									onCancelSwitch={() => setConfirmingSwitchId(null)}
								/>
							)}
							<FavoriteTrayAccounts
								refreshKey={refreshKey}
								nowMs={nowMs}
								primaryAccountKey={trayIconState.primaryAccountKey}
								effectivePrimaryAccountKey={
									trayIconState.effectivePrimaryAccountKey
								}
								onSelectPrimaryAccount={selectPrimaryAccount}
								className={accounts.length ? "mt-2" : undefined}
							/>
						</div>
					</main>

					<footer className="flex flex-col gap-0.5 border-t border-border px-1.5 py-1.25">
						{isConfirmingQuit ? (
							<div className="grid grid-cols-2 gap-1">
								<Button
									ref={cancelQuitRef}
									type="button"
									variant="outline"
									size="sm"
									onClick={() => setIsConfirmingQuit(false)}
									className="text-2xs h-7 gap-1.5 px-2.5 py-1.5 font-medium"
								>
									<X className="size-3.5 shrink-0" aria-hidden="true" />
									{t("accounts.common.cancel")}
								</Button>
								<Button
									type="button"
									variant="destructive"
									size="sm"
									onClick={() => void quitApp()}
									className="text-2xs h-7 gap-1.5 px-2.5 py-1.5 font-medium"
								>
									<Power className="size-3.5 shrink-0" aria-hidden="true" />
									{t("accounts.claude.tray.confirmQuit")}
								</Button>
							</div>
						) : (
							<Button
								ref={quitRef}
								type="button"
								variant="ghost"
								size="sm"
								onClick={() => setIsConfirmingQuit(true)}
								className="text-2xs h-7 w-full justify-start gap-2 px-2.5 py-1.5 font-medium text-muted-foreground hover:bg-transparent hover:text-muted-foreground group-data-[pointer-inside=true]/tray:hover:bg-destructive/10 group-data-[pointer-inside=true]/tray:hover:text-destructive focus-visible:text-destructive"
							>
								<Power className="size-3.5 shrink-0" aria-hidden="true" />
								{t("accounts.claude.tray.quit")}
							</Button>
						)}
					</footer>
				</div>
			</TooltipProvider>
		</ThemeProvider>
	);
}
