import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, cleanup, renderHook, waitFor } from "@testing-library/react";
import type { ReactNode } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { OpenRouterAccount } from "@/lib/ipc/openrouter-accounts-api";
import { useOpenRouterAccounts } from "./use-openrouter-accounts";

const ipc = vi.hoisted(() => ({
	refreshAll: vi.fn(),
	refreshOne: vi.fn(),
	remove: vi.fn(),
	toastError: vi.fn(),
}));

vi.mock("sonner", () => ({
	toast: { error: ipc.toastError, success: vi.fn() },
}));

vi.mock("@/lib/ipc/openrouter-accounts-api", async (importOriginal) => ({
	...(await importOriginal<
		typeof import("@/lib/ipc/openrouter-accounts-api")
	>()),
	refreshAllOpenRouterAccounts: ipc.refreshAll,
	refreshOpenRouterAccount: ipc.refreshOne,
	removeOpenRouterAccount: ipc.remove,
}));

function account(id: string): OpenRouterAccount {
	return {
		id,
		name: id,
		source: "api_key",
		usage: null,
		lastCheckedAt: null,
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
}

async function renderAccounts() {
	ipc.refreshAll.mockResolvedValue([account("a"), account("b")]);
	const client = new QueryClient({
		defaultOptions: { queries: { retry: false }, mutations: { retry: false } },
	});
	const wrapper = ({ children }: { children: ReactNode }) => (
		<QueryClientProvider client={client}>{children}</QueryClientProvider>
	);
	const view = renderHook(() => useOpenRouterAccounts(true), { wrapper });
	await waitFor(() => expect(view.result.current.accounts).toHaveLength(2));
	return view;
}

afterEach(() => {
	cleanup();
	localStorage.clear();
	vi.resetAllMocks();
});

describe("useOpenRouterAccounts", () => {
	it("keeps the account and says why when disconnecting fails", async () => {
		const { result } = await renderAccounts();
		ipc.remove.mockRejectedValue(new Error("keyring is locked"));

		await act(() => result.current.disconnect("a"));

		expect(ipc.toastError).toHaveBeenCalledWith("keyring is locked");
		await waitFor(() =>
			expect(result.current.accounts.map(({ id }) => id)).toEqual(["a", "b"]),
		);
	});

	it("refreshes the remaining accounts after one of them fails", async () => {
		const { result } = await renderAccounts();
		ipc.refreshOne.mockImplementation((id: string) =>
			id === "a"
				? Promise.reject(new Error("offline"))
				: Promise.resolve({ ...account(id), name: "refreshed" }),
		);

		await act(() => result.current.refresh(["a", "b"]));

		await waitFor(() => {
			expect(result.current.accounts[0]?.error).toBeTruthy();
			expect(result.current.accounts[1]?.name).toBe("refreshed");
		});
	});

	it("shows an account handed over by the add dialog", async () => {
		const { result } = await renderAccounts();
		ipc.refreshAll.mockResolvedValue([
			account("a"),
			account("b"),
			account("c"),
		]);

		act(() => result.current.save(account("c")));

		await waitFor(() =>
			expect(result.current.accounts.map(({ id }) => id)).toEqual([
				"a",
				"b",
				"c",
			]),
		);
	});
});
