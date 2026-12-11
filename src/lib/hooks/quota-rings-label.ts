import type { TFunction } from "i18next";
import { displayQuota, type QuotaDisplay } from "@/lib/hooks/quota-display";

type RingsKey =
	| "accounts.claude.rings.fiveHourUnavailable"
	| "accounts.claude.rings.fiveHourValue"
	| "accounts.claude.rings.sevenDayUnavailable"
	| "accounts.claude.rings.sevenDayValue"
	| "accounts.claude.rings.summary";

function segment(
	t: TFunction,
	used: number | null,
	preference: QuotaDisplay,
	unavailableKey: RingsKey,
	valueKey: RingsKey,
): string {
	const shown = displayQuota(used, preference, "claude");
	return shown.value === null
		? t(unavailableKey)
		: t(valueKey, { percent: shown.value, meaning: shown.label });
}

/** Builds the combined `5h ..., 7d ...` label for the Claude hexagonal gauge. */
export function claudeRingsLabel(
	t: TFunction,
	fiveHour: number | null,
	sevenDay: number | null,
	preference: QuotaDisplay,
): string {
	return t("accounts.claude.rings.summary", {
		fiveHour: segment(
			t,
			fiveHour,
			preference,
			"accounts.claude.rings.fiveHourUnavailable",
			"accounts.claude.rings.fiveHourValue",
		),
		sevenDay: segment(
			t,
			sevenDay,
			preference,
			"accounts.claude.rings.sevenDayUnavailable",
			"accounts.claude.rings.sevenDayValue",
		),
	});
}
