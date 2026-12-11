import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { toast } from "sonner";
import { Input } from "@/components/ui/input";
import {
	Select,
	SelectContent,
	SelectItem,
	SelectTrigger,
	SelectValue,
} from "@/components/ui/select";
import { Switch } from "@/components/ui/switch";
import {
	type QuotaDisplay,
	setQuotaDisplay,
	useQuotaDisplay,
} from "@/lib/hooks/quota-display";
import {
	QUOTA_REFRESH_MAX_MINUTES,
	QUOTA_REFRESH_MIN_MINUTES,
	setQuotaRefreshInterval,
	useQuotaRefreshInterval,
} from "@/lib/hooks/quota-refresh";
import { i18n } from "@/lib/i18n";

function isValidIntervalInput(value: string): boolean {
	const minutes = Number(value);
	return (
		value.trim() !== "" &&
		Number.isInteger(minutes) &&
		minutes >= QUOTA_REFRESH_MIN_MINUTES &&
		minutes <= QUOTA_REFRESH_MAX_MINUTES
	);
}

export function QuotaDisplaySetting() {
	const { t } = useTranslation();
	const quotaDisplay = useQuotaDisplay();
	const refreshInterval = useQuotaRefreshInterval();
	const pollingEnabled = refreshInterval !== null;
	const [minutesInput, setMinutesInput] = useState(() =>
		String(refreshInterval ?? 3),
	);
	const [intervalTouched, setIntervalTouched] = useState(false);
	const [intervalError, setIntervalError] = useState<string | null>(null);

	useEffect(() => {
		setMinutesInput(String(refreshInterval ?? 3));
		setIntervalError(null);
	}, [refreshInterval]);

	function saveInterval(raw: string) {
		if (!isValidIntervalInput(raw)) {
			setIntervalError(t("settings.quotarefreshintervalinvalid"));
			return;
		}
		setIntervalError(null);
		try {
			setQuotaRefreshInterval(Number(raw));
		} catch {
			toast.error(i18n.t("settings.couldnotsavequotarefreshinterval"));
		}
	}
	return (
		<section aria-labelledby="quota-heading" className="space-y-3">
			<h2
				id="quota-heading"
				className="text-xs font-semibold uppercase tracking-wider text-muted-foreground"
			>
				{t("settings.quota.heading")}
			</h2>
			<div className="flex items-center justify-between gap-4 rounded-lg border border-border bg-card p-4">
				<div>
					<p className="text-sm font-medium">{t("settings.showquotaas")}</p>
					<p className="mt-1 text-sm text-muted-foreground">
						{t("settings.choosehowusageisdisplayed")}
					</p>
				</div>
				<Select
					value={quotaDisplay}
					onValueChange={(value) => {
						try {
							setQuotaDisplay(value as QuotaDisplay);
						} catch {
							toast.error(i18n.t("settings.couldnotsavequotadisplay"));
						}
					}}
				>
					<SelectTrigger
						aria-label={t("settings.showquotaas")}
						className="w-40"
					>
						<SelectValue />
					</SelectTrigger>
					<SelectContent>
						<SelectItem value="service">
							{t("settings.servicedefault")}
						</SelectItem>
						<SelectItem value="used">{t("settings.used")}</SelectItem>
						<SelectItem value="remaining">{t("settings.remaining")}</SelectItem>
					</SelectContent>
				</Select>
			</div>
			<div className="space-y-3 rounded-lg border border-border bg-card p-4">
				<div className="flex items-center justify-between gap-4">
					<div>
						<p className="text-sm font-medium">
							{t("settings.automaticquotaupdates")}
						</p>
						<p className="mt-1 text-sm text-muted-foreground">
							{t("settings.quotarefreshintervaldescription")}
						</p>
					</div>
					<Switch
						aria-label={t("settings.automaticquotaupdates")}
						checked={pollingEnabled}
						onCheckedChange={(checked) => {
							try {
								setQuotaRefreshInterval(
									checked
										? isValidIntervalInput(minutesInput)
											? Number(minutesInput)
											: 3
										: null,
								);
							} catch {
								toast.error(
									i18n.t("settings.couldnotsavequotarefreshinterval"),
								);
							}
						}}
					/>
				</div>
				{pollingEnabled ? (
					<div>
						<div className="flex items-center gap-2">
							<Input
								type="number"
								inputMode="numeric"
								min={QUOTA_REFRESH_MIN_MINUTES}
								max={QUOTA_REFRESH_MAX_MINUTES}
								step={1}
								aria-label={t("settings.quotarefreshintervalminutes")}
								aria-invalid={intervalError !== null}
								aria-describedby={
									intervalError
										? "quota-refresh-interval-error"
										: "quota-refresh-interval-help"
								}
								className="w-24"
								value={minutesInput}
								disabled={!pollingEnabled}
								onChange={(event) => {
									setIntervalTouched(true);
									setMinutesInput(event.target.value);
									setIntervalError(null);
								}}
								onBlur={(event) => {
									if (intervalTouched) saveInterval(event.target.value);
								}}
							/>
							<span className="text-sm text-muted-foreground">
								{t("settings.minutes")}
							</span>
						</div>
						{intervalError ? (
							<p
								id="quota-refresh-interval-error"
								role="alert"
								className="mt-2 text-sm text-destructive"
							>
								{intervalError}
							</p>
						) : (
							<p
								id="quota-refresh-interval-help"
								className="mt-2 text-sm text-muted-foreground"
							>
								{t("settings.quotarefreshintervalrangehelp")}
							</p>
						)}
					</div>
				) : null}
			</div>
		</section>
	);
}
