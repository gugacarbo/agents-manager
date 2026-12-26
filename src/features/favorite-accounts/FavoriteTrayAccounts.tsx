import { RefreshCw, TriangleAlert } from "lucide-react";
import { memo, useCallback, useEffect } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import { Spinner } from "@/components/ui/spinner";
import { TrayAccountItem } from "@/components/widgets/TrayAccountItem";
import { useFavoriteAccounts } from "@/lib/hooks/favorite-accounts";
import { formatResetClock } from "@/lib/utils/quota-reset";
import { cn } from "@/lib/utils/utils";
import type {
	FavoriteProvider,
	TrayAccountData,
} from "./favorite-tray-accounts-utils";
import { useFavoriteTrayAccounts } from "./use-favorite-tray-accounts";

interface FavoriteTrayAccountsProps {
	/** Increment this value from the tray refresh action to refresh all providers. */
	refreshKey?: number;
	/** Current time used for compact reset labels; defaults to mount time. */
	nowMs?: number;
	/** Explicitly pinned primary tray account key, if any. */
	primaryAccountKey?: string | null;
	/** Effective account key currently displayed in the primary tray icon. */
	effectivePrimaryAccountKey?: string | null;
	/** Called when the user pins/unpins an account for the primary tray icon. */
	onSelectPrimaryAccount?: (accountKey: string) => void;
	/** Reports whether any favorite provider is loading, so the header can reflect it. */
	onRefreshingChange?: (isRefreshing: boolean) => void;
	className?: string;
}

function ProviderSection({
	provider,
	title,
	entries,
	isLoading,
	isFetching,
	isError,
	updatedAt,
	nowMs,
	primaryAccountKey,
	effectivePrimaryAccountKey,
	onSelectPrimaryAccount,
	onRetry,
}: {
	provider: FavoriteProvider;
	title: string;
	entries: TrayAccountData[];
	isLoading: boolean;
	isFetching: boolean;
	isError: boolean;
	updatedAt: string | null;
	nowMs: number;
	primaryAccountKey?: string | null;
	effectivePrimaryAccountKey?: string | null;
	onSelectPrimaryAccount?: (accountKey: string) => void;
	onRetry: () => void;
}) {
	const { t } = useTranslation();
	const busy = isLoading || isFetching;
	const updatedClock = formatResetClock(updatedAt, false);
	return (
		<section
			aria-label={t("codingPlans.favoriteprovideraccounts", {
				provider: title,
			})}
			aria-busy={busy}
			className="grid gap-1.5"
		>
			<div className="flex items-center justify-between gap-2 px-2.5">
				<h2 className="text-xs font-semibold tracking-wide text-muted-foreground uppercase">
					{title}
				</h2>
				<div className="flex items-center gap-1.5">
					{updatedClock && (
						<span className="text-xs text-muted-foreground">
							{t("accounts.quota.updatedAt", { time: updatedClock })}
						</span>
					)}
					{isFetching && !isLoading && (
						<RefreshCw
							className="size-3 shrink-0 animate-spin text-muted-foreground"
							aria-hidden="true"
						/>
					)}
				</div>
			</div>
			{isLoading ? (
				<p className="flex items-center gap-1.5 px-1 text-xs text-muted-foreground">
					<Spinner className="size-3.5" aria-hidden="true" />
					{t("codingPlans.loadingquotas")}
				</p>
			) : isError && entries.length === 0 ? (
				<div
					role="alert"
					className="flex items-center gap-2 px-1 text-xs text-muted-foreground"
				>
					<TriangleAlert
						className="size-3.5 shrink-0 text-destructive"
						aria-hidden="true"
					/>
					<span className="min-w-0 flex-1">
						{t("codingPlans.quotaunavailable")}
					</span>
					<Button
						type="button"
						variant="outline"
						size="sm"
						onClick={onRetry}
						className="gap-1.5 px-2"
					>
						<RefreshCw className="size-3.5" aria-hidden="true" />
						{t("accounts.common.retry")}
					</Button>
				</div>
			) : (
				<ul className="grid gap-1.5">
					{isError && (
						<li
							role="status"
							className="flex items-center gap-2 px-1 text-xs text-muted-foreground"
						>
							<TriangleAlert
								className="size-3.5 shrink-0 text-destructive"
								aria-hidden="true"
							/>
							<span className="min-w-0 flex-1">
								{t("accounts.common.staleData")}
							</span>
							<Button
								type="button"
								variant="outline"
								size="sm"
								onClick={onRetry}
								className="gap-1.5 px-2"
							>
								<RefreshCw className="size-3.5" aria-hidden="true" />
								{t("accounts.common.retry")}
							</Button>
						</li>
					)}
					{entries.map((entry) => {
						const accountKey = `${provider}:${entry.id}`;
						return (
							<FavoriteTrayAccountRow
								key={accountKey}
								entry={entry}
								provider={provider}
								nowMs={nowMs}
								isPrimaryTray={
									effectivePrimaryAccountKey === accountKey ||
									primaryAccountKey === accountKey
								}
								isPinnedPrimary={primaryAccountKey === accountKey}
								onSelectPrimaryAccount={onSelectPrimaryAccount}
							/>
						);
					})}
				</ul>
			)}
		</section>
	);
}

const MemoTrayAccountItem = memo(TrayAccountItem);

/** One favorite account row; stable props keep unchanged cards from re-rendering. */
function FavoriteTrayAccountRow({
	entry,
	provider,
	nowMs,
	isPrimaryTray,
	isPinnedPrimary,
	onSelectPrimaryAccount,
}: {
	entry: TrayAccountData;
	provider: FavoriteProvider;
	nowMs: number;
	isPrimaryTray: boolean;
	isPinnedPrimary: boolean;
	onSelectPrimaryAccount?: (accountKey: string) => void;
}) {
	const accountKey = `${provider}:${entry.id}`;
	const handleSelectPrimary = useCallback(() => {
		onSelectPrimaryAccount?.(accountKey);
	}, [onSelectPrimaryAccount, accountKey]);
	return (
		<li>
			<MemoTrayAccountItem
				data={entry}
				service={provider}
				nowMs={nowMs}
				isPrimaryTray={isPrimaryTray}
				isPinnedPrimary={isPinnedPrimary}
				onSelectPrimaryTray={
					onSelectPrimaryAccount ? handleSelectPrimary : undefined
				}
			/>
		</li>
	);
}

/** Compact quota cards for favorite Codex, Platon, Meta, and OpenRouter accounts in the tray menu. */
export function FavoriteTrayAccounts({
	refreshKey = 0,
	nowMs,
	primaryAccountKey,
	effectivePrimaryAccountKey,
	onSelectPrimaryAccount,
	onRefreshingChange,
	className,
}: FavoriteTrayAccountsProps) {
	const favorites = useFavoriteAccounts();
	const sections = useFavoriteTrayAccounts(favorites, refreshKey).filter(
		(section) => section.enabled,
	);
	const isRefreshing = sections.some((section) => section.isFetching);
	useEffect(() => {
		onRefreshingChange?.(isRefreshing);
	}, [isRefreshing, onRefreshingChange]);
	if (sections.length === 0) return null;
	const resolvedNowMs = nowMs ?? Date.now();
	return (
		<div className={cn("grid gap-3", className)}>
			{sections.map((section) => (
				<ProviderSection
					key={section.provider}
					provider={section.provider}
					title={section.title}
					entries={section.entries}
					isLoading={section.isLoading}
					isFetching={section.isFetching}
					isError={section.isError}
					updatedAt={section.updatedAt}
					nowMs={resolvedNowMs}
					primaryAccountKey={primaryAccountKey}
					effectivePrimaryAccountKey={effectivePrimaryAccountKey}
					onSelectPrimaryAccount={onSelectPrimaryAccount}
					onRetry={section.retry}
				/>
			))}
		</div>
	);
}
