import { ArrowUpRight } from "lucide-react";
import type { RefObject } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import { Spinner } from "@/components/ui/spinner";
import { FavoriteTrayAccounts } from "@/features/favorite-accounts";
import type { SwitcherAccount_Serialize } from "@/lib/ipc/claude-accounts";
import { openMainWindow } from "@/lib/ipc/tray";
import { TrayClaudeAccounts } from "./TrayClaudeAccounts";
import { TrayQuotaDisplayCaption } from "./TrayQuotaDisplayCaption";
import { ProtectedTraySystemMonitorIcons } from "./TraySystemMonitorIcons";
import type { PendingAction } from "./use-claude-accounts";
import { useTrayScrollFade } from "./use-tray-scroll-fade";

interface TrayMenuBodyProps {
	isLoading: boolean;
	hasAnyFavorite: boolean;
	accounts: SwitcherAccount_Serialize[];
	favorites: string[];
	nowMs: number;
	isBusy: boolean;
	desktopRunning: boolean;
	confirmingSwitchId: string | null;
	pendingAction: PendingAction | null;
	primaryAccountKey: string | null;
	effectivePrimaryAccountKey: string | null;
	refreshKey: number;
	isMonitorExpanded: boolean;
	mainRef: RefObject<HTMLElement | null>;
	mainContentRef: RefObject<HTMLDivElement | null>;
	onSelectPrimaryAccount: (accountKey: string) => void;
	onSwitch: (accountId: string) => void;
	onConfirmSwitch: (accountId: string) => void;
	onCancelSwitch: () => void;
	onFavoritesRefreshingChange: (isRefreshing: boolean) => void;
}

/** Scrollable body of the tray popover: Claude accounts, favorite providers, caption, and sensors. */
export function TrayMenuBody({
	isLoading,
	hasAnyFavorite,
	accounts,
	favorites,
	nowMs,
	isBusy,
	desktopRunning,
	confirmingSwitchId,
	pendingAction,
	primaryAccountKey,
	effectivePrimaryAccountKey,
	refreshKey,
	isMonitorExpanded,
	mainRef,
	mainContentRef,
	onSelectPrimaryAccount,
	onSwitch,
	onConfirmSwitch,
	onCancelSwitch,
	onFavoritesRefreshingChange,
}: TrayMenuBodyProps) {
	const { t } = useTranslation();
	const hasMoreBelow = useTrayScrollFade(mainRef, mainContentRef);

	return (
		<div className="relative min-h-0 flex-1">
			<main ref={mainRef} className="h-full overflow-y-auto px-1.5 py-2">
				<div ref={mainContentRef}>
					{isLoading ? (
						<div className="flex items-center justify-center gap-2 py-4 text-xs text-muted-foreground">
							<Spinner className="size-3.5" aria-hidden="true" />
							{t("accounts.claude.tray.loading")}
						</div>
					) : !hasAnyFavorite ? (
						<div className="flex flex-col items-center gap-2 px-3 py-4 text-center">
							<p className="text-xs font-medium text-foreground">
								{t("accounts.claude.tray.noFavorites")}
							</p>
							<p className="text-xs text-muted-foreground">
								{t("accounts.claude.tray.noFavoritesHint")}
							</p>
							<Button
								type="button"
								variant="outline"
								size="sm"
								onClick={() => void openMainWindow()}
								className="gap-1.5"
							>
								{t("accounts.claude.tray.openAppCta")}
								<ArrowUpRight className="size-3.5" aria-hidden="true" />
							</Button>
						</div>
					) : (
						<>
							{accounts.length > 0 ? (
								<TrayClaudeAccounts
									accounts={accounts}
									nowMs={nowMs}
									isBusy={isBusy}
									desktopRunning={desktopRunning}
									confirmingSwitchId={confirmingSwitchId}
									primaryAccountKey={primaryAccountKey}
									effectivePrimaryAccountKey={effectivePrimaryAccountKey}
									onSelectPrimaryAccount={onSelectPrimaryAccount}
									isSwitchingAccount={(accountId) =>
										pendingAction?.kind === "switch" &&
										pendingAction.accountId === accountId
									}
									onSwitch={onSwitch}
									onConfirmSwitch={onConfirmSwitch}
									onCancelSwitch={onCancelSwitch}
								/>
							) : null}
							<FavoriteTrayAccounts
								refreshKey={refreshKey}
								nowMs={nowMs}
								primaryAccountKey={primaryAccountKey}
								effectivePrimaryAccountKey={effectivePrimaryAccountKey}
								onSelectPrimaryAccount={onSelectPrimaryAccount}
								onRefreshingChange={onFavoritesRefreshingChange}
								className={accounts.length > 0 ? "mt-2" : undefined}
							/>
							<div className="mt-2">
								<TrayQuotaDisplayCaption
									hasClaude={accounts.length > 0}
									favoriteKeys={favorites}
								/>
							</div>
						</>
					)}
					{isMonitorExpanded ? <ProtectedTraySystemMonitorIcons /> : null}
				</div>
			</main>
			{hasMoreBelow ? (
				<div
					aria-hidden="true"
					className="pointer-events-none absolute inset-x-0 bottom-0 h-6 bg-gradient-to-t from-popover to-transparent"
				/>
			) : null}
		</div>
	);
}
