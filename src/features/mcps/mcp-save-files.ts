import { structuredConfigs } from "@/lib/ipc/configs";
import type { Server } from "@/lib/utils/structured";
import type { McpDestination } from "./mcp-data";
import { denyKey, nextDenied } from "./mcp-deny";
import { sameDefinition } from "./mcp-validation";

export interface SaveRequest {
	destination: McpDestination;
	servers: Server[];
}

function sameServers(before: Server[], after: Server[]): boolean {
	return (
		before.length === after.length &&
		before.every((server, index) => {
			const other = after[index];
			return other !== undefined && sameDefinition(server, other);
		})
	);
}

export async function saveDestinationFiles({
	destination,
	servers,
}: SaveRequest) {
	const { denyFile } = destination;
	if (denyFile) {
		const denied = nextDenied(denyFile, destination.servers, servers);
		if (denied) {
			await structuredConfigs.save(
				{
					path: denyFile.path,
					expectedSha256: denyFile.sha256,
					...(denied.length > 0
						? { settingsPatch: { [denyKey]: denied } }
						: { settingsRemove: [denyKey] }),
				},
				denyFile.content,
			);
		}
		// Clearing a deny entry is enough to enable; leave the MCP file alone.
		if (sameServers(destination.servers, servers)) return;
	}
	await structuredConfigs.save(
		{
			path: destination.path,
			expectedSha256: destination.sha256,
			mcpServers: servers,
		},
		destination.content,
	);
}
