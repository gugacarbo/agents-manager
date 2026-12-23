import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useEffect, useRef, useState } from "react";
import { i18n } from "@/lib/i18n";
import {
	type ConfigDocument,
	type ConfigEntry,
	configs,
	configsScopeQueryKey,
} from "@/lib/ipc/configs";
import { type Project, projects, projectsQueryKey } from "@/lib/ipc/projects";
import type { AgentSummary } from "@/lib/ipc/schemas";

export function useAgentConfigs(
	agentKind: AgentSummary["kind"],
	projectId?: string,
) {
	const queryClient = useQueryClient();
	const [doc, setDoc] = useState<ConfigDocument | null>(null);
	const [actionError, setActionError] = useState("");
	const scopeKey = `${projectId ?? "global"}:${agentKind}`;
	const scopeRef = useRef(scopeKey);
	scopeRef.current = scopeKey;
	const prevScopeRef = useRef(scopeKey);
	const openRequestRef = useRef(0);

	useEffect(() => {
		if (prevScopeRef.current !== scopeKey) {
			prevScopeRef.current = scopeKey;
			setDoc(null);
			setActionError("");
		}
	}, [scopeKey]);

	const projectsQuery = useQuery({
		queryKey: projectsQueryKey,
		queryFn: projects.list,
		enabled: Boolean(projectId),
		staleTime: 30_000,
	});

	const project = projectId
		? (projectsQuery.data?.find((item) => item.id === projectId) ?? null)
		: null;

	const configsQuery = useQuery({
		queryKey: configsScopeQueryKey(projectId, agentKind),
		queryFn: () => configs.listForScope(projectId, agentKind),
		enabled: !projectId || Boolean(project?.available),
		staleTime: 30_000,
	});

	const openMutation = useMutation({
		mutationFn: async ({
			entry,
		}: {
			entry: ConfigEntry;
			scope: string;
			request: number;
		}) => {
			const document = await configs.read(entry.path);
			return { ...document, entry };
		},
		onMutate: () => {
			setActionError("");
		},
		onSuccess: (document, { scope, request }) => {
			// Only the latest click may win: a slower read for an earlier file
			// must not replace the document the user is looking at.
			if (request !== openRequestRef.current) return;
			if (scopeRef.current !== scope) return;
			setDoc(document);
		},
		onError: (err, { scope, request }) => {
			if (request !== openRequestRef.current) return;
			if (scopeRef.current !== scope) return;
			setActionError(configs.message(err));
		},
	});

	const removeProjectMutation = useMutation({
		mutationFn: ({
			id,
		}: {
			id: string;
			scope: string;
			projectId?: string;
			agentKind: AgentSummary["kind"];
		}) => projects.remove(id),
		onMutate: async ({
			id,
			scope,
			projectId: targetProjectId,
			agentKind: targetAgentKind,
		}) => {
			setActionError("");
			await queryClient.cancelQueries({ queryKey: projectsQueryKey });
			const previous = queryClient.getQueryData<Project[]>(projectsQueryKey);
			if (previous !== undefined) {
				queryClient.setQueryData<Project[]>(
					projectsQueryKey,
					previous.filter((item) => item.id !== id),
				);
			}
			return {
				previous,
				scope,
				projectId: targetProjectId,
				agentKind: targetAgentKind,
			};
		},
		onError: (err, _variables, context) => {
			if (context?.previous !== undefined) {
				queryClient.setQueryData(projectsQueryKey, context.previous);
			}
			if (context && scopeRef.current === context.scope) {
				setActionError(projects.message(err));
			}
		},
		onSuccess: (_data, variables, context) => {
			const targetScope = context?.scope ?? variables.scope;
			const targetProjectId = context?.projectId ?? variables.projectId;
			const targetAgentKind = context?.agentKind ?? variables.agentKind;
			if (scopeRef.current === targetScope) {
				setDoc(null);
			}
			queryClient.removeQueries({
				queryKey: configsScopeQueryKey(targetProjectId, targetAgentKind),
			});
		},
		onSettled: () => {
			void queryClient.invalidateQueries({ queryKey: projectsQueryKey });
		},
	});

	const entries = configsQuery.data ?? [];
	const loading =
		(Boolean(projectId) && projectsQuery.isLoading) || configsQuery.isLoading;
	// A project id that is not in the registry must not show empty categories
	// as if the agent had no configuration.
	// The optimistic removal empties the registry before the backend answers.
	const projectMissing =
		Boolean(projectId) &&
		projectsQuery.isSuccess &&
		project === null &&
		!removeProjectMutation.isPending;
	const queryError = projectsQuery.isError
		? projects.message(projectsQuery.error)
		: configsQuery.isError
			? configs.message(configsQuery.error)
			: projectMissing
				? i18n.t("configs.projectnotfound")
				: "";
	const error = actionError || queryError;

	function open(entry: ConfigEntry) {
		openRequestRef.current += 1;
		openMutation.mutate({
			entry,
			scope: scopeKey,
			request: openRequestRef.current,
		});
	}

	function removeProject(id: string) {
		removeProjectMutation.mutate({
			id,
			scope: scopeKey,
			projectId,
			agentKind,
		});
	}

	function retry() {
		if (projectId) void projectsQuery.refetch();
		if (!projectId || project?.available) void configsQuery.refetch();
	}

	return {
		project,
		entries,
		doc,
		error,
		loadFailed: queryError !== "",
		projectMissing,
		retry,
		loading,
		open,
		removeProject,
		removingProject: removeProjectMutation.isPending,
	};
}
