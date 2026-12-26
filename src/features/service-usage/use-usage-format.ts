import { useTranslation } from "react-i18next";
import { type Connection, remainingRatio } from "./mock-data";

/** Locale-aware presentation of the numbers held by a connection. */
export function useUsageFormat() {
	const { i18n } = useTranslation();
	const locale = i18n.resolvedLanguage;
	const relative = new Intl.RelativeTimeFormat(locale, { numeric: "always" });
	const money = (value: number, currency: Connection["currency"]) =>
		new Intl.NumberFormat(locale, { style: "currency", currency }).format(
			value,
		);

	return {
		used: (c: Connection) => money(c.used, c.currency),
		limit: (c: Connection) => money(c.limit, c.currency),
		remaining: (c: Connection) =>
			new Intl.NumberFormat(locale, {
				style: "percent",
				maximumFractionDigits: 0,
			}).format(remainingRatio(c)),
		renewal: (c: Connection) => relative.format(c.daysToReset, "day"),
		updated: (c: Connection) =>
			relative.format(-c.minutesSinceUpdate, "minute"),
	};
}
