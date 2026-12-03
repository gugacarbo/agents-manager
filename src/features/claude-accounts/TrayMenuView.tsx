import { ExternalLink, Power, RefreshCw, X } from "lucide-react";
import { useCallback, useRef, useState } from "react";
import { BrandMark } from "@/components/brand-mark";
import { ThemeProvider } from "@/components/theme-provider";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Spinner } from "@/components/ui/spinner";
import { openMainWindow, quitApp } from "@/lib/tray";
import { cn } from "@/lib/utils";
import { TrayAccountItem } from "./TrayAccountItem";
import { useClaudeAccounts } from "./use-claude-accounts";
import { useTrayWindowLifecycle } from "./use-tray-window";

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

	const refreshClock = useCallback(() => setNowMs(Date.now()), []);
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
		onRefreshClock: refreshClock,
	});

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
					className="flex items-center justify-between gap-2 border-b border-border px-2.5 py-1.5"
				>
					<Button
						type="button"
						variant="ghost"
						size="sm"
						aria-label="Open Agents Manager"
						title="Open Agents Manager"
						onClick={() => void openMainWindow()}
						className="h-7 min-w-0 gap-2 px-1.5 py-1 font-semibold tracking-tight"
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
					<Alert
						variant="destructive"
						className="rounded-none border-x-0 border-t-0 bg-destructive/10 px-3 py-1.5 text-xs"
					>
						<AlertDescription className="text-xs text-destructive">
							{errorMessage}
						</AlertDescription>
					</Alert>
				) : null}

				<main ref={mainRef} className="min-h-0 flex-1 overflow-y-auto p-1.5">
					<div ref={mainContentRef}>
						{isLoading ? (
							<div className="flex items-center justify-center gap-2 py-4 text-xs text-muted-foreground">
								<Spinner className="size-3.5" aria-hidden="true" />
								Loading accounts...
							</div>
						) : accounts.length === 0 ? (
							<div className="flex items-center justify-center px-3 py-4 text-center text-xs text-muted-foreground">
								No saved Claude accounts yet.
							</div>
						) : (
							<ul aria-label="Claude accounts" className="space-y-1.5">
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

				<footer className="flex flex-col gap-0.5 border-t border-border p-1.5">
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
							className="text-2xs h-7 w-full justify-start gap-2 px-2.5 py-1.5 font-medium text-muted-foreground hover:bg-destructive/10 hover:text-destructive focus-visible:text-destructive"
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
