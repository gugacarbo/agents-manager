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
		? `${pad2(date.getDate())}/${pad2(date.getMonth() + 1)} ${clock}`
		: clock;
}
