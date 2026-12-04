import { Link } from "@tanstack/react-router";
import { ScrollArea } from "@/components/ui/scroll-area";
import { Separator } from "@/components/ui/separator";
import { SidebarGroupLabel } from "@/components/ui/sidebar";
import {
	Tooltip,
	TooltipContent,
	TooltipTrigger,
} from "@/components/ui/tooltip";
import type { SwitcherAccount_Serialize } from "@/lib/claude-accounts";
import { displayQuota, useQuotaDisplay } from "@/lib/quota-display";
import { cn } from "@/lib/utils";
import { CircularLimitRing, NestedLimitRings } from "./QuotaLimitRings";
import { toUsedPercent } from "./quota-usage";
import { useClaudeSwitcherState } from "./use-claude-accounts";

function SidebarAccountRow({
	account,
}: {
	account: SwitcherAccount_Serialize;
}) {
	const title = account.displayName.trim() || account.email || account.uuid;
	const fiveHour = toUsedPercent(account.usage?.session);
	const sevenDay = toUsedPercent(account.usage?.weekly);
	const preference = useQuotaDisplay();
	const five = displayQuota(fiveHour, preference, "claude");
	const seven = displayQuota(sevenDay, preference, "claude");
	const hasProblem = Boolean(account.problem);
	const fiveHourText =
		five.value === null ? "Unavailable" : `${five.value}% ${five.label}`;
	const sevenDayText =
		seven.value === null ? "Unavailable" : `${seven.value}% ${seven.label}`;

	return (
		<li>
			<Tooltip>
				<TooltipTrigger asChild>
					<Link
						to="/accounts/claude"
						aria-label={`${title}: 5h ${fiveHourText}, 7d ${sevenDayText}`}
						className="flex items-center justify-between gap-2 rounded-md px-2 py-1.5 text-xs text-foreground transition-colors hover:bg-accent group-data-[state=collapsed]/sidebar:md:justify-center group-data-[state=collapsed]/sidebar:md:px-1"
					>
						<div className="flex min-w-0 items-center gap-1.5 group-data-[state=collapsed]/sidebar:md:hidden">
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
						<div className="flex shrink-0 items-center gap-1 group-data-[state=collapsed]/sidebar:md:hidden">
							<CircularLimitRing
								used={fiveHour}
								label="5h"
								hasProblem={hasProblem}
							/>
							<CircularLimitRing
								used={sevenDay}
								label="7d"
								hasProblem={hasProblem}
							/>
						</div>
						<NestedLimitRings
							fiveHour={fiveHour}
							sevenDay={sevenDay}
							hasProblem={hasProblem}
							className="hidden group-data-[state=collapsed]/sidebar:md:inline-flex"
						/>
					</Link>
				</TooltipTrigger>
				<TooltipContent side="right" className="space-y-0.5">
					<p className="font-medium">
						{title}
						{account.active ? " (Active)" : ""}
					</p>
					<p>5h limit: {fiveHourText}</p>
					<p>7d limit: {sevenDayText}</p>
					{account.problem ? (
						<p className="text-destructive">{account.problem}</p>
					) : null}
				</TooltipContent>
			</Tooltip>
		</li>
	);
}

/** Compact bottom-sidebar widget showing Claude accounts with circular quota-usage rings. */
export function ClaudeSidebarAccounts() {
	const stateQuery = useClaudeSwitcherState();

	const accounts = stateQuery.data?.accounts ?? [];
	if (accounts.length === 0) {
		return null;
	}

	return (
		<section
			aria-label="Claude account limits"
			className="hidden shrink-0 px-2 py-2.5 md:block"
		>
			<Separator className="-mx-2 mb-2.5 data-[orientation=horizontal]:w-auto" />
			<SidebarGroupLabel className="mb-1.5 h-auto whitespace-nowrap px-2 py-0">
				Claude limits
			</SidebarGroupLabel>
			<ScrollArea className="max-h-44">
				<ul className="space-y-1">
					{accounts.map((account) => (
						<SidebarAccountRow key={account.uuid} account={account} />
					))}
				</ul>
			</ScrollArea>
		</section>
	);
}
