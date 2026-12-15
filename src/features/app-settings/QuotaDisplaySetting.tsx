import { useTranslation } from "react-i18next";
import { toast } from "sonner";
import {
	Select,
	SelectContent,
	SelectItem,
	SelectTrigger,
	SelectValue,
} from "@/components/ui/select";
import {
	type QuotaDisplay,
	setQuotaDisplay,
	useQuotaDisplay,
} from "@/lib/hooks/quota-display";
import { QuotaGaugePreview } from "./QuotaGaugePreview";
import { QuotaRefreshIntervalSetting } from "./QuotaRefreshIntervalSetting";

export function QuotaDisplaySetting() {
	const { t } = useTranslation();
	const quotaDisplay = useQuotaDisplay();

	return (
		<section aria-labelledby="quota-heading" className="space-y-3">
			<h2
				id="quota-heading"
				className="text-xs font-semibold uppercase tracking-wider text-muted-foreground"
			>
				{t("settings.quota.heading")}
			</h2>
			<div className="flex items-center justify-between gap-4 rounded-lg border border-border bg-card p-4">
				<div>
					<p className="text-sm font-medium">{t("settings.showquotaas")}</p>
					<p className="mt-1 text-sm text-muted-foreground">
						{t("settings.choosehowusageisdisplayed")}
					</p>
				</div>
				<Select
					value={quotaDisplay}
					onValueChange={(value) => {
						try {
							setQuotaDisplay(value as QuotaDisplay);
						} catch {
							toast.error(t("settings.couldnotsavequotadisplay"));
						}
					}}
				>
					<SelectTrigger
						aria-label={t("settings.showquotaas")}
						className="w-40"
					>
						<SelectValue />
					</SelectTrigger>
					<SelectContent>
						<SelectItem value="service">
							{t("settings.servicedefault")}
						</SelectItem>
						<SelectItem value="used">{t("settings.used")}</SelectItem>
						<SelectItem value="remaining">{t("settings.remaining")}</SelectItem>
					</SelectContent>
				</Select>
			</div>
			<QuotaRefreshIntervalSetting />
			<QuotaGaugePreview className="rounded-lg border border-border bg-card p-4" />
		</section>
	);
}
