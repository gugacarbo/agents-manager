import { useState } from "react";
import type { McpDestination } from "./mcp-data";
import { supportsNativeDisable } from "./mcp-validation";
import type { useMcps } from "./use-mcps";

export function useProjectMcpGlobalToggle(
	mcps: ReturnType<typeof useMcps>,
	projectId: string,
	destinations: McpDestination[],
) {
	const [review, setReview] = useState<{
		name: string;
		paths: string[];
	} | null>(null);
	const [failed, setFailed] = useState(false);
	const [busyName, setBusyName] = useState<string | null>(null);

	async function apply(name: string, enabled: boolean, copy: boolean) {
		if (mcps.pending || busyName) return;
		setBusyName(name);
		setFailed(false);
		try {
			const ok = await mcps.setProjectEnabled(projectId, name, enabled, copy);
			if (ok) setReview(null);
			else setFailed(true);
		} finally {
			setBusyName(null);
		}
	}

	function toggle(name: string, enabled: boolean) {
		if (mcps.pending || busyName) return;
		if (!enabled) {
			const paths = destinations
				.filter(
					(destination) =>
						!supportsNativeDisable(destination) &&
						destination.servers.some(
							(server) => server.name === name && server.enabled,
						),
				)
				.map((destination) => destination.path);
			if (paths.length) {
				setFailed(false);
				setReview({ name, paths });
				return;
			}
		}
		void apply(name, enabled, false);
	}

	return {
		review,
		failed,
		busyName,
		toggle,
		confirm: (copy: boolean) => review && void apply(review.name, false, copy),
		close: () => setReview(null),
	};
}
