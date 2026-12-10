import type { HTMLAttributes } from "react";
import { cn } from "@/lib/utils/utils";

export function Card({ className, ...props }: HTMLAttributes<HTMLElement>) {
	return (
		<article
			className={cn(
				"rounded-xl border border-border bg-card text-card-foreground shadow-sm",
				className,
			)}
			{...props}
		/>
	);
}

export function CardHeader({
	className,
	...props
}: HTMLAttributes<HTMLDivElement>) {
	return (
		<div
			className={cn("flex flex-col space-y-1.5 p-5", className)}
			{...props}
		/>
	);
}

export function CardTitle({
	className,
	...props
}: HTMLAttributes<HTMLHeadingElement>) {
	return (
		<h2
			className={cn("text-lg font-semibold tracking-tight", className)}
			{...props}
		/>
	);
}

export function CardContent({
	className,
	...props
}: HTMLAttributes<HTMLDivElement>) {
	return <div className={cn("px-5 pb-5 pt-0", className)} {...props} />;
}
