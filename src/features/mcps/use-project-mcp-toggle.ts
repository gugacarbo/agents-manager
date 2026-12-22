import { useState } from "react";
import type { McpCatalogEntry, McpDestination } from "./mcp-data";
import { supportsNativeDisable } from "./mcp-validation";
import type { useMcps } from "./use-mcps";

export function useProjectMcpToggle(
	mcps: ReturnType<typeof useMcps>,
	catalog: McpCatalogEntry[],
) {
	const [target, setTarget] = useState<{
		name: string;
		destination: McpDestination;
	} | null>(null);
	const [busyName, setBusyName] = useState<string | null>(null);
	const [failed, setFailed] = useState(false);

	async function toggle(
		name: string,
		destination: McpDestination,
		enabled: boolean,
	) {
		if (mcps.pending) return;
		const existing = destination.servers.find((item) => item.name === name);
		if (!enabled && !supportsNativeDisable(destination)) {
			setFailed(false);
			setTarget({ name, destination });
			return;
		}
		const shared = catalog.find((item) => item.name === name);
		const server =
			existing ?? shared?.locations[0]?.server ?? shared?.library?.server;
		if (!server) return;
		setBusyName(name);
		try {
			await mcps.saveDestination({
				destinationId: destination.id,
				label: destination.agentName,
				server: { ...server, enabled },
				originalName: existing?.name,
			});
		} finally {
			setBusyName(null);
		}
	}

	async function confirm(copy: boolean) {
		if (!target) return;
		const ok = await mcps.removeFromDestination(
			target.destination.id,
			target.name,
			false,
			copy,
		);
		if (ok) setTarget(null);
		else setFailed(true);
	}

	return {
		target,
		busyName,
		failed,
		toggle,
		confirm,
		close: () => setTarget(null),
	};
}
