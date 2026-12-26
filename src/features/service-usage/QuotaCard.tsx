import { useId } from "react";
import { useTranslation } from "react-i18next";
import { Progress } from "@/components/ui/progress";
import { cn } from "@/lib/utils/utils";
import {
	type Connection,
	isNearLimit,
	PROVIDER_NAMES,
	remainingRatio,
} from "./mock-data";
import { useUsageFormat } from "./use-usage-format";

export function QuotaCard({ connection }: { connection: Connection }) {
	const { t } = useTranslation();
	const format = useUsageFormat();
	const titleId = useId();
	const nearLimit = isNearLimit(connection);

	return (
		<li
			aria-labelledby={titleId}
			className="space-y-1 rounded-lg border border-border p-3 text-xs text-muted-foreground"
		>
			<p id={titleId} className="text-sm font-medium text-foreground">
				{connection.name} ({PROVIDER_NAMES[connection.provider]})
			</p>
			<p
				className={cn(
					"font-semibold",
					nearLimit ? "text-destructive" : "text-foreground",
				)}
			>
				{t("service-usage.quota.remaining", {
					percent: format.remaining(connection),
				})}
			</p>
			<Progress
				aria-hidden="true"
				value={(1 - remainingRatio(connection)) * 100}
				className={cn(
					"h-1",
					nearLimit && "*:data-[slot=progress-indicator]:bg-destructive",
				)}
			/>
			<p>
				{t("service-usage.quota.used", {
					used: format.used(connection),
					limit: format.limit(connection),
				})}
			</p>
			<p>
				{t("service-usage.quota.renews", { when: format.renewal(connection) })}
			</p>
			<p>
				{t("service-usage.quota.updated", { when: format.updated(connection) })}
			</p>
		</li>
	);
}
