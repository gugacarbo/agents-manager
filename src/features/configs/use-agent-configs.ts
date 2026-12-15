import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useEffect, useRef, useState } from "react";
import {
	type ConfigDocument,
	type ConfigEntry,
	configDocumentQueryKey,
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
		mutationFn: async ({ entry }: { entry: ConfigEntry; scope: string }) => {
			const document = await configs.read(entry.path);
			return { ...document, entry };
		},
		onMutate: () => {
			setActionError("");
		},
		onSuccess: (document, { scope }) => {
			queryClient.setQueryData(
				configDocumentQueryKey(document.entry.path),
				document,
			);
			if (scopeRef.current !== scope) return;
			setDoc(document);
		},
		onError: (err, { scope }) => {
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
	const queryError = projectsQuery.isError
		? projects.message(projectsQuery.error)
		: configsQuery.isError
			? configs.message(configsQuery.error)
			: "";
	const error = actionError || queryError;

	function open(entry: ConfigEntry) {
		openMutation.mutate({ entry, scope: scopeKey });
	}

	function removeProject(id: string) {
		removeProjectMutation.mutate({
			id,
			scope: scopeKey,
			projectId,
			agentKind,
		});
	}

	return {
		project,
		entries,
		doc,
		error,
		loading,
		open,
		removeProject,
		removingProject: removeProjectMutation.isPending,
	};
}
