import { Badge } from "@/components/ui/badge";
import { cn } from "@/lib/utils/utils";

export function AccountPlanBadge({
	plan,
	active,
	status,
}: {
	plan: string | null | undefined;
	active?: boolean;
	status?: "Ready" | "Login required" | "Unavailable";
}) {
	const value = plan?.trim();
	const label = value
		? value.charAt(0).toUpperCase() + value.slice(1)
		: "Account";
	return (
		<Badge
			variant="muted"
			role="img"
			className="text-2xs shrink-0 gap-1 px-1.5 py-0.5 leading-none"
			aria-label={`Plan: ${label}${status ? `, ${status}` : active ? ", Active" : ""}`}
			title={status}
		>
			{(active !== undefined || status !== undefined) && (
				<span
					aria-hidden="true"
					className={cn(
						"size-1.5 shrink-0 rounded-full",
						status
							? status === "Ready"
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
