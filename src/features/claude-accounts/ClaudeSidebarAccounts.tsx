import { Link } from "@tanstack/react-router";
import { useTranslation } from "react-i18next";
import {
	Tooltip,
	TooltipContent,
	TooltipTrigger,
} from "@/components/ui/tooltip";
import { SidebarAccountUsage } from "@/components/widgets/SidebarAccountUsage";
import { useFavoriteAccounts } from "@/lib/hooks/favorite-accounts";
import { displayQuota, useQuotaDisplay } from "@/lib/hooks/quota-display";
import {
	getCustomGaugeColors,
	useQuotaGaugeColors,
} from "@/lib/hooks/quota-gauge-colors";
import { useQuotaGaugeThresholds } from "@/lib/hooks/quota-gauge-thresholds";
import { claudeRingsLabel } from "@/lib/hooks/quota-rings-label";
import type { SwitcherAccount_Serialize } from "@/lib/ipc/claude-accounts";
import { quotaWindowTone } from "@/lib/utils/usage-tone";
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
	const thresholds = useQuotaGaugeThresholds();
	const ringsLabel = claudeRingsLabel(t, fiveHour, sevenDay, preference);

	return (
		<li>
			<Tooltip>
				<TooltipTrigger asChild>
					<Link
						to="/accounts/claude"
						aria-label={`${title}: ${t("accounts.claude.sidebar.fiveHourShort")} ${fiveHourText}, ${t("accounts.claude.sidebar.sevenDayShort")} ${sevenDayText}`}
						className="block rounded-md px-2 py-1 transition-colors hover:bg-accent group-data-[state=collapsed]/sidebar:md:px-1"
					>
						<SidebarAccountUsage
							name={title}
							detail={
								five.meaning === "remaining"
									? t("codingPlans.providerremaining", { provider: "Claude" })
									: "Claude"
							}
							status={
								hasProblem ? "problem" : account.active ? "active" : undefined
							}
							windows={[
								{
									label: t("accounts.claude.sidebar.fiveHourShort"),
									value: five.value,
									tone: quotaWindowTone("5h", fiveHour, thresholds),
								},
								{
									label: t("accounts.claude.sidebar.sevenDayShort"),
									value: seven.value,
									tone: quotaWindowTone("7d", sevenDay, thresholds),
								},
							]}
							gauge={{
								plan: account.quotaIcon,
								label: ringsLabel,
								hasProblem,
								colors: getCustomGaugeColors("claude", gaugeColors),
							}}
							compact={compact}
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
						<p className="text-destructive">
							{t(`accounts.claude.problems.${account.problem}`)}
						</p>
					) : null}
				</TooltipContent>
			</Tooltip>
		</li>
	);
}

/** Favorite Claude accounts listed in the sidebar usage panel. */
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
			className="hidden shrink-0 md:block"
		>
			<ul className={cn(compact && "flex flex-wrap gap-0.5")}>
				{accounts.map((account) => (
					<SidebarAccountRow
						key={account.uuid}
						account={account}
						compact={compact}
					/>
				))}
			</ul>
		</section>
	);
}
