import { act, renderHook } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { envVar, type Server } from "@/lib/utils/structured";
import { useRebasedDraft } from "./use-rebased-draft";

const server = (keys: string[]): Server => ({
	name: "demo",
	transport: "stdio",
	command: "run",
	env: keys.map((key) => envVar(key, key)),
	enabled: true,
});

describe("useRebasedDraft", () => {
	it("does not call a saved draft stale when the file reorders env", () => {
		const { result, rerender } = renderHook(
			(source) => useRebasedDraft(source),
			{ initialProps: server(["B"]) },
		);
		act(() => result.current.setDraft(server(["B", "A"])));
		rerender(server(["A", "B"]));

		expect(result.current.stale).toBe(false);
	});
});
