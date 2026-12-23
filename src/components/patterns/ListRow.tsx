import type { ReactNode } from "react";
import { cn } from "@/lib/utils/utils";

export interface ListRowProps {
	leading?: ReactNode;
	title: ReactNode;
	description?: ReactNode;
	meta?: ReactNode;
	actions?: ReactNode;
	className?: string;
}

export function ListRow({
	leading,
	title,
	description,
	meta,
	actions,
	className,
}: ListRowProps) {
	return (
		// Container queries: rows also live in narrow split panes of wide windows.
		<div className="@container">
			<div
				className={cn(
					"flex flex-col items-start gap-3 px-4 py-3 @lg:flex-row @lg:items-center @lg:justify-between sm:px-6",
					className,
				)}
			>
				<div className="flex w-full min-w-0 items-center gap-3 @lg:w-auto @lg:flex-1">
					{leading ? <div className="shrink-0">{leading}</div> : null}
					<div className="min-w-0 flex-1">
						<div className="wrap-break-word text-sm font-medium text-foreground">
							{title}
						</div>
						{description ? (
							<div className="wrap-break-word text-xs text-muted-foreground">
								{description}
							</div>
						) : null}
					</div>
				</div>
				{meta || actions ? (
					<div className="flex w-full flex-wrap items-center justify-between gap-3 @lg:w-auto @lg:shrink-0 @lg:justify-end">
						{meta ? (
							<div className="text-xs text-muted-foreground">{meta}</div>
						) : null}
						{actions ? (
							<div className="flex flex-wrap items-center gap-2">{actions}</div>
						) : null}
					</div>
				) : null}
			</div>
		</div>
	);
}
