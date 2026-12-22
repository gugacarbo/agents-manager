import { type ReactNode, useId } from "react";
import { cn } from "@/lib/utils/utils";

interface PageHeaderProps {
	title: string;
	description?: string;
	actions?: ReactNode;
	titleId?: string;
	headingLevel?: "h1" | "h2";
	/** Smaller heading for compact layouts. */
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
	const descriptionId = useId();

	return (
		<div
			className={cn(
				"flex flex-wrap items-center justify-between gap-4",
				className,
			)}
		>
			<div className="min-w-0">
				<Heading
					id={titleId}
					aria-describedby={description ? descriptionId : undefined}
					className={cn(
						"font-semibold tracking-tight text-foreground wrap-anywhere",
						compact
							? "text-2xl leading-tight"
							: "text-2xl leading-tight sm:text-3xl",
					)}
				>
					{title}
				</Heading>
				{description ? (
					<p id={descriptionId} className="sr-only">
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
