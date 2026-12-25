/** Pure Claude formatting helpers that take the resolved i18next locale. */

import type { SwitcherAccount_Serialize } from "@/lib/ipc/claude-accounts";

/** Human-readable account name: display name, then email, then UUID. */
export function claudeAccountLabel(
	account: Pick<SwitcherAccount_Serialize, "displayName" | "email" | "uuid">,
): string {
	return account.displayName.trim() || account.email.trim() || account.uuid;
}

/** Formats a quota check timestamp in the selected locale, or `fallback` when absent/invalid. */
export function formatClaudeQuotaTimestamp(
	value: string | null,
	locale: string,
	fallback: string,
): string {
	if (!value) return fallback;
	const date = new Date(value);
	return Number.isNaN(date.getTime()) ? fallback : date.toLocaleString(locale);
}
