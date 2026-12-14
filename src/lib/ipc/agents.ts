import { commands } from "@/bindings/tauri";
import { formatCoreError } from "./ipc-errors";
import { type AgentSummary, agentSummarySchema } from "./schemas";

export function isTauriRuntime(): boolean {
	return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

export async function listAgents(): Promise<AgentSummary[]> {
	if (!isTauriRuntime()) {
		// Outside the desktop app there is no inventory to report: return
		// no agents (unknown) instead of inventing an undetected one.
		return agentSummarySchema.array().parse([]);
	}

	try {
		const raw = await commands.listAgents();
		return agentSummarySchema.array().parse(raw);
	} catch (err) {
		throw formatCoreError(err);
	}
}
