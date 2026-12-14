import { AlertCircle, FolderCheck, FolderX } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Badge } from "@/components/ui/badge";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import type { AgentSummary } from "@/lib/ipc/schemas";

export function AgentCard({ agent }: { agent: AgentSummary }) {
	const { t } = useTranslation();
	const detection = agent.detection;
	const statusLabel =
		detection.status === "detected"
			? t("agents.detected")
			: detection.status === "unavailable"
				? t("agents.unavailable")
				: t("agents.notdetected");

	return (
		<Card className="flex flex-col justify-between">
			<CardHeader className="flex-row items-start justify-between gap-3 space-y-0">
				<div>
					<CardTitle>{agent.name}</CardTitle>
					<p className="mt-1 font-mono text-xs text-muted-foreground">
						{agent.kind}
					</p>
				</div>
				<Badge
					role="status"
					variant={
						detection.status === "detected"
							? "success"
							: detection.status === "unavailable"
								? "default"
								: "muted"
					}
					className="gap-1"
				>
					{detection.status === "detected" ? (
						<FolderCheck className="size-3.5" aria-hidden="true" />
					) : detection.status === "unavailable" ? (
						<AlertCircle className="size-3.5" aria-hidden="true" />
					) : (
						<FolderX className="size-3.5" aria-hidden="true" />
					)}
					<span>{statusLabel}</span>
				</Badge>
			</CardHeader>
			<CardContent>
				<p className="truncate font-mono text-xs text-muted-foreground">
					{detection.status === "detected"
						? detection.path
						: detection.status === "unavailable"
							? detection.reason
							: t("agents.noconfigurationpathdetected")}
				</p>
			</CardContent>
		</Card>
	);
}
