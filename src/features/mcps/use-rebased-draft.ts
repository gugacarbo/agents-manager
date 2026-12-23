import { useState } from "react";
import type { Server } from "@/lib/utils/structured";
import { cloneServer, unorderedSignature } from "./mcp-validation";

/**
 * A server draft that survives refreshes. An untouched draft follows the file;
 * an edited one is kept and marked stale when the file changes underneath it.
 */
export function useRebasedDraft(
	source: Server,
	signature: (server: Server) => string = unorderedSignature,
) {
	const load = () => ({
		base: cloneServer(source),
		draft: cloneServer(source),
		stale: false,
	});
	const [state, setState] = useState(load);
	const next = signature(source);
	if (next !== signature(state.base)) {
		const draft = signature(state.draft);
		const untouched = draft === signature(state.base);
		setState({
			base: cloneServer(source),
			draft: untouched ? cloneServer(source) : state.draft,
			stale: !untouched && draft !== next,
		});
	}
	return {
		draft: state.draft,
		stale: state.stale,
		setDraft: (value: Server) =>
			setState((current) => ({ ...current, draft: value })),
		reset: () => setState(load),
	};
}

/** Same idea for per-destination switches: only untouched ones follow. */
export function useRebasedFlags(source: Record<string, boolean>) {
	const [state, setState] = useState({ base: source, value: source });
	if (JSON.stringify(source) !== JSON.stringify(state.base)) {
		setState({
			base: source,
			value: Object.fromEntries(
				Object.entries(source).map(([id, saved]) => {
					const edited = state.value[id] !== state.base[id];
					return [id, edited ? (state.value[id] ?? saved) : saved];
				}),
			),
		});
	}
	const setValue = (
		update: (current: Record<string, boolean>) => Record<string, boolean>,
	) => setState((current) => ({ ...current, value: update(current.value) }));
	return [state.value, setValue] as const;
}
