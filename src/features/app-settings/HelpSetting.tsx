import {
	ArrowRightLeft,
	Layers,
	LoaderCircle,
	type LucideIcon,
	Pin,
} from "lucide-react";
import { useTranslation } from "react-i18next";

import { QuotaHexGauge } from "@/components/widgets/QuotaHexGauge";
import { useQuotaDisplay } from "@/lib/hooks/quota-display";
import {
	getCustomGaugeColors,
	useQuotaGaugeColors,
} from "@/lib/hooks/quota-gauge-colors";
import { claudeRingsLabel } from "@/lib/hooks/quota-rings-label";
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
	const { t } = useTranslation();
	const preference = useQuotaDisplay();
	const gaugeColors = useQuotaGaugeColors();
	return (
		<li className="flex items-start gap-4 rounded-lg border border-border bg-card p-4">
			<QuotaHexGauge
				plan={plan}
				label={claudeRingsLabel(t, fiveHour, sevenDay, preference)}
				className="mt-0.5 size-12 shrink-0"
				colors={getCustomGaugeColors("claude", gaugeColors)}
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
	const { t } = useTranslation();
	const preference = useQuotaDisplay();
	const gaugeColors = useQuotaGaugeColors();
	return (
		<section aria-labelledby="help-heading">
			<h2
				id="help-heading"
				className="text-xs font-semibold uppercase tracking-wider text-muted-foreground"
			>
				{t("settings.help.heading")}
			</h2>

			<div className="mt-3 space-y-6">
				<div>
					<h3 className="text-sm font-semibold">
						{t("settings.trayindicator")}
					</h3>
					<p className="mt-1 text-sm text-muted-foreground">
						{t("settings.theagentsmanagericonin")}
					</p>

					<ul className="mt-3 space-y-2">
						<li className="rounded-lg border border-border bg-card p-4">
							<div className="flex flex-wrap items-start gap-x-6 gap-y-3">
								<div className="flex items-center gap-3">
									<QuotaHexGauge
										plan={NORMAL_PLAN}
										label={claudeRingsLabel(t, 50, 30, preference)}
										colors={getCustomGaugeColors("claude", gaugeColors)}
										className="size-12 shrink-0"
									/>
									<p className="text-sm font-medium">
										{t("settings.outerring")}
									</p>
								</div>
								<p className="min-w-48 flex-1 text-sm text-muted-foreground">
									{t("settings.theshortwindow5hon")}
								</p>
							</div>
						</li>
						<li className="rounded-lg border border-border bg-card p-4">
							<div className="flex flex-wrap items-start gap-x-6 gap-y-3">
								<div className="flex items-center gap-3">
									<QuotaHexGauge
										plan={NORMAL_PLAN}
										label={claudeRingsLabel(t, 50, 30, preference)}
										colors={getCustomGaugeColors("claude", gaugeColors)}
										className="size-12 shrink-0"
									/>
									<p className="text-sm font-medium">
										{t("settings.innerhexagon")}
									</p>
								</div>
								<p className="min-w-48 flex-1 text-sm text-muted-foreground">
									{t("settings.thelongwindow7don")}
								</p>
							</div>
						</li>
					</ul>

					<h4 className="mt-6 text-sm font-medium">
						{t("settings.readingthestates")}
					</h4>
					<ul className="mt-3 space-y-2">
						<HelpExample
							plan={NORMAL_PLAN}
							fiveHour={50}
							sevenDay={30}
							title={t("settings.normal5h507d30")}
						>
							<p>{t("settings.greenringandgoldfill")}</p>
						</HelpExample>
						<HelpExample
							plan={NEAR_LIMIT_PLAN}
							fiveHour={85}
							sevenDay={80}
							title={t("settings.nearthelimit5h85")}
						>
							<p>{t("settings.from75usedthe5h")}</p>
						</HelpExample>
						<HelpExample
							plan={BOTTLENECK_PLAN}
							fiveHour={35}
							sevenDay={92}
							title={t("settings.weeklybottleneck7d92used")}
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
							title={t("settings.offlinenousagedata")}
						>
							<p>{t("settings.adashedouterringmeans")}</p>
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
									{t("settings.busyloadingorswitchingaccount")}
								</p>
								<div className="mt-1 space-y-1 text-sm text-muted-foreground">
									<p>{t("settings.agoldarccirclesthe")}</p>
								</div>
							</div>
						</li>
					</ul>
				</div>

				<div>
					<h3 className="text-sm font-semibold">
						{t("settings.whichaccountisshown")}
					</h3>
					<p className="mt-1 text-sm text-muted-foreground">
						{t("settings.bydefaulttheiconfollows")}
					</p>
					<ul className="mt-3 space-y-2.5">
						<Hint icon={Pin} title={t("settings.pinanaccounttothe")}>
							{t("settings.usethepinonan")}
						</Hint>
						<Hint icon={Layers} title={t("settings.extraicons")}>
							{t("settings.favoriteaccountscanalsoget")}
						</Hint>
						<Hint icon={ArrowRightLeft} title={t("settings.switchfromthetray")}>
							{t("settings.clickanaccountinthe")}
						</Hint>
					</ul>
				</div>

				<div>
					<h3 className="text-sm font-semibold">{t("settings.traymenu")}</h3>
					<p className="mt-1 text-sm text-muted-foreground">
						{t("settings.clicktheicontoopen")}
					</p>
				</div>
			</div>
		</section>
	);
}
