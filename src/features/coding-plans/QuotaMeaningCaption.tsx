import { useTranslation } from "react-i18next";
import {
	type QuotaService,
	quotaMeaning,
	quotaMeaningLabel,
	useQuotaDisplay,
} from "@/lib/hooks/quota-display";

/** Says whether a provider's percentages count used or remaining quota. */
export function QuotaMeaningCaption({ provider }: { provider: QuotaService }) {
	const { t } = useTranslation();
	const preference = useQuotaDisplay();
	return (
		<p className="text-xs text-muted-foreground">
			{t("accounts.quota.shown", {
				meaning: quotaMeaningLabel(quotaMeaning(preference, provider)),
			})}
		</p>
	);
}
