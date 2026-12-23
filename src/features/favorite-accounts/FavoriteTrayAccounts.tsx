import { useTranslation } from "react-i18next";
import { TrayAccountItem } from "@/components/widgets/TrayAccountItem";
import { useFavoriteAccounts } from "@/lib/hooks/favorite-accounts";
import {
	quotaMeaning,
	quotaMeaningLabel,
	useQuotaDisplay,
} from "@/lib/hooks/quota-display";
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
	className?: string;
}

function ProviderSection({
	provider,
	title,
	entries,
	isLoading,
	isError,
	nowMs,
	primaryAccountKey,
	effectivePrimaryAccountKey,
	onSelectPrimaryAccount,
}: {
	provider: FavoriteProvider;
	title: string;
	entries: TrayAccountData[];
	isLoading: boolean;
	isError: boolean;
	nowMs: number;
	primaryAccountKey?: string | null;
	effectivePrimaryAccountKey?: string | null;
	onSelectPrimaryAccount?: (accountKey: string) => void;
}) {
	const { t } = useTranslation();
	const preference = useQuotaDisplay();
	return (
		<section
			aria-label={t("codingPlans.favoriteprovideraccounts", {
				provider: title,
			})}
			className="grid gap-1.5"
		>
			<h2 className="text-2xs font-semibold uppercase tracking-wide text-muted-foreground">
				{title}
			</h2>
			<p className="text-2xs text-muted-foreground">
				{t("accounts.quota.shown", {
					meaning: quotaMeaningLabel(quotaMeaning(preference, provider)),
				})}
			</p>
			{isLoading ? (
				<p className="text-2xs text-muted-foreground">
					{t("codingPlans.loadingquotas")}
				</p>
			) : isError && entries.length === 0 ? (
				<p className="text-2xs text-muted-foreground">
					{t("codingPlans.quotaunavailable")}
				</p>
			) : (
				<ul className="grid gap-1.5">
					{isError && (
						<li role="status" className="text-2xs text-muted-foreground">
							{t("accounts.common.staleData")}
						</li>
					)}
					{entries.map((entry) => {
						const accountKey = `${provider}:${entry.id}`;
						const isPinnedPrimary = primaryAccountKey === accountKey;
						const isPrimaryTray =
							effectivePrimaryAccountKey === accountKey || isPinnedPrimary;
						return (
							<li key={accountKey}>
								<TrayAccountItem
									data={entry}
									service={provider}
									nowMs={nowMs}
									showSwitchAction={false}
									isPrimaryTray={isPrimaryTray}
									isPinnedPrimary={isPinnedPrimary}
									onSelectPrimaryTray={
										onSelectPrimaryAccount
											? () => onSelectPrimaryAccount(accountKey)
											: undefined
									}
								/>
							</li>
						);
					})}
				</ul>
			)}
		</section>
	);
}

/** Compact quota cards for favorite Codex, Platon, Meta, and OpenRouter accounts in the tray menu. */
export function FavoriteTrayAccounts({
	refreshKey = 0,
	nowMs,
	primaryAccountKey,
	effectivePrimaryAccountKey,
	onSelectPrimaryAccount,
	className,
}: FavoriteTrayAccountsProps) {
	const favorites = useFavoriteAccounts();
	const sections = useFavoriteTrayAccounts(favorites, refreshKey).filter(
		(section) => section.enabled,
	);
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
					isError={section.isError}
					nowMs={resolvedNowMs}
					primaryAccountKey={primaryAccountKey}
					effectivePrimaryAccountKey={effectivePrimaryAccountKey}
					onSelectPrimaryAccount={onSelectPrimaryAccount}
				/>
			))}
		</div>
	);
}
