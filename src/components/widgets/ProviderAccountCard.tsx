import { AlertCircle } from "lucide-react";
import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { AccountQuotaHeader } from "@/components/patterns/AccountQuotaLayout";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardTitle } from "@/components/ui/card";
import type { QuotaDisplay } from "@/lib/hooks/quota-display";
import { cn } from "@/lib/utils/utils";
import { AccountPlanBadge } from "./AccountPlanBadge";
import { FavoriteAccountButton } from "./FavoriteAccountButton";

/**
 * Single account card for Coding plans, based on the Claude card: plan badge,
 * title/favorite/subtitle identity, quota rows in the middle column, actions
 * on the right, and an optional footer (error/last checked/provider details).
 */
export interface ProviderAccountData {
	/** Favorite key, e.g. `claude:<uuid>`; omit to hide the star button. */
	favoriteId?: string;
	/** Account title (also the card's accessible name). */
	title: string;
	/** Secondary line under the title (email); rendered only when different from the title. */
	subtitle?: string | null;
	/** Plan badge text; `null` keeps the generic "Account" badge. */
	plan: string | null | undefined;
	/** Plan badge status dot/label; omit when not applicable. Already translated. */
	planStatus?: string;
	/**
	 * Locale-independent dot tone for `planStatus`, derived by the producer from
	 * its status enum (e.g. `"ready"`). Must accompany a translated `planStatus`
	 * so the dot never falls back to comparing against the English label.
	 */
	planStatusReady?: boolean;
	/** Active account marker (Claude badge dot). */
	active?: boolean;
	stale?: boolean;
	/** Extra identity badges (e.g. Platon "Blocked"/"Exhausted"). */
	badges?: ReactNode;
	/** Quota area: rows, empty state, or custom detail content. */
	quotas: ReactNode;
	/** Error alert rendered in the footer; defaults to "Account needs attention". */
	error?: string | null;
	errorTitle?: string;
	/** "Last checked" timestamp line (hidden when null/omitted). */
	lastCheckedAt?: string | null;
	/** Extra footer content (e.g. Platon rate limits, Claude switch dialog). */
	footer?: ReactNode;
}

export interface ProviderAccountAction {
	id: string;
	label: string;
	ariaLabel: string;
	icon?: ReactNode;
	pendingIcon?: ReactNode;
	isPending?: boolean;
	disabled?: boolean;
	onClick: () => void;
}

export function ProviderAccountCard({
	data,
	actions,
	aligned = false,
	service,
	preference,
}: {
	data: ProviderAccountData;
	actions: ProviderAccountAction[];
	aligned?: boolean;
	/** Provider used for quota meaning labels (`displayQuota` service defaults). */
	service: "claude" | "codex" | "platon" | "meta" | "openrouter";
	preference?: QuotaDisplay;
}) {
	const { t } = useTranslation();
	const { title, subtitle, planStatus, quotas, error, lastCheckedAt, footer } =
		data;
	const showSubtitle =
		subtitle != null && subtitle.trim().length > 0 && subtitle !== title;
	const errorTitle = data.errorTitle ?? t("widgets.accountneedsattention");
	const showFooter =
		footer !== undefined ||
		error != null ||
		(lastCheckedAt != null && aligned === false);
	void service;
	void preference;

	return (
		<Card aria-label={title}>
			<AccountQuotaHeader
				aligned={aligned}
				quotas={quotas}
				identity={
					<>
						<div className="flex flex-wrap items-center gap-2">
							<AccountPlanBadge
								plan={data.plan}
								active={data.active}
								status={planStatus}
								statusReady={data.planStatusReady}
							/>
							<CardTitle className="wrap-anywhere text-sm">{title}</CardTitle>
							{data.favoriteId !== undefined && (
								<FavoriteAccountButton id={data.favoriteId} name={title} />
							)}
							{data.badges}
							{data.stale && (
								<Badge variant="muted">{t("widgets.outofdate")}</Badge>
							)}
						</div>
						{showSubtitle ? (
							<p className="wrap-anywhere text-xs text-muted-foreground">
								{subtitle}
							</p>
						) : null}
					</>
				}
				actions={actions.map((action) => (
					<Button
						key={action.id}
						type="button"
						size="sm"
						variant="outline"
						aria-label={action.ariaLabel}
						disabled={action.disabled}
						onClick={action.onClick}
					>
						{action.isPending && action.pendingIcon
							? action.pendingIcon
							: action.icon}
						<span>{action.label}</span>
					</Button>
				))}
			/>
			{showFooter && (
				<CardContent
					className={cn(
						"space-y-2 px-3.5 pb-3.5",
						error == null && footer === undefined && "pt-0",
					)}
				>
					{error != null && (
						<Alert variant="destructive">
							<AlertCircle className="size-4" aria-hidden="true" />
							<AlertTitle>{errorTitle}</AlertTitle>
							<AlertDescription>{error}</AlertDescription>
						</Alert>
					)}
					{footer}
					{lastCheckedAt != null && aligned === false && (
						<p className="text-xs text-muted-foreground">
							{t("patterns.lastchecked", { value: lastCheckedAt })}
						</p>
					)}
				</CardContent>
			)}
		</Card>
	);
}
