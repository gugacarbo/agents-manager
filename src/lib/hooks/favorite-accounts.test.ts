import { act, renderHook } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import {
	toggleFavoriteAccount,
	useFavoriteAccounts,
} from "./favorite-accounts";

describe("favorite-accounts", () => {
	beforeEach(() => {
		localStorage.clear();
		vi.restoreAllMocks();
	});

	it("adds and removes favorite account ids and updates subscribers", () => {
		const { result } = renderHook(() => useFavoriteAccounts());
		expect(result.current).toEqual([]);

		act(() => {
			toggleFavoriteAccount("claude:work");
		});
		expect(result.current).toEqual(["claude:work"]);

		act(() => {
			toggleFavoriteAccount("codex:personal");
		});
		expect(result.current).toEqual(["claude:work", "codex:personal"]);

		act(() => {
			toggleFavoriteAccount("claude:work");
		});
		expect(result.current).toEqual(["codex:personal"]);
	});

	it("handles malformed or non-string localStorage payloads safely", () => {
		localStorage.setItem("coding-plans-favorite-accounts", "not-json");
		const { result, unmount } = renderHook(() => useFavoriteAccounts());
		expect(result.current).toEqual([]);
		unmount();

		localStorage.setItem(
			"coding-plans-favorite-accounts",
			JSON.stringify(["valid", 123, null]),
		);
		const second = renderHook(() => useFavoriteAccounts());
		expect(second.result.current).toEqual(["valid"]);
		second.unmount();

		localStorage.setItem(
			"coding-plans-favorite-accounts",
			JSON.stringify({ not: "an-array" }),
		);
		const third = renderHook(() => useFavoriteAccounts());
		expect(third.result.current).toEqual([]);
		third.unmount();
	});

	it("ignores storage failures gracefully", () => {
		vi.spyOn(Storage.prototype, "getItem").mockImplementation(() => {
			throw new Error("quota");
		});
		const { result } = renderHook(() => useFavoriteAccounts());
		expect(result.current).toEqual([]);

		vi.spyOn(Storage.prototype, "setItem").mockImplementation(() => {
			throw new Error("quota");
		});
		expect(() => toggleFavoriteAccount("claude:work")).not.toThrow();
	});
});
