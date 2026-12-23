import {
	focusManager,
	QueryClient,
	QueryObserver,
} from "@tanstack/react-query";
import { afterEach, describe, expect, it, vi } from "vitest";
import { registerFocusRefetch } from "./account-sync";
import { platonAccountsQueryOptions } from "./provider-account-queries";
import { readStoredValue, writeStoredValue } from "./stored-value";

afterEach(() => vi.restoreAllMocks());

describe("account sync", () => {
	it("re-reads stale accounts when the window gains focus", async () => {
		const client = new QueryClient();
		client.mount();
		registerFocusRefetch();
		const queryFn = vi.fn().mockResolvedValue([]);
		const observer = new QueryObserver(client, {
			...platonAccountsQueryOptions(false),
			queryFn,
			staleTime: 0,
		});
		const unsubscribe = observer.subscribe(() => {});
		await vi.waitFor(() => expect(client.isFetching()).toBe(0));
		focusManager.setFocused(undefined);
		window.dispatchEvent(new Event("focus"));
		await vi.waitFor(() => expect(queryFn).toHaveBeenCalledTimes(2));
		unsubscribe();
		client.unmount();
	});

	it("keeps a value in memory when storage rejects the write", () => {
		vi.spyOn(Storage.prototype, "setItem").mockImplementation(() => {
			throw new Error("quota");
		});
		writeStoredValue("stored-value-test", "kept");
		expect(readStoredValue("stored-value-test")).toBe("kept");
	});
});
