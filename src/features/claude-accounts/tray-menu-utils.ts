import type { SwitcherAccount_Serialize } from "@/lib/claude-accounts";
import { formatResetClock } from "@/lib/quota-reset";

const TRAY_MENU_MAX_HEIGHT = 400;

export function computeDesiredTrayHeight(
	container: HTMLElement,
	main: HTMLElement | null,
): number {
	const containerOverflow = Math.max(
		0,
		container.scrollHeight - container.clientHeight,
	);
	const mainOverflow = main
		? Math.max(0, main.scrollHeight - main.clientHeight)
		: 0;
	return Math.min(
		TRAY_MENU_MAX_HEIGHT,
		Math.ceil(container.offsetHeight + containerOverflow + mainOverflow),
	);
}

export function accountLabel(account: SwitcherAccount_Serialize): string {
	return account.displayName.trim() || account.email.trim() || account.uuid;
}

export function formatPlanLabel(
	plan: string | null | undefined,
): string | null {
	const trimmed = plan?.trim();
	if (!trimmed) {
		return null;
	}
	return trimmed.charAt(0).toUpperCase() + trimmed.slice(1);
}

export function formatPercentText(used: number | null): string {
	return used === null ? "N/A" : `${used}%`;
}

const resetDate = new Intl.DateTimeFormat("en-GB", {
	day: "2-digit",
	month: "2-digit",
});

export function formatTrayReset(
	resetAt: string | null | undefined,
	nowMs: number,
): string | null {
	if (!resetAt) return null;
	const resetMs = Date.parse(resetAt);
	if (Number.isNaN(resetMs)) return null;
	const remainingMs = resetMs - nowMs;
	if (remainingMs > 36 * 60 * 60 * 1000) return resetDate.format(resetMs);
	if (remainingMs <= 0) return "now";
	const minutes = Math.ceil(remainingMs / 60_000);
	const hours = Math.floor(minutes / 60);
	const remainder = minutes % 60;
	return hours
		? `${hours}h${remainder ? ` ${remainder}min` : ""}`
		: `${remainder}min`;
}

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
