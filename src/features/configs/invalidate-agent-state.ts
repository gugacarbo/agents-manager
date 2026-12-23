import type { QueryClient } from "@tanstack/react-query";
import { mcpsQueryKey } from "@/features/mcps/mcp-data";
import { mcpLibraryQueryKey } from "@/features/mcps/mcp-library";
import { libraryItemsQueryKey } from "@/lib/ipc/library";
import { projectsQueryKey } from "@/lib/ipc/projects";

const agentFilesQueryKey = ["configs"] as const;

// Central invalidation per domain. Each mutation that changes one of these
// domains calls the matching helper so that every screen reading the data
// (agent configs, MCP snapshot, library, projects) refetches instead of
// showing a stale snapshot.

function invalidateKeys(
	queryClient: QueryClient,
	queryKeys: ReadonlyArray<readonly unknown[]>,
): Promise<void> {
	return Promise.all(
		queryKeys.map((queryKey) => queryClient.invalidateQueries({ queryKey })),
	).then(() => undefined);
}

/** Agent files changed: a config was saved or a file was written. */
export function invalidateAgentFiles(queryClient: QueryClient) {
	return invalidateKeys(queryClient, [agentFilesQueryKey, mcpsQueryKey]);
}

/** Project registry changed: a project was added or removed. */
export function invalidateProjects(queryClient: QueryClient) {
	return invalidateKeys(queryClient, [
		projectsQueryKey,
		mcpsQueryKey,
		agentFilesQueryKey,
	]);
}

/** Library links changed: an item was synced, applied or unlinked. */
export function invalidateLibraryLinks(queryClient: QueryClient) {
	return invalidateKeys(queryClient, [
		libraryItemsQueryKey,
		mcpLibraryQueryKey,
		mcpsQueryKey,
		agentFilesQueryKey,
	]);
}
