import {
	ArrowRightLeft,
	Layers,
	LoaderCircle,
	type LucideIcon,
	Pin,
} from "lucide-react";
import { NestedLimitRings } from "@/features/claude-accounts";
import type { QuotaIconPlan } from "@/lib/ipc/claude-accounts";
import {
	BOTTLENECK_PLAN,
	NEAR_LIMIT_PLAN,
	NORMAL_PLAN,
	OFFLINE_PLAN,
} from "./help-plans";

function HelpExample({
	plan,
	fiveHour,
	sevenDay,
	title,
	children,
}: {
	plan: QuotaIconPlan;
	fiveHour: number | null;
	sevenDay: number | null;
	title: string;
	children: React.ReactNode;
}) {
	return (
		<li className="flex items-start gap-4 rounded-lg border border-border bg-card p-4">
			<NestedLimitRings
				plan={plan}
				fiveHour={fiveHour}
				sevenDay={sevenDay}
				className="mt-0.5 size-12 shrink-0"
			/>
			<div className="min-w-0">
				<p className="text-sm font-medium">{title}</p>
				<div className="mt-1 space-y-1 text-sm text-muted-foreground">
					{children}
				</div>
			</div>
		</li>
	);
}

function Hint({
	icon: Icon,
	title,
	children,
}: {
	icon: LucideIcon;
	title: string;
	children: React.ReactNode;
}) {
	return (
		<li className="flex items-start gap-3">
			<span className="mt-0.5 shrink-0 rounded-md bg-muted p-1.5 text-muted-foreground">
				<Icon className="size-3.5" aria-hidden="true" />
			</span>
			<p className="text-sm text-muted-foreground">
				<span className="font-medium text-foreground">{title}.</span> {children}
			</p>
		</li>
	);
}

export function HelpSetting() {
	return (
		<section aria-labelledby="help-heading">
			<h2
				id="help-heading"
				className="text-xs font-semibold uppercase tracking-wider text-muted-foreground"
			>
				Help
			</h2>

			<div className="mt-3 space-y-6">
				<div>
					<h3 className="text-sm font-semibold">Tray indicator</h3>
					<p className="mt-1 text-sm text-muted-foreground">
						The Agents Manager icon in your system tray is a double hexagon that
						shows the quota of one account at a glance — no window needed. Hover
						it for the exact percentages, click it to open the tray menu.
					</p>

					<ul className="mt-3 space-y-2">
						<li className="rounded-lg border border-border bg-card p-4">
							<div className="flex flex-wrap items-start gap-x-6 gap-y-3">
								<div className="flex items-center gap-3">
									<NestedLimitRings
										plan={NORMAL_PLAN}
										fiveHour={50}
										sevenDay={30}
										className="size-12 shrink-0"
									/>
									<p className="text-sm font-medium">Outer ring</p>
								</div>
								<p className="min-w-48 flex-1 text-sm text-muted-foreground">
									The short window (5h on Claude). The arc grows clockwise from
									the top as the window fills up. Green means there is plenty
									left.
								</p>
							</div>
						</li>
						<li className="rounded-lg border border-border bg-card p-4">
							<div className="flex flex-wrap items-start gap-x-6 gap-y-3">
								<div className="flex items-center gap-3">
									<NestedLimitRings
										plan={NORMAL_PLAN}
										fiveHour={50}
										sevenDay={30}
										className="size-12 shrink-0"
									/>
									<p className="text-sm font-medium">Inner hexagon</p>
								</div>
								<p className="min-w-48 flex-1 text-sm text-muted-foreground">
									The long window (7d on Claude). It fills upward from the
									bottom like a gauge. Gold means normal; it turns orange from
									75% used.
								</p>
							</div>
						</li>
					</ul>

					<h4 className="mt-6 text-sm font-medium">Reading the states</h4>
					<ul className="mt-3 space-y-2">
						<HelpExample
							plan={NORMAL_PLAN}
							fiveHour={50}
							sevenDay={30}
							title="Normal — 5h 50%, 7d 30% used"
						>
							<p>
								Green ring and gold fill. Both windows still have room to work.
							</p>
						</HelpExample>
						<HelpExample
							plan={NEAR_LIMIT_PLAN}
							fiveHour={85}
							sevenDay={80}
							title="Near the limit — 5h 85%, 7d 80% used"
						>
							<p>
								From 75% used, the 5h ring stops growing and drains backwards in
								red over what is left. The 7d fill turns orange from 75% and red
								from 90%.
							</p>
						</HelpExample>
						<HelpExample
							plan={BOTTLENECK_PLAN}
							fiveHour={35}
							sevenDay={92}
							title="Weekly bottleneck — 7d 92% used"
						>
							<p>
								When less than 15% of the week remains but the 5h window still
								has room, the weekly limit becomes the real ceiling. The{" "}
								<span className="font-medium text-foreground">!</span> marks
								this state: the outer ring then shows the remaining 7d budget
								instead of the 5h usage, in red.
							</p>
						</HelpExample>
						<HelpExample
							plan={OFFLINE_PLAN}
							fiveHour={null}
							sevenDay={null}
							title="Offline — no usage data"
						>
							<p>
								A dashed outer ring means the account could not be reached or
								needs sign-in. It is not a quota reading — open the tray menu to
								see what is wrong.
							</p>
						</HelpExample>
						<li className="flex items-start gap-4 rounded-lg border border-border bg-card p-4">
							<span className="mt-0.5 shrink-0 rounded-md bg-muted p-2 text-muted-foreground">
								<LoaderCircle
									className="size-6 animate-spin"
									aria-hidden="true"
								/>
							</span>
							<div className="min-w-0">
								<p className="text-sm font-medium">
									Busy — loading or switching account
								</p>
								<div className="mt-1 space-y-1 text-sm text-muted-foreground">
									<p>
										A gold arc circles the hexagon while data loads. Two
										opposite arcs (green and gold) mean an account switch is in
										progress. The hover text says what is happening.
									</p>
								</div>
							</div>
						</li>
					</ul>
				</div>

				<div>
					<h3 className="text-sm font-semibold">Which account is shown</h3>
					<p className="mt-1 text-sm text-muted-foreground">
						By default the icon follows your active account. Pin another one
						from the tray menu and the icon keeps showing it until you unpin.
						Tooltip text names the account behind each icon.
					</p>
					<ul className="mt-3 space-y-2.5">
						<Hint icon={Pin} title="Pin an account to the icon">
							Use the pin on an account card in the tray menu to keep it in the
							primary icon.
						</Hint>
						<Hint icon={Layers} title="Extra icons">
							Favorite accounts can also get their own tray icon. The layers
							button in the tray menu shows or hides them.
						</Hint>
						<Hint icon={ArrowRightLeft} title="Switch from the tray">
							Click an account in the tray menu to switch to it. The icon then
							follows the new active account, unless one is pinned.
						</Hint>
					</ul>
				</div>

				<div>
					<h3 className="text-sm font-semibold">Tray menu</h3>
					<p className="mt-1 text-sm text-muted-foreground">
						Click the icon to open the menu: favorite accounts with their quota
						bars and reset times (hover a row for the exact figure), refresh,
						open the main window and quit. The same indicator also appears in
						the sidebar next to your accounts.
					</p>
				</div>
			</div>
		</section>
	);
}
