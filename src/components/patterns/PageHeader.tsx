import type { ReactNode } from "react";
import { cn } from "@/lib/utils/utils";

interface PageHeaderProps {
	title: string;
	description?: string;
	actions?: ReactNode;
	titleId?: string;
	headingLevel?: "h1" | "h2";
	/** Title-only header: smaller heading, no subtitle, no bottom divider. */
	compact?: boolean;
	className?: string;
}

export function PageHeader({
	title,
	description,
	actions,
	titleId,
	headingLevel = "h1",
	compact = false,
	className,
}: PageHeaderProps) {
	const Heading = headingLevel;

	return (
		<div
			className={cn(
				"flex flex-wrap justify-between gap-4",
				compact ? "items-center" : "items-end border-b border-border pb-6",
				className,
			)}
		>
			<div className={cn("min-w-0", !compact && "space-y-2")}>
				<Heading
					id={titleId}
					className={cn(
						"font-semibold tracking-tight text-foreground wrap-anywhere",
						compact
							? "text-2xl leading-tight"
							: "text-3xl leading-tight sm:text-4xl",
					)}
				>
					{title}
				</Heading>
				{description && !compact ? (
					<p className="max-w-2xl text-sm leading-relaxed text-muted-foreground">
						{description}
					</p>
				) : null}
			</div>
			{actions ? (
				<div className="flex flex-wrap items-center gap-2">{actions}</div>
			) : null}
		</div>
	);
}
