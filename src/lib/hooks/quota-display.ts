import { useSyncExternalStore } from "react";
import { readStoredValue, writeStoredValue } from "@/lib/hooks/stored-value";
import { i18n } from "@/lib/i18n";

export type QuotaDisplay = "service" | "used" | "remaining";
const key = "agents-manager-quota-display";
const eventName = "quota-display-change";

function readQuotaDisplay(): QuotaDisplay {
	const value = readStoredValue(key);
	return value === "used" || value === "remaining" ? value : "service";
}
export function setQuotaDisplay(value: QuotaDisplay) {
	writeStoredValue(key, value);
	window.dispatchEvent(new Event(eventName));
}
function subscribe(callback: () => void) {
	window.addEventListener(eventName, callback);
	window.addEventListener("storage", callback);
	return () => {
		window.removeEventListener(eventName, callback);
		window.removeEventListener("storage", callback);
	};
}
export function useQuotaDisplay() {
	return useSyncExternalStore(
		subscribe,
		readQuotaDisplay,
		() => "service" as const,
	);
}
export type QuotaService =
	| "claude"
	| "codex"
	| "platon"
	| "meta"
	| "openrouter";
export type QuotaMeaning = "used" | "remaining";

/** What a percentage counts for this provider under the display preference. */
export function quotaMeaning(
	preference: QuotaDisplay,
	service: QuotaService,
): QuotaMeaning {
	if (preference !== "service") return preference;
	return service === "codex" ? "remaining" : "used";
}

export function quotaMeaningLabel(meaning: QuotaMeaning): string {
	return meaning === "remaining"
		? i18n.t("accounts.quota.remaining")
		: i18n.t("accounts.quota.used");
}

export function displayQuota(
	used: number | null,
	preference: QuotaDisplay,
	service: QuotaService,
) {
	const meaning = quotaMeaning(preference, service);
	let value: number | null = null;
	if (used !== null && Number.isFinite(used)) {
		const shown = meaning === "remaining" ? 100 - used : used;
		value = Math.round(Math.max(0, Math.min(100, shown)) * 10) / 10;
	}
	return { value, meaning, label: quotaMeaningLabel(meaning) };
}
