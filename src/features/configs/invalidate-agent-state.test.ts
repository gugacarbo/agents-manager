import { QueryClient } from "@tanstack/react-query";
import { describe, expect, it } from "vitest";
import { mcpsQueryKey } from "@/features/mcps/mcp-data";
import { mcpLibraryQueryKey } from "@/features/mcps/mcp-library";
import { libraryItemsQueryKey } from "@/lib/ipc/library";
import { projectsQueryKey } from "@/lib/ipc/projects";
import {
	invalidateAgentFiles,
	invalidateLibraryLinks,
	invalidateProjects,
} from "./invalidate-agent-state";

function seededClient() {
	const queryClient = new QueryClient();
	const keys = [
		projectsQueryKey,
		mcpsQueryKey,
		mcpLibraryQueryKey,
		libraryItemsQueryKey,
		["configs"],
	] as const;
	for (const key of keys) {
		queryClient.setQueryData(key, []);
	}
	return { queryClient, keys };
}

function invalidatedKeys(
	queryClient: QueryClient,
	keys: ReadonlyArray<readonly unknown[]>,
) {
	return keys.filter(
		(key) => queryClient.getQueryState(key)?.isInvalidated === true,
	);
}

describe("central query invalidation", () => {
	it("refreshes the MCP snapshot after a project is added or removed", async () => {
		const { queryClient, keys } = seededClient();
		await invalidateProjects(queryClient);
		expect(invalidatedKeys(queryClient, keys)).toContainEqual(mcpsQueryKey);
		expect(invalidatedKeys(queryClient, keys)).toContainEqual(projectsQueryKey);
	});

	it("refreshes the MCP snapshot after an agent config is saved", async () => {
		const { queryClient, keys } = seededClient();
		await invalidateAgentFiles(queryClient);
		expect(invalidatedKeys(queryClient, keys)).toContainEqual(mcpsQueryKey);
		expect(invalidatedKeys(queryClient, keys)).toContainEqual(["configs"]);
	});

	it("refreshes library and MCP data after a library sync or unlink", async () => {
		const { queryClient, keys } = seededClient();
		await invalidateLibraryLinks(queryClient);
		expect(invalidatedKeys(queryClient, keys)).toEqual(
			expect.arrayContaining([
				libraryItemsQueryKey,
				mcpLibraryQueryKey,
				mcpsQueryKey,
				["configs"],
			]),
		);
	});
});
