import { ExternalLink, Power, RefreshCw, X } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import { BrandMark } from "@/components/shell/BrandMark";
import { ThemeProvider } from "@/components/shell/ThemeProvider";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Spinner } from "@/components/ui/spinner";
import { FavoriteTrayAccounts } from "@/features/coding-plans";
import { useFavoriteAccounts } from "@/lib/hooks/favorite-accounts";
import { openMainWindow, quitApp } from "@/lib/ipc/tray";
import { cn } from "@/lib/utils/utils";
import { TrayAccountItem } from "./TrayAccountItem";
import { useClaudeAccounts } from "./use-claude-accounts";
import { useTrayWindowLifecycle } from "./use-tray-window";

/** Compact React popover view rendered inside the system tray menu window. */
export function TrayMenuView() {
	const favorites = useFavoriteAccounts();
	const [refreshKey, setRefreshKey] = useState(0);
	const {
		state,
		isLoading,
		isBusy,
		pendingAction,
		errorMessage,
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
				<header
					data-tauri-drag-region=""
					className="flex items-center justify-between gap-2 border-b border-border px-2.5 py-1.25"
				>
					<Button
						type="button"
						variant="ghost"
						size="sm"
						aria-label="Open Agents Manager"
						title="Open Agents Manager"
						onClick={() => void openMainWindow()}
						className="h-7 min-w-0 gap-2 px-1.5 py-1 font-semibold tracking-tight hover:bg-transparent hover:text-inherit group-data-[pointer-inside=true]/tray:hover:bg-accent group-data-[pointer-inside=true]/tray:hover:text-accent-foreground"
					>
						<BrandMark className="size-5 shrink-0" />
						<span className="truncate text-xs">Agents Manager</span>
						<ExternalLink
							className="size-3 shrink-0 text-muted-foreground"
							aria-hidden="true"
						/>
					</Button>
					<Button
						type="button"
						variant="ghost"
						size="sm"
						disabled={isBusy}
						aria-label="Refresh quotas"
						title="Refresh quotas"
						onClick={() => {
							refreshQuotas(null);
							setRefreshKey((key) => key + 1);
						}}
						className="size-7 shrink-0 p-0 hover:bg-transparent hover:text-inherit group-data-[pointer-inside=true]/tray:hover:bg-accent group-data-[pointer-inside=true]/tray:hover:text-accent-foreground"
					>
						<RefreshCw
							className={cn("size-3.5", isRefreshing && "animate-spin")}
							aria-hidden="true"
						/>
					</Button>
				</header>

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

				<main
					ref={mainRef}
					className="min-h-0 flex-1 overflow-y-auto px-1.5 py-2"
				>
					<div ref={mainContentRef}>
						{isLoading ? (
							<div className="flex items-center justify-center gap-2 py-4 text-xs text-muted-foreground">
								<Spinner className="size-3.5" aria-hidden="true" />
								Loading accounts...
							</div>
						) : accounts.length === 0 && favorites.length === 0 ? (
							<div className="flex items-center justify-center px-3 py-4 text-center text-xs text-muted-foreground">
								No favorite accounts yet.
							</div>
						) : (
							<ul aria-label="Claude accounts" className="space-y-1.5">
								{accounts.map((account) => (
									<li key={account.uuid}>
										<TrayAccountItem
											account={account}
											nowMs={nowMs}
											isBusy={isBusy}
											isHovered={
												isPointerInside && hoveredAccountId === account.uuid
											}
											isSwitching={
												pendingAction?.kind === "switch" &&
												pendingAction.accountId === account.uuid
											}
											isConfirmingSwitch={confirmingSwitchId === account.uuid}
											onSwitch={handleSwitchRequest}
											onConfirmSwitch={handleConfirmSwitch}
											onCancelSwitch={() => setConfirmingSwitchId(null)}
										/>
									</li>
								))}
							</ul>
						)}
						<FavoriteTrayAccounts
							refreshKey={refreshKey}
							className={accounts.length ? "mt-2" : undefined}
						/>
					</div>
				</main>

				<footer className="flex flex-col gap-0.5 border-t border-border px-1.5 py-1.25">
					{isConfirmingQuit ? (
						<div className="grid grid-cols-2 gap-1">
							<Button
								type="button"
								variant="outline"
								size="sm"
								onClick={() => setIsConfirmingQuit(false)}
								className="text-2xs h-7 gap-1.5 px-2.5 py-1.5 font-medium"
							>
								<X className="size-3.5 shrink-0" aria-hidden="true" />
								Cancel
							</Button>
							<Button
								type="button"
								variant="destructive"
								size="sm"
								onClick={() => void quitApp()}
								className="text-2xs h-7 gap-1.5 px-2.5 py-1.5 font-medium"
							>
								<Power className="size-3.5 shrink-0" aria-hidden="true" />
								Confirm quit
							</Button>
						</div>
					) : (
						<Button
							type="button"
							variant="ghost"
							size="sm"
							onClick={() => setIsConfirmingQuit(true)}
							className="text-2xs h-7 w-full justify-start gap-2 px-2.5 py-1.5 font-medium text-muted-foreground hover:bg-transparent hover:text-muted-foreground group-data-[pointer-inside=true]/tray:hover:bg-destructive/10 group-data-[pointer-inside=true]/tray:hover:text-destructive focus-visible:text-destructive"
						>
							<Power className="size-3.5 shrink-0" aria-hidden="true" />
							Quit
						</Button>
					)}
				</footer>
			</div>
		</ThemeProvider>
	);
}
