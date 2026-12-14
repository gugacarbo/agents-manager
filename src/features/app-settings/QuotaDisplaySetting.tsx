import { useQueryClient } from "@tanstack/react-query";
import { Minus, Plus, Timer } from "lucide-react";
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { toast } from "sonner";
import {
	InputGroup,
	InputGroupAddon,
	InputGroupButton,
	InputGroupInput,
	InputGroupText,
} from "@/components/ui/input-group";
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
	type QuotaRefreshIntervalMinutes,
	setQuotaRefreshInterval,
	useQuotaRefreshInterval,
} from "@/lib/hooks/quota-refresh";
import { i18n } from "@/lib/i18n";
import { appPreferencesQueryKey } from "@/lib/ipc/preferences";
import { QuotaGaugePreview } from "./QuotaGaugePreview";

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
	const queryClient = useQueryClient();
	const quotaDisplay = useQuotaDisplay();

	/** Persists the interval; cache updates on success, toast + rollback (inside the hook) on failure. */
	function saveRefreshInterval(next: QuotaRefreshIntervalMinutes) {
		void setQuotaRefreshInterval(next, (saved) => {
			queryClient.setQueryData(appPreferencesQueryKey, saved);
		}).catch(() => {
			toast.error(i18n.t("settings.couldnotsavequotarefreshinterval"));
		});
	}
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
		saveRefreshInterval(Number(raw));
	}

	function stepInterval(delta: number) {
		const current = isValidIntervalInput(minutesInput)
			? Number(minutesInput)
			: 3;
		const next = Math.min(
			QUOTA_REFRESH_MAX_MINUTES,
			Math.max(QUOTA_REFRESH_MIN_MINUTES, current + delta),
		);
		setIntervalTouched(true);
		setMinutesInput(String(next));
		setIntervalError(null);
		saveRefreshInterval(next);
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
			<div className="rounded-lg border border-border bg-card px-4 py-3">
				<div className="flex items-center justify-between gap-3">
					<div className="flex min-w-0 items-center gap-2.5">
						<Timer
							className="size-4 shrink-0 text-muted-foreground"
							aria-hidden="true"
						/>
						<div className="min-w-0">
							<p className="text-sm font-medium">
								{t("settings.automaticquotaupdates")}
							</p>
							<p className="truncate text-sm text-muted-foreground">
								{t("settings.quotarefreshintervaldescription")}
							</p>
						</div>
					</div>
					<div className="flex shrink-0 items-center gap-2.5">
						{pollingEnabled ? (
							<InputGroup className="w-44">
								<InputGroupAddon>
									<InputGroupButton
										size="icon-xs"
										aria-label={t("settings.decreasequotarefreshinterval")}
										disabled={
											!isValidIntervalInput(minutesInput) ||
											Number(minutesInput) <= QUOTA_REFRESH_MIN_MINUTES
										}
										onClick={() => stepInterval(-1)}
									>
										<Minus aria-hidden="true" />
									</InputGroupButton>
								</InputGroupAddon>
								<InputGroupInput
									type="text"
									inputMode="numeric"
									pattern="[0-9]*"
									aria-label={t("settings.quotarefreshintervalminutes")}
									aria-invalid={intervalError !== null}
									aria-describedby={
										intervalError ? "quota-refresh-interval-error" : undefined
									}
									className="text-center tabular-nums"
									value={minutesInput}
									onChange={(event) => {
										setIntervalTouched(true);
										setMinutesInput(event.target.value);
										setIntervalError(null);
									}}
									onBlur={(event) => {
										if (intervalTouched) saveInterval(event.target.value);
									}}
									onKeyDown={(event) => {
										if (event.key === "ArrowUp") {
											event.preventDefault();
											stepInterval(1);
										} else if (event.key === "ArrowDown") {
											event.preventDefault();
											stepInterval(-1);
										}
									}}
								/>
								<InputGroupAddon align="inline-end">
									<InputGroupButton
										size="icon-xs"
										aria-label={t("settings.increasequotarefreshinterval")}
										disabled={
											!isValidIntervalInput(minutesInput) ||
											Number(minutesInput) >= QUOTA_REFRESH_MAX_MINUTES
										}
										onClick={() => stepInterval(1)}
									>
										<Plus aria-hidden="true" />
									</InputGroupButton>
									<InputGroupText>{t("settings.minutes")}</InputGroupText>
								</InputGroupAddon>
							</InputGroup>
						) : null}
						<Switch
							aria-label={t("settings.automaticquotaupdates")}
							checked={pollingEnabled}
							onCheckedChange={(checked) => {
								saveRefreshInterval(
									checked
										? isValidIntervalInput(minutesInput)
											? Number(minutesInput)
											: 3
										: null,
								);
							}}
						/>
					</div>
				</div>
				{intervalError ? (
					<p
						id="quota-refresh-interval-error"
						role="alert"
						className="mt-2 text-right text-sm text-destructive"
					>
						{intervalError}
					</p>
				) : null}
			</div>
			<QuotaGaugePreview className="rounded-lg border border-border bg-card p-4" />
		</section>
	);
}
