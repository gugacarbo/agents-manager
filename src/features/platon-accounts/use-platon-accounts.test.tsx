import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, cleanup, renderHook, waitFor } from "@testing-library/react";
import type { ReactNode } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { PlatonAccount } from "@/lib/ipc/platon-accounts";
import * as api from "@/lib/ipc/platon-accounts";
import { usePlatonAccounts } from "./use-platon-accounts";

vi.mock("@/lib/ipc/platon-accounts", async (importOriginal) => {
	const actual =
		await importOriginal<typeof import("@/lib/ipc/platon-accounts")>();
	return {
		...actual,
		addPlatonAccount: vi.fn(),
		refreshAllPlatonAccounts: vi.fn(),
		refreshPlatonAccount: vi.fn(),
		removePlatonAccount: vi.fn(),
		testPlatonRateLimits: vi.fn(),
	};
});

function makeAccount(id: string): PlatonAccount {
	return {
		id,
		name: `${id}-alias`,
		credentialSource: "environment",
		keyAlias: `${id}-alias`,
		status: "ready",
		usage: {
			fetchedAt: "2026-12-04T09:00:00Z",
			keyAlias: `${id}-alias`,
			blocked: false,
			totalSpend: 12,
			creditsPerUsd: 100,
			currency: "USD",
			regime: "plans",
			windows: [],
			pools: null,
			payg: null,
		},
		quotaIcon: {
			outerPct: 0,
			outerTone: "offline",
			outerTrackTone: "offline",
			innerPct: 0,
			innerTone: "offline",
			innerTrackTone: "offline",
			showExclamation: false,
			offline: true,
		},
		rateLimits: null,
		stale: false,
		error: null,
	};
}

function wrapper({ children }: { children: ReactNode }) {
	const queryClient = new QueryClient({
		defaultOptions: { queries: { retry: false }, mutations: { retry: false } },
	});
	return (
		<QueryClientProvider client={queryClient}>{children}</QueryClientProvider>
	);
}

afterEach(() => {
	cleanup();
	vi.clearAllMocks();
});

describe("usePlatonAccounts", () => {
	it("keeps a successful usage snapshot and marks it stale when refresh fails", async () => {
		const saved = makeAccount("key-one");
		vi.mocked(api.refreshAllPlatonAccounts).mockResolvedValue([
			{ ...saved, stale: true, error: "Network unavailable" },
		]);
		const { result } = renderHook(() => usePlatonAccounts(), { wrapper });

		await waitFor(() => {
			expect(result.current.accounts[0]?.stale).toBe(true);
			expect(result.current.accounts[0]?.error).toBe("Network unavailable");
		});
		expect(result.current.accounts[0]?.usage).toEqual(saved.usage);
		expect(api.testPlatonRateLimits).not.toHaveBeenCalled();
	});

	it("refreshes accounts independently when one provider key fails", async () => {
		const first = makeAccount("key-one");
		const second = makeAccount("key-two");
		const firstUsage = first.usage;
		if (!firstUsage) throw new Error("Expected account usage for fixture.");
		vi.mocked(api.refreshAllPlatonAccounts).mockResolvedValue([
			{ ...first, usage: { ...firstUsage, totalSpend: 15 } },
			{ ...second, stale: true, error: "Second key failed" },
		]);
		const { result } = renderHook(() => usePlatonAccounts(), { wrapper });

		await waitFor(() => {
			expect(api.refreshAllPlatonAccounts).toHaveBeenCalledTimes(1);
			expect(
				result.current.accounts.find((account) => account.id === "key-one")
					?.usage?.totalSpend,
			).toBe(15);
			expect(
				result.current.accounts.find((account) => account.id === "key-two")
					?.stale,
			).toBe(true);
		});
		expect(
			result.current.accounts.find((account) => account.id === "key-two")
				?.usage,
		).toEqual(second.usage);
	});

	it("optimistically removes an account and rolls back if removal fails", async () => {
		const saved = makeAccount("key-one");
		vi.mocked(api.refreshAllPlatonAccounts).mockResolvedValue([saved]);
		let rejectRemove: (reason: Error) => void = () => {};
		vi.mocked(api.removePlatonAccount).mockImplementationOnce(
			() =>
				new Promise<void>((_resolve, reject) => {
					rejectRemove = reject;
				}),
		);
		const { result } = renderHook(() => usePlatonAccounts(), { wrapper });
		await waitFor(() => {
			expect(result.current.accounts).toHaveLength(1);
		});

		let removePromise: Promise<void> | undefined;
		act(() => {
			removePromise = result.current.removeAccount("key-one");
		});
		await waitFor(() => {
			expect(result.current.accounts).toHaveLength(0);
		});

		await act(async () => {
			rejectRemove(new Error("Delete failed"));
			await removePromise;
		});
		expect(result.current.accounts).toHaveLength(1);
		expect(result.current.actionError).toBe("Delete failed");
	});
});
