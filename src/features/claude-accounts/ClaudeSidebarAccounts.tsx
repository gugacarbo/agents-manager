import { Link } from "@tanstack/react-router";
import { useTranslation } from "react-i18next";
import { SidebarGroupLabel } from "@/components/ui/sidebar";
import {
	Tooltip,
	TooltipContent,
	TooltipTrigger,
} from "@/components/ui/tooltip";
import { QuotaHexGauge } from "@/components/widgets/QuotaHexGauge";
import { useFavoriteAccounts } from "@/lib/hooks/favorite-accounts";
import { displayQuota, useQuotaDisplay } from "@/lib/hooks/quota-display";
import {
	getCustomGaugeColors,
	useQuotaGaugeColors,
} from "@/lib/hooks/quota-gauge-colors";
import { claudeRingsLabel } from "@/lib/hooks/quota-rings-label";
import type { SwitcherAccount_Serialize } from "@/lib/ipc/claude-accounts";
import { cn } from "@/lib/utils/utils";
import { toUsedPercent } from "./quota-usage";
import { useClaudeSwitcherState } from "./use-claude-accounts";

function SidebarAccountRow({
	account,
	compact,
}: {
	account: SwitcherAccount_Serialize;
	compact: boolean;
}) {
	const { t } = useTranslation();
	const title = account.displayName.trim() || account.email || account.uuid;
	const fiveHour = toUsedPercent(account.usage?.session);
	const sevenDay = toUsedPercent(account.usage?.weekly);
	const preference = useQuotaDisplay();
	const five = displayQuota(fiveHour, preference, "claude");
	const seven = displayQuota(sevenDay, preference, "claude");
	const hasProblem = Boolean(account.problem);
	const fiveHourText =
		five.value === null
			? t("accounts.common.unavailable")
			: `${five.value}% ${five.label}`;
	const sevenDayText =
		seven.value === null
			? t("accounts.common.unavailable")
			: `${seven.value}% ${seven.label}`;
	const gaugeColors = useQuotaGaugeColors();
	const ringsLabel = claudeRingsLabel(t, fiveHour, sevenDay, preference);

	return (
		<li>
			<Tooltip>
				<TooltipTrigger asChild>
					<Link
						to="/accounts/claude"
						aria-label={`${title}: ${t("accounts.claude.sidebar.fiveHourShort")} ${fiveHourText}, ${t("accounts.claude.sidebar.sevenDayShort")} ${sevenDayText}`}
						className={cn(
							"flex items-center justify-between gap-2 rounded-md px-2 py-1 text-xs text-foreground transition-colors hover:bg-accent group-data-[state=collapsed]/sidebar:md:justify-center group-data-[state=collapsed]/sidebar:md:px-1",
							compact && "justify-center p-0.5",
						)}
					>
						<div
							className={cn(
								"flex min-w-0 items-center gap-1.5 group-data-[state=collapsed]/sidebar:md:hidden",
								compact && "hidden",
							)}
						>
							<span
								aria-hidden="true"
								className={cn(
									"size-1.5 shrink-0 rounded-full",
									hasProblem
										? "bg-destructive"
										: account.active
											? "bg-success-foreground"
											: "bg-muted-foreground/40",
								)}
							/>
							<span className="min-w-0 truncate font-medium">{title}</span>
						</div>
						<QuotaHexGauge
							className={compact ? "size-4.5" : undefined}
							plan={account.quotaIcon}
							label={ringsLabel}
							hasProblem={hasProblem}
							colors={getCustomGaugeColors("claude", gaugeColors)}
						/>
					</Link>
				</TooltipTrigger>
				<TooltipContent side="right" className="space-y-0.5">
					<p className="font-medium">
						{title}
						{account.active ? ` ${t("accounts.common.activeSuffix")}` : ""}
					</p>
					<p>
						{t("accounts.claude.sidebar.fiveHourLimit", {
							value: fiveHourText,
						})}
					</p>
					<p>
						{t("accounts.claude.sidebar.sevenDayLimit", {
							value: sevenDayText,
						})}
					</p>
					{account.problem ? (
						<p className="text-destructive">{account.problem}</p>
					) : null}
				</TooltipContent>
			</Tooltip>
		</li>
	);
}

/** Compact bottom-sidebar widget showing Claude accounts with circular quota-usage rings. */
export function ClaudeSidebarAccounts({
	compact = false,
}: {
	compact?: boolean;
}) {
	const { t } = useTranslation();
	const stateQuery = useClaudeSwitcherState();
	const favorites = useFavoriteAccounts();

	const accounts = (stateQuery.data?.accounts ?? []).filter((account) =>
		favorites.includes(`claude:${account.uuid}`),
	);
	if (accounts.length === 0) {
		return null;
	}

	return (
		<section
			aria-label={t("accounts.claude.sidebar.limitsLabel")}
			className={cn(
				"hidden shrink-0 px-2 py-1 md:block",
				compact && "px-1 py-0",
			)}
		>
			<SidebarGroupLabel
				className={cn(
					"mb-0.5 h-auto whitespace-nowrap px-2 py-0",
					compact && "sr-only",
				)}
			>
				{t("accounts.claude.sidebar.limits")}
			</SidebarGroupLabel>
			<div className="max-h-44 overflow-y-auto">
				<ul className={cn(compact && "flex flex-wrap gap-0.5")}>
					{accounts.map((account) => (
						<SidebarAccountRow
							key={account.uuid}
							account={account}
							compact={compact}
						/>
					))}
				</ul>
			</div>
		</section>
	);
}
