import { useQuery } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { ArrowUpRight, Asterisk, Orbit, SquareTerminal } from "lucide-react";
import { useId } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import { configs, configsScopeQueryKey } from "@/lib/ipc/configs";
import type { Project } from "@/lib/ipc/projects";
import type { AgentSummary } from "@/lib/ipc/schemas";

const agents = [
	["claude-code", "Claude Code", Asterisk],
	["codex", "Codex", SquareTerminal],
	["antigravity", "Antigravity", Orbit],
] as const;

export function ProjectAgentConfigurations({ project }: { project: Project }) {
	const { t } = useTranslation();
	return (
		<div className="space-y-3 border-t border-border pt-5">
			<h3 className="text-sm font-semibold">
				{t("projects.agentconfigurations")}
			</h3>
			{project.available ? (
				<nav
					aria-label={t("projects.agentsin", { name: project.name })}
					className="divide-y divide-border"
				>
					{agents.map(([kind, name, Icon]) => (
						<ProjectAgentLink
							key={kind}
							projectId={project.id}
							kind={kind}
							name={name}
							icon={Icon}
						/>
					))}
				</nav>
			) : (
				<p className="text-sm text-muted-foreground">
					{t("projects.unavailabledescription", { path: project.rootPath })}
				</p>
			)}
		</div>
	);
}

function ProjectAgentLink({
	projectId,
	kind,
	name,
	icon: Icon,
}: {
	projectId: string;
	kind: AgentSummary["kind"];
	name: string;
	icon: typeof Asterisk;
}) {
	const { t } = useTranslation();
	const summaryId = useId();
	const query = useQuery({
		queryKey: configsScopeQueryKey(projectId, kind),
		queryFn: () => configs.listForScope(projectId, kind),
		staleTime: 30_000,
		retry: false,
	});
	const count = query.data?.filter((entry) => entry.exists).length;
	const summary = query.isPending
		? t("configs.loadingconfigurationfiles")
		: query.isError
			? t("projects.configurationcountunavailable")
			: t("projects.configurationfilecount", { count: count ?? 0 });
	return (
		<div>
			<Link
				to="/projects/$projectId/agents/$agentKind"
				params={{ projectId, agentKind: kind }}
				aria-label={name}
				aria-describedby={summaryId}
				className="flex flex-wrap items-center gap-x-3 gap-y-1 px-2 py-2.5 text-sm hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-ring"
			>
				<Icon className="size-4 text-muted-foreground" aria-hidden="true" />
				<span className="min-w-0 flex-1 font-medium">{name}</span>
				<span id={summaryId} className="text-xs text-muted-foreground">
					{summary}
				</span>
				<ArrowUpRight
					className="size-4 text-muted-foreground"
					aria-hidden="true"
				/>
			</Link>
			{query.isError && (
				<div className="px-4 pb-3">
					<Button
						variant="outline"
						size="sm"
						onClick={() => void query.refetch()}
					>
						{t("mcps.tryagain")}
					</Button>
				</div>
			)}
		</div>
	);
}
