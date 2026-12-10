import { useSyncExternalStore } from "react";

export type QuotaDisplay = "service" | "used" | "remaining";
const key = "agents-manager-quota-display";
const eventName = "quota-display-change";

function readQuotaDisplay(): QuotaDisplay {
	try {
		const value = localStorage.getItem(key);
		return value === "used" || value === "remaining" ? value : "service";
	} catch {
		return "service";
	}
}
export function setQuotaDisplay(value: QuotaDisplay) {
	localStorage.setItem(key, value);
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
export function displayQuota(
	used: number | null,
	preference: QuotaDisplay,
	service: "claude" | "codex" | "platon" | "meta" | "openrouter",
) {
	const label =
		preference === "service"
			? service === "codex"
				? "remaining"
				: "used"
			: preference;
	return {
		value:
			used === null || !Number.isFinite(used)
				? null
				: label === "remaining"
					? Math.round((100 - used) * 10) / 10
					: used,
		label,
	};
}
