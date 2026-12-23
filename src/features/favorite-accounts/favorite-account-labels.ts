import { i18n } from "@/lib/i18n";
import type { OpenRouterAccount } from "@/lib/ipc/openrouter-accounts-api";

/** Used percent of an OpenRouter key limit, or null when the key has none. */
export function openRouterUsedPct(
	usage: OpenRouterAccount["usage"],
): number | null {
	const limit = usage?.limitUsd ?? null;
	if (!usage || limit === null || !Number.isFinite(limit) || limit <= 0)
		return null;
	const used =
		usage.remainingUsd !== null && Number.isFinite(usage.remainingUsd)
			? Math.max(0, limit - usage.remainingUsd)
			: usage.monthlyUsd;
	return Math.max(0, Math.min(100, (used / limit) * 100));
}

export function limitLabel(reset: string | null | undefined): string {
	if (!reset) return i18n.t("accounts.quota.limit");
	const period =
		reset === "daily"
			? i18n.t("accounts.quota.period.daily")
			: reset === "weekly"
				? i18n.t("accounts.quota.period.weekly")
				: reset === "monthly"
					? i18n.t("accounts.quota.period.monthly")
					: reset;
	return i18n.t("accounts.quota.limitWithPeriod", { period });
}

export function platonPoolLabel(
	pool: "auto" | "named",
	duration: string | null,
) {
	const name =
		pool === "auto"
			? i18n.t("accounts.quota.auto")
			: i18n.t("accounts.quota.named");
	return `${name} ${duration || ""}`.trim();
}
