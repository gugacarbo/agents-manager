import type { ReactNode } from "react";
import { FieldLabel } from "@/components/ui/field";

interface McpFieldRowProps {
	label: string;
	htmlFor?: string;
	error?: string;
	errorId?: string;
	children: ReactNode;
}

/** Inspector row: label column on the left, control on the right. */
export function McpFieldRow({
	label,
	htmlFor,
	error,
	errorId,
	children,
}: McpFieldRowProps) {
	return (
		<div className="flex flex-col gap-1.5 sm:flex-row sm:gap-4">
			{htmlFor ? (
				<FieldLabel
					htmlFor={htmlFor}
					className="shrink-0 self-start font-normal text-muted-foreground sm:w-24 sm:pt-2"
				>
					{label}
				</FieldLabel>
			) : (
				<span className="shrink-0 text-sm leading-snug text-muted-foreground sm:w-24 sm:pt-2">
					{label}
				</span>
			)}
			<div className="min-w-0 flex-1 space-y-1.5">
				{children}
				{error ? (
					<p id={errorId} className="text-xs text-destructive">
						{error}
					</p>
				) : null}
			</div>
		</div>
	);
}
