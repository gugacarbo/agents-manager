import { Link } from "@tanstack/react-router";
import {
	AlertCircle,
	ArrowUpRight,
	Asterisk,
	Circle,
	CircleCheck,
	Orbit,
	SquareTerminal,
} from "lucide-react";
import { useTranslation } from "react-i18next";
import { EmptyState } from "@/components/patterns";
import { Badge } from "@/components/ui/badge";
import {
	Table,
	TableBody,
	TableCell,
	TableHead,
	TableHeader,
	TableRow,
} from "@/components/ui/table";
import { isTauriRuntime } from "@/lib/ipc/agents";
import type { AgentSummary } from "@/lib/ipc/schemas";

const agentIcons = {
	"claude-code": Asterisk,
	codex: SquareTerminal,
	antigravity: Orbit,
};

export function AgentInventory({ agents }: { agents: AgentSummary[] }) {
	const { t } = useTranslation();
	if (!isTauriRuntime()) {
		return (
			<EmptyState
				title={t("agents.detectionunavailableoutsidedesktop")}
				description={t("agents.configurationfolderunavailable")}
				action={
					<Badge variant="muted" className="gap-1.5 whitespace-nowrap">
						{t("agents.unknown")}
					</Badge>
				}
			/>
		);
	}
	return (
		<div className="border-t border-border">
			<Table aria-label={t("agents.agentinventory")} className="table-fixed">
				<TableHeader>
					<TableRow className="bg-muted/55 hover:bg-muted/55">
						<TableHead className="w-40 px-4 text-xs font-medium text-muted-foreground sm:w-52 sm:px-6">
							{t("agents.agent")}
						</TableHead>
						<TableHead className="px-4 text-xs font-medium text-muted-foreground sm:px-6">
							{t("agents.configurationfolder")}
						</TableHead>
						<TableHead className="w-32 px-4 text-xs font-medium text-muted-foreground sm:w-36 sm:px-6">
							{t("agents.detection")}
						</TableHead>
					</TableRow>
				</TableHeader>
				<TableBody>
					{agents.map((agent) => {
						const AgentIcon = agentIcons[agent.kind];
						const detection = agent.detection;
						const StatusIcon =
							detection.status === "detected"
								? CircleCheck
								: detection.status === "unavailable"
									? AlertCircle
									: Circle;

						return (
							<TableRow key={agent.kind}>
								<TableCell className="px-4 py-4 align-middle whitespace-normal sm:px-6">
									<div className="flex min-w-0 items-center gap-3">
										<span className="grid size-9 shrink-0 place-items-center rounded-md border border-border bg-muted text-foreground">
											<AgentIcon className="size-4" aria-hidden="true" />
										</span>
										<div className="min-w-0 space-y-1">
											{detection.status === "detected" ? (
												<Link
													to="/agents/$agentKind"
													params={{ agentKind: agent.kind }}
													className="inline-flex min-h-7 items-center gap-1.5 rounded-sm font-semibold wrap-anywhere hover:text-selection-foreground hover:underline hover:underline-offset-4"
												>
													{agent.name}
													<ArrowUpRight
														className="size-3.5 shrink-0 text-muted-foreground"
														aria-hidden="true"
													/>
												</Link>
											) : (
												<span className="font-medium wrap-anywhere">
													{agent.name}
												</span>
											)}
										</div>
									</div>
								</TableCell>
								<TableCell className="px-4 py-4 align-middle whitespace-normal text-xs text-muted-foreground sm:px-6">
									{detection.status === "detected" ? (
										<code className="font-mono leading-relaxed select-text wrap-anywhere">
											{detection.path}
										</code>
									) : detection.status === "unavailable" ? (
										<span className="wrap-anywhere">{detection.reason}</span>
									) : (
										t("agents.configurationfolderunavailable")
									)}
								</TableCell>
								<TableCell className="px-4 py-4 align-middle sm:px-6">
									<Badge
										variant={
											detection.status === "detected"
												? "success"
												: detection.status === "unavailable"
													? "default"
													: "muted"
										}
										className="gap-1.5 whitespace-nowrap"
									>
										<StatusIcon className="size-3" aria-hidden="true" />
										{detection.status === "detected"
											? t("agents.detected")
											: detection.status === "unavailable"
												? t("agents.unavailable")
												: t("agents.notdetected")}
									</Badge>
								</TableCell>
							</TableRow>
						);
					})}
				</TableBody>
			</Table>
		</div>
	);
}
