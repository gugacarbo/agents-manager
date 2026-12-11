/** Pure Claude formatting helpers that take the resolved i18next locale. */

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
