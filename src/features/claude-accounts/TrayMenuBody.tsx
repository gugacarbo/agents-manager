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

interface TrayMenuBodyProps {
	isLoading: boolean;
	hasAnyFavorite: boolean;
	accounts: SwitcherAccount_Serialize[];
	favorites: string[];
	nowMs: number;
	isBusy: boolean;
	primaryAccountKey: string | null;
	effectivePrimaryAccountKey: string | null;
	refreshKey: number;
	isMonitorExpanded: boolean;
	/** Whether the scrollable region still has content below the fold. */
	hasMoreBelow: boolean;
	mainRef: RefObject<HTMLElement | null>;
	mainContentRef: RefObject<HTMLDivElement | null>;
	onSelectPrimaryAccount: (accountKey: string) => void;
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
	primaryAccountKey,
	effectivePrimaryAccountKey,
	refreshKey,
	isMonitorExpanded,
	hasMoreBelow,
	mainRef,
	mainContentRef,
	onSelectPrimaryAccount,
	onFavoritesRefreshingChange,
}: TrayMenuBodyProps) {
	const { t } = useTranslation();

	return (
		<div className="relative flex min-h-0 flex-1 flex-col">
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
									primaryAccountKey={primaryAccountKey}
									effectivePrimaryAccountKey={effectivePrimaryAccountKey}
									onSelectPrimaryAccount={onSelectPrimaryAccount}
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
							<TrayQuotaDisplayCaption
								hasClaude={accounts.length > 0}
								favoriteKeys={favorites}
							/>
						</>
					)}
					{isMonitorExpanded ? <ProtectedTraySystemMonitorIcons /> : null}
				</div>
			</main>
			{hasMoreBelow ? (
				<div
					aria-hidden="true"
					className="pointer-events-none absolute inset-x-0 bottom-0 h-4 bg-gradient-to-t from-popover/80 to-transparent"
				/>
			) : null}
		</div>
	);
}
