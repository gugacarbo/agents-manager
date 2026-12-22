import { type ReactNode, useId } from "react";
import { cn } from "@/lib/utils/utils";
import { PageHeader } from "./PageHeader";

export interface PageShellProps {
	title: string;
	description?: string;
	actions?: ReactNode;
	toolbar?: ReactNode;
	titleId?: string;
	headingLevel?: "h1" | "h2";
	/** Title-only compact header (see `PageHeader`) with tighter section rhythm. */
	compact?: boolean;
	width?: "standard" | "narrow" | "wide";
	className?: string;
	headerClassName?: string;
	children: ReactNode;
}

export function PageShell({
	title,
	description,
	actions,
	toolbar,
	titleId,
	headingLevel = "h1",
	compact = false,
	width = "standard",
	className,
	headerClassName,
	children,
}: PageShellProps) {
	const generatedTitleId = useId();
	const resolvedTitleId = titleId ?? generatedTitleId;

	return (
		<section
			aria-labelledby={resolvedTitleId}
			className={cn(
				"flex flex-col",
				compact ? "gap-4" : "gap-5",
				width === "narrow" && "max-w-4xl",
				className,
			)}
		>
			<PageHeader
				className={headerClassName}
				title={title}
				description={description}
				actions={actions}
				titleId={resolvedTitleId}
				headingLevel={headingLevel}
				compact={compact}
			/>
			{toolbar}
			{children}
		</section>
	);
}
