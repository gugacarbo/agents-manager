import type { ReactNode } from "react";
import {
	Empty,
	EmptyContent,
	EmptyDescription,
	EmptyHeader,
	EmptyTitle,
} from "@/components/ui/empty";
import { cn } from "@/lib/utils/utils";

interface EmptyStateProps {
	title: string;
	description?: string;
	action?: ReactNode;
	className?: string;
}

export function EmptyState({
	title,
	description,
	action,
	className,
}: EmptyStateProps) {
	return (
		<Empty
			className={cn(
				"items-start justify-start gap-3 border border-solid border-border bg-card p-6 text-left text-sm md:p-6",
				className,
			)}
		>
			<EmptyHeader className="max-w-none items-start gap-1 text-left">
				<EmptyTitle className="text-sm font-medium text-foreground">
					{title}
				</EmptyTitle>
				{description ? (
					<EmptyDescription className="text-sm leading-normal">
						{description}
					</EmptyDescription>
				) : null}
			</EmptyHeader>
			{action ? (
				<EmptyContent className="w-auto max-w-none items-start">
					{action}
				</EmptyContent>
			) : null}
		</Empty>
	);
}
