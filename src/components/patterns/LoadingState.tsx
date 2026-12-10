import { Spinner } from "@/components/ui/spinner";
import { cn } from "@/lib/utils/utils";

interface LoadingStateProps {
	message?: string;
	className?: string;
}

export function LoadingState({
	message = "Loading...",
	className,
}: LoadingStateProps) {
	return (
		<div
			role="status"
			className={cn(
				"flex items-center gap-2 rounded-lg border border-border bg-card p-4 text-sm text-muted-foreground",
				className,
			)}
		>
			<Spinner aria-hidden="true" />
			<span>{message}</span>
		</div>
	);
}
