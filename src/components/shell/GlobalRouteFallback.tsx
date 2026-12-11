import type { ErrorComponentProps } from "@tanstack/react-router";
import { useTranslation } from "react-i18next";
import { EmptyState, ErrorState } from "@/components/patterns";
import { Button } from "@/components/ui/button";

interface RouteNotFoundFallbackProps {
	onGoHome?: () => void;
}

export function RouteNotFoundFallback({
	onGoHome,
}: RouteNotFoundFallbackProps) {
	const { t } = useTranslation();
	function handleGoHome() {
		if (onGoHome) {
			onGoHome();
			return;
		}
		window.location.hash = "#/";
	}

	return (
		<EmptyState
			title={t("shell.pagenotfound")}
			description="The requested route does not exist in this workspace."
			action={
				<Button variant="outline" size="sm" onClick={handleGoHome}>
					{t("shell.backtooverview")}
				</Button>
			}
		/>
	);
}

interface RouteErrorFallbackProps {
	error?: ErrorComponentProps["error"];
	reset?: ErrorComponentProps["reset"];
}

export function RouteErrorFallback({ error, reset }: RouteErrorFallbackProps) {
	const { t } = useTranslation();
	const message =
		error instanceof Error ? error.message : "An unexpected error occurred.";

	return (
		<ErrorState
			title={t("shell.failedtorenderroute")}
			message={message}
			action={
				<Button
					variant="outline"
					size="sm"
					onClick={() => {
						if (reset) {
							reset();
							return;
						}
						window.location.reload();
					}}
				>
					{t("shell.tryagain")}
				</Button>
			}
		/>
	);
}
