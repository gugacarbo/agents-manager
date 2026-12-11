import { useQuery } from "@tanstack/react-query";
import { Monitor, RefreshCw } from "lucide-react";
import { useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import {
	EmptyState,
	ErrorState,
	LoadingState,
	PageShell,
	SectionCard,
} from "@/components/patterns";
import { Button } from "@/components/ui/button";
import { Spinner } from "@/components/ui/spinner";
import { isTauriRuntime, listAgents } from "@/lib/ipc/agents";
import { AgentFilterForm, type AgentFilterValues } from "./AgentFilterForm";
import { AgentInventory } from "./AgentsTable";

const initialFilters: AgentFilterValues = { query: "", status: "all" };
export const agentsQueryKey = ["agents"] as const;

export function AgentsPage() {
	const { t } = useTranslation();
	const { data, isFetching, isError, error, refetch } = useQuery({
		queryKey: agentsQueryKey,
		queryFn: listAgents,
	});
	const [filter, setFilter] = useState(initialFilters);
	const searchRef = useRef<HTMLInputElement>(null);
	const query = filter.query.trim().toLowerCase();
	const hasFilters = query !== "" || filter.status !== "all";
	const matches = data?.filter((agent) => {
		if (filter.status === "detected" && !agent.detected) return false;
		if (filter.status === "missing" && agent.detected) return false;
		return (
			!query ||
			agent.name.toLowerCase().includes(query) ||
			(agent.configPath ?? "").toLowerCase().includes(query)
		);
	});

	function refresh() {
		void refetch({ cancelRefetch: false });
	}

	return (
		<PageShell
			title={t("agents.localagents")}
			titleId="agents-title"
			description="Find the native configuration folders for your coding agents."
			actions={
				<Button disabled={isFetching} onClick={refresh}>
					{data && isFetching ? (
						<Spinner aria-hidden="true" />
					) : (
						<RefreshCw className="size-4" aria-hidden="true" />
					)}
					{data && isFetching ? "Refreshing…" : "Refresh"}
				</Button>
			}
		>
			{!data && !isError && (
				<LoadingState
					message="Checking local configuration folders…"
					className="min-h-44 items-start"
				/>
			)}
			{isError && (
				<ErrorState
					title={
						data
							? "Could not refresh. Showing previous results."
							: "Could not check local configuration folders."
					}
					message={error.message}
					action={
						<Button
							variant="outline"
							size="sm"
							onClick={refresh}
							disabled={isFetching}
						>
							{t("agents.tryagain")}
						</Button>
					}
				/>
			)}

			{data && matches && (
				<SectionCard
					title={t("agents.configurationfolders")}
					titleId="inventory-title"
					meta={
						<p role="status">
							{isFetching && (
								<span className="sr-only">{t("agents.refreshing")}</span>
							)}
							<span>
								{data.filter((agent) => agent.detected).length} of {data.length}{" "}
								configurations detected
							</span>
							{hasFilters && ` · ${matches.length} matching`}
						</p>
					}
					toolbar={
						<AgentFilterForm
							values={filter}
							onFilterChange={setFilter}
							searchRef={searchRef}
						/>
					}
					flush
				>
					{matches.length > 0 ? (
						<AgentInventory agents={matches} />
					) : (
						<EmptyState
							className="mx-4 mb-4 border-dashed bg-background sm:mx-6 sm:mb-6"
							title={
								hasFilters
									? "No agents match your filters."
									: "No supported agents were returned."
							}
							action={
								hasFilters && (
									<Button
										variant="outline"
										size="sm"
										onClick={() => {
											setFilter(initialFilters);
											searchRef.current?.focus();
										}}
									>
										{t("agents.clearfilters")}
									</Button>
								)
							}
						/>
					)}
				</SectionCard>
			)}
			{!isTauriRuntime() && (
				<p className="flex items-center gap-2 text-xs text-muted-foreground">
					<Monitor className="size-4 shrink-0" aria-hidden="true" />
					{t("agents.localconfigurationfoldersaredetected")}
				</p>
			)}
		</PageShell>
	);
}
