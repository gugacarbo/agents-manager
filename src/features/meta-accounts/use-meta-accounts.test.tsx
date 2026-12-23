import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, cleanup, renderHook, waitFor } from "@testing-library/react";
import type { ReactNode } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { MetaAccount } from "@/lib/ipc/meta-accounts";
import { useMetaAccounts } from "./use-meta-accounts";

const ipc = vi.hoisted(() => ({
	metaAccountsQueryKey: ["meta-accounts"] as const,
	addMetaAccount: vi.fn(),
	mergeMetaRefresh: (
		previous: import("@/lib/ipc/meta-accounts").MetaAccount,
		next: import("@/lib/ipc/meta-accounts").MetaAccount,
	) => ({
		...next,
		usage: next.usage ?? previous.usage,
		stale: next.stale,
	}),
	metaRefreshError: (
		account: import("@/lib/ipc/meta-accounts").MetaAccount,
		fallback: string,
		error: unknown,
	) => ({
		...account,
		stale: account.usage !== null,
		error: error instanceof Error && error.message ? error.message : fallback,
	}),
	refreshMetaAccount: vi.fn(),
	refreshAllMetaAccounts: vi.fn(),
	removeMetaAccount: vi.fn(),
	startMetaLogin: vi.fn(),
	completeMetaLogin: vi.fn(),
	cancelMetaLogin: vi.fn(),
}));

vi.mock("@/lib/ipc/meta-accounts", () => ipc);
vi.mock("sonner", () => ({ toast: { success: vi.fn() } }));

const paygAccount: MetaAccount = {
	id: "meta-1",
	name: "META_API_KEY",
	status: "ready",
	credentialSource: "environment",
	email: null,
	usage: {
		fetchedAt: "2026-12-10T12:00:00.000Z",
		email: null,
		plan: null,
		subscriptionActive: false,
		billingKind: "payAsYouGo",
		fiveHour: null,
		weekly: null,
	},
	stale: false,
	error: null,
	quotaIcon: {
		outerPct: 0,
		outerTone: "offline",
		outerTrackTone: "offline",
		innerPct: null,
		innerTone: "offline",
		innerTrackTone: "offline",
		showExclamation: false,
		offline: true,
	},
};

function wrapper({ children }: { children: ReactNode }) {
	const queryClient = new QueryClient({
		defaultOptions: { queries: { retry: false } },
	});
	return (
		<QueryClientProvider client={queryClient}>{children}</QueryClientProvider>
	);
}

describe("useMetaAccounts", () => {
	beforeEach(() => {
		vi.clearAllMocks();
		ipc.refreshAllMetaAccounts.mockResolvedValue([paygAccount]);
		ipc.refreshMetaAccount.mockResolvedValue(paygAccount);
	});

	afterEach(() => {
		cleanup();
	});

	it("loads accounts through the canonical refresh-all query", async () => {
		const { result } = renderHook(() => useMetaAccounts(), { wrapper });
		await waitFor(() => {
			expect(result.current.accounts).toHaveLength(1);
		});
		expect(ipc.refreshAllMetaAccounts).toHaveBeenCalledTimes(1);
	});

	it("keeps the previous usage when a refresh fails", async () => {
		ipc.refreshMetaAccount.mockRejectedValue(new Error("Meta is unreachable."));
		const { result } = renderHook(() => useMetaAccounts(), { wrapper });
		await waitFor(() => {
			expect(result.current.accounts).toHaveLength(1);
		});
		await act(async () => {
			await result.current.refreshOne("meta-1");
		});
		expect(result.current.accounts[0]?.usage).not.toBeNull();
		expect(result.current.accounts[0]?.error).toBe("Meta is unreachable.");
		expect(result.current.accounts[0]?.stale).toBe(true);
	});

	it("completes a device login and stores the account", async () => {
		ipc.startMetaLogin.mockResolvedValue({
			attemptId: "attempt-1",
			userCode: "ABCD-1234",
			verificationUrl: "https://auth.meta.com/device",
		});
		ipc.completeMetaLogin.mockResolvedValue({
			status: "completed",
			account: { ...paygAccount, id: "meta-oauth", credentialSource: "oAuth" },
		});
		const { result } = renderHook(() => useMetaAccounts(), { wrapper });
		await act(async () => {
			await result.current.beginLogin();
		});
		expect(result.current.activeAttempt?.attemptId).toBe("attempt-1");
		await act(async () => {
			await result.current.pollLogin();
		});
		expect(ipc.completeMetaLogin).toHaveBeenCalledWith("attempt-1");
		expect(result.current.activeAttempt).toBeNull();
		expect(
			result.current.accounts.some((account) => account.id === "meta-oauth"),
		).toBe(true);
	});

	it("optimistically removes an account and rolls back if removal fails", async () => {
		let rejectRemove: (reason: Error) => void = () => {};
		ipc.removeMetaAccount.mockImplementationOnce(
			() =>
				new Promise<void>((_resolve, reject) => {
					rejectRemove = reject;
				}),
		);
		const { result } = renderHook(() => useMetaAccounts(), { wrapper });
		await waitFor(() => {
			expect(result.current.accounts).toHaveLength(1);
		});

		let removePromise: Promise<void> | undefined;
		act(() => {
			removePromise = result.current.removeAccount("meta-1");
		});
		await waitFor(() => {
			expect(result.current.accounts).toHaveLength(0);
		});

		ipc.refreshAllMetaAccounts.mockResolvedValueOnce([paygAccount]);
		await act(async () => {
			rejectRemove(new Error("Could not remove"));
			await removePromise;
		});
		expect(result.current.accounts).toHaveLength(1);
		expect(result.current.actionError).toBe("Could not remove");
	});
});
