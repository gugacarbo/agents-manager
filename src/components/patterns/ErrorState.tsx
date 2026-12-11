import { AlertCircle } from "lucide-react";
import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { cn } from "@/lib/utils/utils";

interface ErrorStateProps {
	title?: string;
	message: string;
	action?: ReactNode;
	className?: string;
}

export function ErrorState({
	title,
	message,
	action,
	className,
}: ErrorStateProps) {
	const { t } = useTranslation();
	const resolvedTitle = title ?? t("patterns.somethingwentwrong");
	return (
		<Alert
			variant="destructive"
			className={cn("border-destructive/40 bg-card p-4", className)}
		>
			<AlertCircle aria-hidden="true" />
			<AlertTitle className="line-clamp-none text-destructive">
				{resolvedTitle}
			</AlertTitle>
			<AlertDescription className="text-muted-foreground [overflow-wrap:anywhere]">
				<p>{message}</p>
				{action ? <div className="mt-2">{action}</div> : null}
			</AlertDescription>
		</Alert>
	);
}
