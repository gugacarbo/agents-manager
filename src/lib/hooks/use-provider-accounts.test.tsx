import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, cleanup, renderHook, waitFor } from "@testing-library/react";
import type { ReactNode } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import {
	type ProviderAccountsDescriptor,
	useProviderAccounts,
} from "./use-provider-accounts";

interface TestAccount {
	id: string;
	error: string | null;
}

const queryKey = ["test-provider-accounts"] as const;
const favoritesKey = "coding-plans-favorite-accounts";
const account: TestAccount = { id: "m1", error: null };

function descriptor(
	overrides: Partial<ProviderAccountsDescriptor<TestAccount, string>>,
): ProviderAccountsDescriptor<TestAccount, string> {
	return {
		provider: "meta",
		queryKey,
		queryOptions: (refetchInterval) => ({
			queryKey,
			queryFn: () => Promise.resolve([account]),
			refetchInterval,
			retry: false,
		}),
		refreshAll: () => Promise.resolve([account]),
		refreshOne: () => Promise.resolve(account),
		add: {
			run: () => Promise.resolve(account),
			added: () => "added",
			failed: () => "add failed",
		},
		remove: () => Promise.resolve(),
		merge: (_previous, next) => next,
		refreshError: (current, error) => ({
			...current,
			error: error instanceof Error ? error.message : "failed",
		}),
		messages: {
			refreshed: () => "refreshed",
			removed: () => "removed",
			loadFailed: () => "load failed",
			removeFailed: () => "remove failed",
		},
		...overrides,
	};
}

function renderAccounts(
	options: Partial<ProviderAccountsDescriptor<TestAccount, string>>,
) {
	const client = new QueryClient({
		defaultOptions: { queries: { retry: false }, mutations: { retry: false } },
	});
	const wrapper = ({ children }: { children: ReactNode }) => (
		<QueryClientProvider client={client}>{children}</QueryClientProvider>
	);
	return renderHook(() => useProviderAccounts(descriptor(options), true), {
		wrapper,
	});
}

afterEach(() => {
	cleanup();
	localStorage.clear();
	vi.clearAllMocks();
});

describe("useProviderAccounts", () => {
	it("keeps a favorite when its optimistic removal fails", async () => {
		localStorage.setItem(favoritesKey, JSON.stringify(["meta:m1"]));
		const { result } = renderAccounts({
			remove: () => Promise.reject(new Error("Delete failed")),
		});
		await waitFor(() => {
			expect(result.current.accounts).toHaveLength(1);
		});

		await act(async () => {
			await result.current.removeAccount(account.id);
		});

		expect(result.current.accounts).toHaveLength(1);
		expect(result.current.actionError).toBe("Delete failed");
		expect(localStorage.getItem(favoritesKey)).toBe('["meta:m1"]');
	});

	it("keeps loaded accounts visible when a later read fails", async () => {
		const list = vi
			.fn<() => Promise<TestAccount[]>>()
			.mockResolvedValueOnce([account])
			.mockRejectedValueOnce(new Error("Network down"));
		const { result } = renderAccounts({
			queryOptions: (refetchInterval) => ({
				queryKey,
				queryFn: list,
				refetchInterval,
				retry: false,
			}),
		});
		await waitFor(() => {
			expect(result.current.accounts).toHaveLength(1);
		});

		await act(async () => {
			await result.current.retry();
		});

		await waitFor(() => {
			expect(result.current.isError).toBe(true);
		});
		expect(result.current.accounts).toEqual([account]);
		expect(result.current.errorMessage).toBe("Network down");
	});

	it("manual refresh asks the backend to skip its cache", async () => {
		const refreshAll = vi.fn((_force: boolean) => Promise.resolve([account]));
		const { result } = renderAccounts({ refreshAll });
		await waitFor(() => {
			expect(result.current.accounts).toHaveLength(1);
		});

		await act(async () => {
			await result.current.refreshAll();
		});

		expect(refreshAll).toHaveBeenCalledWith(true);
	});
});
