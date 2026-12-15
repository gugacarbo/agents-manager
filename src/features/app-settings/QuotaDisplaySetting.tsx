import { useMutation, useQueryClient } from "@tanstack/react-query";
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
import {
	type AppPreferences,
	appPreferencesQueryKey,
} from "@/lib/ipc/preferences";
import { QuotaGaugePreview } from "./QuotaGaugePreview";

const [MIN, MAX] = [QUOTA_REFRESH_MIN_MINUTES, QUOTA_REFRESH_MAX_MINUTES];

const isValidIntervalInput = (raw: string) => {
	const n = Number(raw);
	return raw.trim() !== "" && Number.isInteger(n) && n >= MIN && n <= MAX;
};

export function QuotaDisplaySetting() {
	const { t } = useTranslation();
	const queryClient = useQueryClient();
	const quotaDisplay = useQuotaDisplay();
	const prefsKey = appPreferencesQueryKey;

	/** Persists the interval with optimistic AppPreferences cache update + rollback on failure. */
	const refreshIntervalMutation = useMutation({
		mutationFn: async (next: QuotaRefreshIntervalMinutes) => {
			let saved: AppPreferences | undefined;
			await setQuotaRefreshInterval(next, (prefs) => {
				saved = prefs;
			});
			return saved;
		},
		onMutate: async (next) => {
			await queryClient.cancelQueries({ queryKey: prefsKey });
			const prev = queryClient.getQueryData<AppPreferences>(prefsKey);
			if (prev)
				queryClient.setQueryData<AppPreferences>(prefsKey, {
					...prev,
					quotaRefreshIntervalMins: next,
				});
			return { previous: prev };
		},
		onError: (_err, _next, context) => {
			if (context?.previous !== undefined)
				queryClient.setQueryData(prefsKey, context.previous);
			toast.error(t("settings.couldnotsavequotarefreshinterval"));
		},
		onSuccess: (saved) => saved && queryClient.setQueryData(prefsKey, saved),
		onSettled: () => void queryClient.invalidateQueries({ queryKey: prefsKey }),
	});
	const refreshInterval = useQuotaRefreshInterval();
	const pollingEnabled = refreshInterval !== null;
	const defaultMinutes = String(refreshInterval ?? 3);
	const [minutesInput, setMinutesInput] = useState(defaultMinutes);
	const [intervalTouched, setIntervalTouched] = useState(false);
	const [intervalError, setIntervalError] = useState<string | null>(null);
	const inputValid = isValidIntervalInput(minutesInput);
	const currentMinutes = inputValid ? Number(minutesInput) : 3;
	const pending = refreshIntervalMutation.isPending;
	const errorId = intervalError ? "quota-refresh-interval-error" : undefined;

	useEffect(() => {
		setMinutesInput(defaultMinutes);
		setIntervalError(null);
	}, [defaultMinutes]);

	function commitInterval(next: QuotaRefreshIntervalMinutes) {
		if (refreshIntervalMutation.isPending) return;
		setIntervalError(null);
		refreshIntervalMutation.mutate(next);
	}

	function saveInterval(raw: string) {
		if (refreshIntervalMutation.isPending) return;
		if (isValidIntervalInput(raw)) commitInterval(Number(raw));
		else setIntervalError(t("settings.quotarefreshintervalinvalid"));
	}

	function stepInterval(delta: number) {
		if (refreshIntervalMutation.isPending) return;
		const next = Math.min(MAX, Math.max(MIN, currentMinutes + delta));
		setIntervalTouched(true);
		setMinutesInput(String(next));
		commitInterval(next);
	}

	const onToggle = (c: boolean) => commitInterval(c ? currentMinutes : null);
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
							toast.error(t("settings.couldnotsavequotadisplay"));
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
										disabled={pending || !inputValid || currentMinutes <= MIN}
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
									aria-describedby={errorId}
									disabled={pending}
									className="text-center tabular-nums"
									value={minutesInput}
									onChange={(e) => {
										setIntervalTouched(true);
										setMinutesInput(e.target.value);
										setIntervalError(null);
									}}
									onBlur={(e) => {
										if (intervalTouched) saveInterval(e.target.value);
									}}
									onKeyDown={(e) => {
										if (e.key === "ArrowUp" || e.key === "ArrowDown") {
											e.preventDefault();
											stepInterval(e.key === "ArrowUp" ? 1 : -1);
										}
									}}
								/>
								<InputGroupAddon align="inline-end">
									<InputGroupButton
										size="icon-xs"
										aria-label={t("settings.increasequotarefreshinterval")}
										disabled={pending || !inputValid || currentMinutes >= MAX}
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
							disabled={pending}
							onCheckedChange={onToggle}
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
