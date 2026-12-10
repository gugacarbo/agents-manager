import { type ReactNode, useId } from "react";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { cn } from "@/lib/utils/utils";

export interface SectionCardProps {
	title: string;
	titleId?: string;
	meta?: ReactNode;
	actions?: ReactNode;
	toolbar?: ReactNode;
	flush?: boolean;
	className?: string;
	contentClassName?: string;
	headerClassName?: string;
	children: ReactNode;
}

export function SectionCard({
	title,
	titleId,
	meta,
	actions,
	toolbar,
	flush = false,
	className,
	contentClassName,
	headerClassName,
	children,
}: SectionCardProps) {
	const generatedTitleId = useId();
	const resolvedTitleId = titleId ?? generatedTitleId;

	return (
		<Card aria-labelledby={resolvedTitleId} className={className}>
			<CardHeader
				className={cn("space-y-3 px-4 pt-5 pb-4 sm:px-6", headerClassName)}
			>
				<div className="flex flex-wrap items-center justify-between gap-3">
					<CardTitle id={resolvedTitleId}>{title}</CardTitle>
					{meta || actions ? (
						<div className="flex flex-wrap items-center gap-3">
							{meta ? (
								<div className="text-xs text-muted-foreground">{meta}</div>
							) : null}
							{actions ? (
								<div className="flex flex-wrap items-center gap-2">
									{actions}
								</div>
							) : null}
						</div>
					) : null}
				</div>
				{toolbar}
			</CardHeader>
			<CardContent
				className={cn(
					flush ? "p-0" : "px-4 pb-5 pt-0 sm:px-6",
					contentClassName,
				)}
			>
				{children}
			</CardContent>
		</Card>
	);
}
