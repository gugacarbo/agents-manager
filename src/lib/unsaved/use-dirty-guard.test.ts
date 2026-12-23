import { act, renderHook } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { useDirtyGuard } from "./use-dirty-guard";

describe("useDirtyGuard", () => {
	it("stays dirty after confirming while the draft is still on screen", () => {
		const { result } = renderHook(() => useDirtyGuard());
		const action = vi.fn();
		act(() => result.current.setDirty(true));
		act(() => result.current.requestAction(action));
		act(() => result.current.confirmDiscard());

		expect(action).toHaveBeenCalledOnce();
		expect(result.current.isDirty()).toBe(true);
	});
});
