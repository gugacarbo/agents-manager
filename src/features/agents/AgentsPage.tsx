import { useQuery } from "@tanstack/react-query";
import { RefreshCw } from "lucide-react";
import { useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import {
	EmptyState,
	ErrorState,
	LoadingState,
	PageShell,
	SectionCard,
} from "@/components/patterns";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Spinner } from "@/components/ui/spinner";
import { isTauriRuntime, listAgents } from "@/lib/ipc/agents";
import { AgentFilterForm, type AgentFilterValues } from "./AgentFilterForm";
import { AgentInventory } from "./AgentsTable";

const initialFilters: AgentFilterValues = { query: "", status: "all" };
export const agentsQueryKey = ["agents"] as const;

export function AgentsPage() {
	const { t } = useTranslation();
	const inTauriRuntime = isTauriRuntime();
	const { data, isFetching, isError, error, refetch } = useQuery({
		queryKey: agentsQueryKey,
		queryFn: listAgents,
	});
	const [filter, setFilter] = useState(initialFilters);
	const searchRef = useRef<HTMLInputElement>(null);
	const query = filter.query.trim().toLowerCase();
	const hasFilters = query !== "" || filter.status !== "all";
	const matches = data?.filter((agent) => {
		if (filter.status === "detected" && agent.detection.status !== "detected")
			return false;
		if (filter.status === "missing" && agent.detection.status !== "missing")
			return false;
		if (
			filter.status === "unavailable" &&
			agent.detection.status !== "unavailable"
		)
			return false;
		const searchable =
			agent.detection.status === "detected"
				? agent.detection.path
				: agent.detection.status === "unavailable"
					? agent.detection.reason
					: "";
		return (
			!query ||
			agent.name.toLowerCase().includes(query) ||
			searchable.toLowerCase().includes(query)
		);
	});

	function refresh() {
		void refetch({ cancelRefetch: false });
	}

	return (
		<PageShell
			title={t("agents.localagents")}
			titleId="agents-title"
			description={t("agents.findnativeconfigurationfolders")}
			actions={
				<Button disabled={isFetching} onClick={refresh}>
					{data && isFetching ? (
						<Spinner aria-hidden="true" />
					) : (
						<RefreshCw className="size-4" aria-hidden="true" />
					)}
					{data && isFetching
						? t("agents.refreshing")
						: t("accounts.common.refresh")}
				</Button>
			}
		>
			{!data && !isError && (
				<LoadingState
					message={t("agents.checkinglocalconfigurationfolders")}
					className="min-h-44 items-start"
				/>
			)}
			{isError && (
				<ErrorState
					title={
						data
							? t("agents.couldnotrefreshshowingpreviousresults")
							: t("agents.couldnotchecklocalconfigurationfolders")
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

			{data && !inTauriRuntime && (
				<EmptyState
					title={t("agents.detectionunavailableoutsidedesktop")}
					description={t("agents.localconfigurationfoldersaredetected")}
					action={
						<Badge variant="muted" className="gap-1.5 whitespace-nowrap">
							{t("agents.unknown")}
						</Badge>
					}
				/>
			)}
			{data && inTauriRuntime && matches && (
				<SectionCard
					title={t("agents.configurationfolders")}
					titleId="inventory-title"
					meta={
						<p role="status">
							{isFetching && (
								<span className="sr-only">{t("agents.refreshing")}</span>
							)}
							<span>
								{hasFilters
									? t("agents.detectionmetafiltered", {
											detected: data.filter(
												(agent) => agent.detection.status === "detected",
											).length,
											total: data.length,
											matching: matches.length,
										})
									: t("agents.detectionmeta", {
											detected: data.filter(
												(agent) => agent.detection.status === "detected",
											).length,
											total: data.length,
										})}
							</span>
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
									? t("agents.noagentsmatchyourfilters")
									: t("agents.nosupportedagentswerereturned")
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
		</PageShell>
	);
}
