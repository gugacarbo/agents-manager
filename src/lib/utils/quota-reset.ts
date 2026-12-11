import { i18n } from "@/lib/i18n";

function pad2(value: number): string {
	return String(value).padStart(2, "0");
}

/** Formats a quota reset in local time, using the tray's compact 24-hour style. */
export function formatResetClock(
	resetAt: string | Date | null | undefined,
	includeDate: boolean,
): string | null {
	if (!resetAt) return null;
	const date = typeof resetAt === "string" ? new Date(resetAt) : resetAt;
	if (Number.isNaN(date.getTime())) return null;

	const clock = `${pad2(date.getHours())}:${pad2(date.getMinutes())}`;
	return includeDate
		? `${new Intl.DateTimeFormat(i18n.language, { day: "2-digit", month: "2-digit" }).format(date)} ${clock}`
		: clock;
}

export function formatPercentText(used: number | null): string {
	return used === null ? "N/A" : `${used}%`;
}

function formatResetDate(resetMs: number): string {
	return new Intl.DateTimeFormat(i18n.language, {
		day: "2-digit",
		month: "2-digit",
	}).format(resetMs);
}

/** Compact tray reset text: relative remaining time, or the reset date when far away. */
export function formatTrayReset(
	resetAt: string | null | undefined,
	nowMs: number,
): string | null {
	if (!resetAt) return null;
	const resetMs = Date.parse(resetAt);
	if (Number.isNaN(resetMs)) return null;
	const remainingMs = resetMs - nowMs;
	if (remainingMs > 36 * 60 * 60 * 1000) return formatResetDate(resetMs);
	if (remainingMs <= 0) return "now";
	const minutes = Math.ceil(remainingMs / 60_000);
	const hours = Math.floor(minutes / 60);
	const remainder = minutes % 60;
	return hours
		? `${hours}h${remainder ? ` ${remainder}min` : ""}`
		: `${remainder}min`;
}

/** Hover line for a tray quota window, e.g. `5h 42% - reset 15:15`. */
export function formatHoverQuotaSegment(
	label: string,
	used: number | null,
	resetAt: string | null | undefined,
	includeDate: boolean,
): string {
	const pct = formatPercentText(used);
	const clock = formatResetClock(resetAt, includeDate);
	return clock ? `${label} ${pct} - reset ${clock}` : `${label} ${pct}`;
}
