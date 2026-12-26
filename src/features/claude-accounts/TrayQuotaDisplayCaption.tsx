import { useTranslation } from "react-i18next";
import {
	type QuotaService,
	quotaMeaning,
	quotaMeaningLabel,
	useQuotaDisplay,
} from "@/lib/hooks/quota-display";

const FAVORITE_SERVICES: QuotaService[] = [
	"codex",
	"platon",
	"meta",
	"openrouter",
];

/** Single caption explaining what tray percentages count, instead of one per section. */
export function TrayQuotaDisplayCaption({
	hasClaude,
	favoriteKeys,
}: {
	hasClaude: boolean;
	favoriteKeys: string[];
}) {
	const { t } = useTranslation();
	const preference = useQuotaDisplay();
	const services: QuotaService[] = [
		...(hasClaude ? (["claude"] as const) : []),
		...FAVORITE_SERVICES.filter((service) =>
			favoriteKeys.some((key) => key.startsWith(`${service}:`)),
		),
	];
	if (services.length === 0) return null;
	const meanings = new Set(
		services.map((service) => quotaMeaning(preference, service)),
	);
	const [meaning] = [...meanings];
	const text =
		meanings.size === 1 && meaning !== undefined
			? t("accounts.quota.shown", {
					meaning: quotaMeaningLabel(meaning),
				})
			: t("accounts.quota.shownService");
	return <p className="mt-2 px-2.5 text-xs text-muted-foreground">{text}</p>;
}
