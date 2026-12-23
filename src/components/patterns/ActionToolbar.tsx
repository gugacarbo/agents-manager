import type { ReactNode } from "react";
import { cn } from "@/lib/utils/utils";

export interface ActionToolbarProps {
	start?: ReactNode;
	end?: ReactNode;
	surface?: "plain" | "card";
	ariaLabel?: string;
	className?: string;
}

export function ActionToolbar({
	start,
	end,
	surface = "plain",
	ariaLabel,
	className,
}: ActionToolbarProps) {
	const containerClassName = cn(
		"flex flex-wrap items-center justify-between gap-3",
		surface === "card" && "rounded-xl border border-border bg-card p-3 sm:p-4",
		className,
	);

	const content = (
		<>
			{start ? (
				<div className="flex min-w-0 flex-1 basis-64 flex-wrap items-center gap-2">
					{start}
				</div>
			) : null}
			{end ? (
				<div className="flex flex-wrap items-center gap-2">{end}</div>
			) : null}
		</>
	);

	if (ariaLabel) {
		return (
			<div role="toolbar" aria-label={ariaLabel} className={containerClassName}>
				{content}
			</div>
		);
	}

	return <div className={containerClassName}>{content}</div>;
}
