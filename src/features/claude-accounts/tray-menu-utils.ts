import type { SwitcherAccount_Serialize } from "@/lib/claude-accounts";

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

export function toUsedPercent(used: number | null | undefined): number | null {
	if (used === null || used === undefined || Number.isNaN(used)) {
		return null;
	}
	return Math.max(0, Math.min(100, Math.round(used)));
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

export function formatResetCountdown(
	resetAt: string | null | undefined,
	nowMs: number,
): string | null {
	if (!resetAt) {
		return null;
	}
	const targetMs = Date.parse(resetAt);
	if (Number.isNaN(targetMs)) {
		return null;
	}

	const diffMs = targetMs - nowMs;
	if (diffMs <= 0) {
		return "now";
	}

	const totalMinutes = Math.ceil(diffMs / 60_000);
	if (totalMinutes < 60) {
		return `${totalMinutes}min`;
	}

	const totalHours = Math.floor(totalMinutes / 60);
	const remMinutes = totalMinutes % 60;
	if (totalHours < 24) {
		return remMinutes > 0
			? `${totalHours}h ${remMinutes}min`
			: `${totalHours}h`;
	}

	const days = Math.floor(totalHours / 24);
	const remHours = totalHours % 24;
	return remHours > 0 ? `${days}d ${remHours}h` : `${days}d`;
}

function pad2(value: number): string {
	return String(value).padStart(2, "0");
}

function formatResetClock(
	resetAt: string | null | undefined,
	includeDate: boolean,
): string | null {
	if (!resetAt) {
		return null;
	}
	const date = new Date(resetAt);
	if (Number.isNaN(date.getTime())) {
		return null;
	}
	const time = `${pad2(date.getHours())}:${pad2(date.getMinutes())}`;
	if (!includeDate) {
		return time;
	}
	return `${pad2(date.getDate())}/${pad2(date.getMonth() + 1)} ${time}`;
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
