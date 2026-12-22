import { useTranslation } from "react-i18next";
import { ErrorState, LoadingState } from "@/components/patterns";
import { Button } from "@/components/ui/button";
import type { AgentSummary } from "@/lib/ipc/schemas";
import { McpChangeReview } from "./McpChangeReview";
import { buildCatalog } from "./mcp-data";
import { ProjectMcpAgentControls } from "./ProjectMcpAgentControls";
import { useMcps } from "./use-mcps";
import { useProjectMcpToggle } from "./use-project-mcp-toggle";

export function ProjectAgentMcps({
	projectId,
	agentKind,
}: {
	projectId: string;
	agentKind: AgentSummary["kind"];
}) {
	const { t } = useTranslation();
	const mcps = useMcps();
	const destinations = (mcps.snapshot?.destinations ?? []).filter(
		(item) => item.scope === "project" && item.projectId === projectId,
	);
	const destination = destinations.find((item) => item.agent === agentKind);
	const catalog = buildCatalog(destinations, mcps.library);
	const switches = useProjectMcpToggle(mcps, catalog);
	return (
		<section className="space-y-3 rounded-xl border border-border bg-card p-4">
			<h2 className="text-sm font-semibold">{t("mcps.title")}</h2>
			{mcps.loading ? (
				<LoadingState message={t("mcps.loading")} />
			) : mcps.error ? (
				<ErrorState
					message={mcps.error}
					action={
						<Button variant="outline" onClick={mcps.retry}>
							{t("mcps.tryagain")}
						</Button>
					}
				/>
			) : !destination || catalog.length === 0 ? (
				<p className="text-sm text-muted-foreground">{t("mcps.empty")}</p>
			) : (
				<ul className="divide-y divide-border">
					{catalog.map((entry) => (
						<li key={entry.name} className="space-y-2 py-3">
							<p className="text-sm font-medium wrap-anywhere">{entry.name}</p>
							<ProjectMcpAgentControls
								name={entry.name}
								destinations={[destination]}
								disabled={mcps.pending}
								onToggle={(target, enabled) =>
									void switches.toggle(entry.name, target, enabled)
								}
							/>
						</li>
					))}
				</ul>
			)}
			{mcps.actionError && <ErrorState message={mcps.actionError} />}
			{switches.target && (
				<McpChangeReview
					changes={[
						{ path: switches.target.destination.path, operation: "remove" },
					]}
					chooseCopy
					pending={mcps.pending}
					error={switches.failed ? mcps.actionError : undefined}
					onClose={switches.close}
					onConfirm={(copy) => void switches.confirm(copy)}
				/>
			)}
		</section>
	);
}
