import { type ReactNode, useId } from "react";
import { cn } from "@/lib/utils/utils";

interface PageHeaderProps {
	title: string;
	description?: string;
	actions?: ReactNode;
	titleId?: string;
	headingLevel?: "h1" | "h2";
	className?: string;
}

export function PageHeader({
	title,
	description,
	actions,
	titleId,
	headingLevel = "h1",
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
					className="wrap-anywhere text-2xl leading-tight font-semibold tracking-tight text-foreground"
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
