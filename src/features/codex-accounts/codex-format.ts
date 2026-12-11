/** Pure Codex formatting helpers that take the resolved i18next locale. */

/** Formats a Codex quota fetch timestamp in the selected locale. */
export function formatCodexTimestamp(
	value: number | string,
	locale: string,
): string {
	return new Date(value).toLocaleString(locale);
}
