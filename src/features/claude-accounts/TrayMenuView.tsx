import { ExternalLink, Loader2, Power, RefreshCw, X } from "lucide-react";
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { BrandMark } from "@/components/brand-mark";
import { ThemeProvider } from "@/components/theme-provider";
import { Button } from "@/components/ui/button";
import {
	hideTrayMenu,
	openMainWindow,
	quitApp,
	resizeTrayMenu,
} from "@/lib/tray";
import { cn } from "@/lib/utils";
import { TrayAccountItem } from "./TrayAccountItem";
import { computeDesiredTrayHeight } from "./tray-menu-utils";
import { useClaudeAccounts } from "./use-claude-accounts";

/** Compact React popover view rendered inside the system tray menu window. */
export function TrayMenuView() {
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
	const [nowMs, setNowMs] = useState(() => Date.now());
	const containerRef = useRef<HTMLDivElement>(null);
	const mainRef = useRef<HTMLElement>(null);
	const mainContentRef = useRef<HTMLDivElement>(null);
	const lastSentHeightRef = useRef<number | null>(null);

	useEffect(() => {
		const refreshClock = () => setNowMs(Date.now());
		const clearConfirmations = () => {
			setIsConfirmingQuit(false);
			setConfirmingSwitchId(null);
		};
		const handleBlur = () => {
			clearConfirmations();
			if (document.visibilityState === "visible") {
				void hideTrayMenu();
			}
		};
		const handleVisibility = () => {
			if (document.visibilityState === "visible") {
				refreshClock();
			} else {
				clearConfirmations();
			}
		};
		const onKeyDown = (event: KeyboardEvent) => {
			if (event.key !== "Escape") return;
			event.preventDefault();
			if (isConfirmingQuit) {
				setIsConfirmingQuit(false);
			} else if (confirmingSwitchId !== null) {
				setConfirmingSwitchId(null);
			} else {
				void hideTrayMenu();
			}
		};

		const intervalId = window.setInterval(refreshClock, 30_000);
		window.addEventListener("focus", refreshClock);
		window.addEventListener("blur", handleBlur);
		document.addEventListener("visibilitychange", handleVisibility);
		window.addEventListener("keydown", onKeyDown);
		return () => {
			window.clearInterval(intervalId);
			window.removeEventListener("focus", refreshClock);
			window.removeEventListener("blur", handleBlur);
			document.removeEventListener("visibilitychange", handleVisibility);
			window.removeEventListener("keydown", onKeyDown);
		};
	}, [isConfirmingQuit, confirmingSwitchId]);

	useLayoutEffect(() => {
		const container = containerRef.current;
		if (!container) return;

		const syncHeight = () => {
			const desired = computeDesiredTrayHeight(container, mainRef.current);
			if (desired > 0 && desired !== lastSentHeightRef.current) {
				lastSentHeightRef.current = desired;
				void resizeTrayMenu(desired);
			}
		};

		syncHeight();
		if (typeof ResizeObserver === "undefined") return;
		const observer = new ResizeObserver(syncHeight);
		observer.observe(container);
		if (mainContentRef.current) {
			observer.observe(mainContentRef.current);
		}
		return () => observer.disconnect();
	}, []);

	const accounts = state?.accounts ?? [];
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
			<div
				ref={containerRef}
				className="flex max-h-screen w-screen flex-col overflow-hidden rounded-lg border border-border bg-popover text-popover-foreground"
			>
				<header
					data-tauri-drag-region=""
					className="flex items-center justify-between gap-2 border-b border-border px-3 py-1.5"
				>
					<div className="pointer-events-none flex min-w-0 items-center gap-2">
						<BrandMark className="size-5 shrink-0" />
						<span className="truncate text-xs font-semibold tracking-tight">
							Agents Manager
						</span>
					</div>
					<Button
						type="button"
						variant="ghost"
						size="sm"
						disabled={isBusy}
						aria-label="Refresh quotas"
						onClick={() => refreshQuotas(null)}
						className="size-7 shrink-0 p-0"
					>
						<RefreshCw
							className={cn("size-3.5", isRefreshing && "animate-spin")}
							aria-hidden="true"
						/>
					</Button>
				</header>

				{errorMessage ? (
					<p
						role="alert"
						className="border-b border-border bg-destructive/10 px-3 py-1.5 text-xs text-destructive"
					>
						{errorMessage}
					</p>
				) : null}

				<main ref={mainRef} className="min-h-0 flex-1 overflow-y-auto p-1">
					<div ref={mainContentRef}>
						{isLoading ? (
							<div className="flex items-center justify-center py-4 text-xs text-muted-foreground">
								<Loader2
									className="mr-2 size-3.5 animate-spin"
									aria-hidden="true"
								/>
								Loading accounts...
							</div>
						) : accounts.length === 0 ? (
							<div className="flex items-center justify-center px-3 py-4 text-center text-xs text-muted-foreground">
								No saved Claude accounts yet.
							</div>
						) : (
							<ul aria-label="Claude accounts" className="space-y-1">
								{accounts.map((account) => (
									<li key={account.uuid}>
										<TrayAccountItem
											account={account}
											nowMs={nowMs}
											isBusy={isBusy}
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
					</div>
				</main>

				<footer className="space-y-0 border-t border-border p-1">
					<Button
						type="button"
						variant="ghost"
						onClick={() => void openMainWindow()}
						className="text-2xs h-6 w-full justify-start gap-2 px-2 font-medium"
					>
						<ExternalLink className="size-3.5 shrink-0" aria-hidden="true" />
						Open Agents Manager
					</Button>
					{isConfirmingQuit ? (
						<div className="grid grid-cols-2 gap-1">
							<Button
								type="button"
								variant="outline"
								size="sm"
								onClick={() => setIsConfirmingQuit(false)}
								className="text-2xs h-6 gap-1.5 font-medium"
							>
								<X className="size-3.5 shrink-0" aria-hidden="true" />
								Cancel
							</Button>
							<Button
								type="button"
								variant="outline"
								size="sm"
								onClick={() => void quitApp()}
								className="text-2xs h-6 gap-1.5 border-destructive/40 bg-destructive font-medium text-destructive-foreground hover:bg-destructive/90"
							>
								<Power className="size-3.5 shrink-0" aria-hidden="true" />
								Confirm quit
							</Button>
						</div>
					) : (
						<Button
							type="button"
							variant="ghost"
							onClick={() => setIsConfirmingQuit(true)}
							className="text-2xs h-6 w-full justify-start gap-2 px-2 font-medium text-destructive hover:text-destructive"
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
