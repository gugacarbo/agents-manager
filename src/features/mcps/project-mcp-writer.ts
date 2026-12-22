import type { TFunction } from "i18next";
import type { Server } from "@/lib/utils/structured";
import type { McpDestination, McpSnapshot } from "./mcp-data";
import type { McpLibraryServer } from "./mcp-library";
import type { SaveRequest } from "./mcp-save-files";
import { isDestinationEditable } from "./mcp-validation";
import { planProjectMcpToggle } from "./project-mcp-plan";

export function createProjectMcpWriter({
	snapshot,
	library,
	runSave,
	keepInLibrary,
	fail,
	t,
}: {
	snapshot: McpSnapshot | null;
	library: McpLibraryServer[];
	runSave: (
		requests: SaveRequest[],
		message: string,
		hooks?: { before?: () => Promise<unknown> },
	) => Promise<boolean>;
	keepInLibrary: (
		server: Server,
		name: string,
		source: McpDestination | undefined,
		protect: boolean,
	) => Promise<void>;
	fail: (message: string) => void;
	t: TFunction;
}) {
	return async (
		projectId: string,
		name: string,
		enabled: boolean,
		copyRemoved: boolean,
	) => {
		if (!snapshot) return false;
		const targets = snapshot.destinations.filter(
			(item) => item.scope === "project" && item.projectId === projectId,
		);
		if (!targets.length) return false;
		const blocked = targets.filter((item) => !isDestinationEditable(item));
		if (blocked.length) {
			fail(
				t("mcps.errorblocked", {
					items: blocked.map((item) => item.path).join(", "),
				}),
			);
			return false;
		}
		const holder = targets.find((item) =>
			item.servers.some((server) => server.name === name),
		);
		const source =
			holder?.servers.find((server) => server.name === name) ??
			library.find((item) => item.server.name === name)?.server;
		if (!source) return false;
		const plan = planProjectMcpToggle(targets, source, enabled);
		if (!plan.length) return true;
		return runSave(plan, t("mcps.savedall"), {
			before: async () => {
				if (copyRemoved && plan.some((item) => item.remove)) {
					await keepInLibrary(source, name, holder, true);
				}
			},
		});
	};
}
