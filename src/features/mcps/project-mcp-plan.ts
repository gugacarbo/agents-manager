import type { Server } from "@/lib/utils/structured";
import type { McpDestination } from "./mcp-data";
import {
	removeServer,
	supportsNativeDisable,
	upsertServer,
} from "./mcp-validation";

/** Preserve each agent's existing definition when changing its enabled state. */
export function planProjectMcpToggle(
	destinations: McpDestination[],
	source: Server,
	enabled: boolean,
) {
	return destinations.flatMap((destination) => {
		const existing = destination.servers.find(
			(item) => item.name === source.name,
		);
		if (Boolean(existing?.enabled) === enabled) return [];
		const remove = !enabled && !supportsNativeDisable(destination);
		return [
			{
				destination,
				remove,
				servers: remove
					? removeServer(destination.servers, source.name)
					: upsertServer(destination.servers, existing?.name, {
							...(existing ?? source),
							enabled,
						}),
			},
		];
	});
}
