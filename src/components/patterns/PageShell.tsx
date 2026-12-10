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
			className={cn("space-y-6", width === "narrow" && "max-w-4xl", className)}
		>
			<PageHeader
				className={headerClassName}
				title={title}
				description={description}
				actions={actions}
				titleId={resolvedTitleId}
				headingLevel={headingLevel}
			/>
			{toolbar}
			{children}
		</section>
	);
}
