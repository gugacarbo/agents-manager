import { Link } from "@tanstack/react-router";
import {
	ArrowUpRight,
	Asterisk,
	Circle,
	CircleCheck,
	Orbit,
	SquareTerminal,
} from "lucide-react";
import { Badge } from "@/components/ui/badge";
import {
	Table,
	TableBody,
	TableCell,
	TableHead,
	TableHeader,
	TableRow,
} from "@/components/ui/table";
import { isTauriRuntime } from "@/lib/agents";
import type { AgentSummary } from "@/lib/schemas";

const agentIcons = {
	"claude-code": Asterisk,
	codex: SquareTerminal,
	antigravity: Orbit,
};

export function AgentInventory({ agents }: { agents: AgentSummary[] }) {
	const desktop = isTauriRuntime();

	return (
		<div className="border-t border-border">
			<Table aria-label="Agent inventory" className="table-fixed">
				<TableHeader>
					<TableRow className="bg-muted/55 hover:bg-muted/55">
						<TableHead className="w-40 px-4 text-xs font-medium text-muted-foreground sm:w-52 sm:px-6">
							Agent
						</TableHead>
						<TableHead className="px-4 text-xs font-medium text-muted-foreground sm:px-6">
							Configuration folder
						</TableHead>
						<TableHead className="w-32 px-4 text-xs font-medium text-muted-foreground sm:w-36 sm:px-6">
							Detection
						</TableHead>
					</TableRow>
				</TableHeader>
				<TableBody>
					{agents.map((agent) => {
						const AgentIcon = agentIcons[agent.kind];
						const StatusIcon = agent.detected ? CircleCheck : Circle;

						return (
							<TableRow key={agent.kind}>
								<TableCell className="px-4 py-4 align-middle whitespace-normal sm:px-6">
									<div className="flex min-w-0 items-center gap-3">
										<span className="grid size-9 shrink-0 place-items-center rounded-md border border-border bg-muted text-foreground">
											<AgentIcon className="size-4" aria-hidden="true" />
										</span>
										<div className="min-w-0 space-y-1">
											{agent.detected ? (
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
											{agent.kind === "claude-code" && desktop && (
												<Link
													to="/rules"
													className="block w-fit rounded-sm text-xs text-muted-foreground underline underline-offset-4 hover:text-foreground"
												>
													Edit rules
												</Link>
											)}
										</div>
									</div>
								</TableCell>
								<TableCell className="px-4 py-4 align-middle whitespace-normal text-xs text-muted-foreground sm:px-6">
									{agent.configPath ? (
										<code className="font-mono leading-relaxed select-text wrap-anywhere">
											{agent.configPath}
										</code>
									) : (
										"Configuration folder unavailable"
									)}
								</TableCell>
								<TableCell className="px-4 py-4 align-middle sm:px-6">
									<Badge
										variant={agent.detected ? "success" : "muted"}
										className="gap-1.5 whitespace-nowrap"
									>
										<StatusIcon className="size-3" aria-hidden="true" />
										{agent.detected ? "Detected" : "Not detected"}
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
