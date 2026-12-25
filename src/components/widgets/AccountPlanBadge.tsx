import { useTranslation } from "react-i18next";
import { Badge } from "@/components/ui/badge";
import { cn } from "@/lib/utils/utils";

export function AccountPlanBadge({
	plan,
	active,
	status,
	statusReady,
	showStatusDot = true,
}: {
	plan: string | null | undefined;
	active?: boolean;
	/** Already-translated status label shown in aria/title. */
	status?: string;
	/** Locale-independent dot tone; falls back to the English label check. */
	statusReady?: boolean;
	/** Set false where a visible status line already carries the meaning. */
	showStatusDot?: boolean;
}) {
	const { t } = useTranslation();
	const value = plan?.trim();
	const label = value
		? value.charAt(0).toUpperCase() + value.slice(1)
		: t("widgets.account");
	return (
		<Badge
			variant="muted"
			role="img"
			className="shrink-0 gap-1 px-1.5 py-0.5 text-xs leading-none"
			aria-label={
				status
					? t("widgets.planlabelstatus", { label, status })
					: active
						? t("widgets.planlabelactive", { label })
						: t("widgets.planlabel", { label })
			}
			title={status}
		>
			{showStatusDot && (active !== undefined || status !== undefined) && (
				<span
					aria-hidden="true"
					className={cn(
						"size-1.5 shrink-0 rounded-full",
						status
							? (statusReady ?? status === "Ready")
								? "bg-primary"
								: "bg-destructive"
							: active
								? "bg-primary"
								: "bg-muted-foreground",
					)}
				/>
			)}
			{label}
		</Badge>
	);
}
